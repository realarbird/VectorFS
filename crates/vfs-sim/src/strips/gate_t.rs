//! M7 slice 2 step 6's gates (docs/design/m7-strip-step6.md): the strips in recordings and replay,
//! and the kept definition, over five flights of the released combination.
//!
//! "Identical" is every bit of the state, its three memories in it, and of the snapshot's flight
//! model frame, at every tick, both as JSON text, which prints an f64 so that it reads back to the
//! bit. T7's hashes of the ground's and the wind's own recordings are beside their gates
//! (ground/replay_gate.rs, wind/replay.rs).
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};

use serde_json::Value;
use sha2::{Digest, Sha256};
use vfs_core::flight_model::{
    FlightModelState, LiftingSurfaceKind, StripAerodynamicsDefinition, StripAerodynamicsState,
};
use vfs_core::geodesy::{from_ecef, ned_basis};
use vfs_core::math::{DEG, dot, qnormalize, rotate};
use vfs_core::types::{
    AircraftDefinition, Controls, EnvironmentSnapshot, SimulationSnapshot, SimulationState, TerrainSampler,
    Weather,
};

use super::gate_h::env;
use super::gate_s::{self, At, public, range, strips_memory, the_dive, trimmed_with_systems, with_group};
use super::kept;
use super::lag::try_targets;
use super::live::{Admit, EVALUATIONS, Fault, GROUND_MODEL_ID, Strips, checked_group};
use crate::aerodynamics::evaluate_forces_without_airframe;
use crate::aircraft::trainer_m7_ground_wind;
use crate::dynamics::{PHYSICS_DT, copy_without_flight_model};
use crate::engine::{PauseReason, ReplayProgress, SimulationEngine};
use crate::error::SimError;
use crate::ground::pilot::{CircuitScript, TaxiScript, pose};
use crate::ground::replay_gate::{self, CIRCUIT_START_M, Change, World};
use crate::recording::{Recording, RecordingBody};
use crate::stance::Watch;
use crate::wind::replay::{MultiTileRidgeWorld, apply_flight_a_script, flight_a_engine};

// ---------------------------------------------------------------------------------------------
// The flights.

/// The released combination: the factory's ground and its whole wind profile, with the strips.
fn released() -> AircraftDefinition {
    with_group(trainer_m7_ground_wind())
}

/// The plan's flights A to E.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Course {
    /// A: the replay gate's taxi, in its own world.
    Taxi,
    /// B: a take-off, a climb out of contact mode, and a landing straight ahead to a stop.
    Circuit,
    /// C: the wind gate's flight A, with its three ridge tiles.
    Ridge,
    /// D: a stall at idle, held until a wing drops, then a spin held for two turns.
    Spin,
    /// E: S6's 45° dive into the ground.
    Dive,
}

const COURSES: [Course; 5] = [Course::Taxi, Course::Circuit, Course::Ridge, Course::Spin, Course::Dive];

/// Where a flight is flown.
#[derive(Clone)]
enum Place {
    Gate(Arc<World>),
    Ridge(Arc<MultiTileRidgeWorld>),
    Open(Arc<dyn TerrainSampler>),
}

impl Place {
    fn sampler(&self) -> Arc<dyn TerrainSampler> {
        match self {
            Place::Gate(w) => w.clone(),
            Place::Ridge(w) => w.clone(),
            Place::Open(t) => t.clone(),
        }
    }
}

/// Who flies it. Each script's clock is the state's, so a resumed flight goes on with it.
#[derive(Clone, Copy, Debug)]
enum Script {
    Gate(replay_gate::Script),
    Ridge,
    Spin(SpinScript),
    Dive,
}

/// Idle, the elevator from its trim to full nose-up at 3% a second, the wings held level on the
/// ailerons until the stall warning is full and then left alone; from a wing's 20° drop, full rudder
/// toward it with the elevator up, for two turns.
#[derive(Clone, Copy, Debug, Default)]
struct SpinScript {
    stalled: bool,
    /// The rudder toward the wing that dropped.
    side: Option<f64>,
    /// The turn since, rad.
    turned: f64,
}

const TURN: f64 = 2.0 * std::f64::consts::PI;

impl SpinScript {
    fn next(&mut self, e: &SimulationEngine, trim: &Controls) -> Option<Controls> {
        let (s, p) = (&e.state, pose(&e.state, &e.environment));
        self.stalled |= e.snapshot().unwrap().sensors.stall >= 1.0;
        if self.stalled && self.side.is_none() && p.roll.abs() >= 20.0 * DEG {
            self.side = Some(p.roll.signum());
        }
        let c = Controls { throttle: 0.0, ..*trim };
        let Some(side) = self.side else {
            assert!(s.time < 60.0, "no wing dropped in a minute");
            let level = (-1.2 * p.roll - 0.35 * p.roll_rate).clamp(-1.0, 1.0);
            return Some(Controls {
                elevator: (trim.elevator + 0.03 * s.time).min(1.0),
                aileron: if self.stalled { 0.0 } else { level },
                ..c
            });
        };
        let g = from_ecef(s.position);
        self.turned += dot(rotate(s.attitude, s.omega), ned_basis(g.lat, g.lon)[2]) * PHYSICS_DT;
        (self.turned.abs() < 2.0 * TURN).then_some(Controls { elevator: 1.0, rudder: side, ..c })
    }
}

/// A flight under way.
struct Flying {
    engine: SimulationEngine,
    place: Place,
    /// The start's controls, which the scripts work from.
    base: Controls,
    script: Script,
}

/// `s`'s strip memory at its targets there.
pub(super) fn settled(
    a: &AircraftDefinition,
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
) -> StripAerodynamicsState {
    let s = with_memory(s, zero_memory(a));
    let strips = Strips::of(a, &s).unwrap().unwrap();
    let view = SimulationState { attitude: qnormalize(s.attitude).unwrap(), ..copy_without_flight_model(&s) };
    let f = evaluate_forces_without_airframe(&view, c, env, a).unwrap();
    let input = strips.input(&view, c, env, a, &f);
    let t = try_targets(&strips.prepared, &strips.settings, &input, &mut strips.scratch.borrow_mut())
        .expect("the targets");
    StripAerodynamicsState { tail_downwash_mps: t.tail, fin_sidewash_mps: t.fin }
}

fn zero_memory(a: &AircraftDefinition) -> StripAerodynamicsState {
    let d = a.flight_model.as_ref().unwrap().strips.as_ref().unwrap();
    let zeros =
        |kind| vec![0.0; d.surfaces.iter().filter(|s| s.kind == kind).map(|s| s.strips as usize).sum()];
    StripAerodynamicsState {
        tail_downwash_mps: zeros(LiftingSurfaceKind::HorizontalTail),
        fin_sidewash_mps: zeros(LiftingSurfaceKind::Fin),
    }
}

/// `s` with `strips` for its strip memory.
pub(super) fn with_memory(s: &SimulationState, strips: StripAerodynamicsState) -> SimulationState {
    let f = s.flight_model.clone().unwrap();
    SimulationState { flight_model: Some(FlightModelState { strips: Some(strips), ..f }), ..s.clone() }
}

impl Course {
    fn place(self) -> Place {
        match self {
            Course::Taxi | Course::Circuit => Place::Gate(World::new(0, Change::None)),
            Course::Ridge => Place::Ridge(MultiTileRidgeWorld::new()),
            Course::Spin => Place::Open(env().terrain),
            Course::Dive => Place::Open(range().terrain),
        }
    }

    fn script(self) -> Script {
        match self {
            Course::Taxi => Script::Gate(replay_gate::Script::Taxi(TaxiScript::default())),
            Course::Circuit => Script::Gate(replay_gate::Script::Circuit(CircuitScript::default())),
            Course::Ridge => Script::Ridge,
            Course::Spin => Script::Spin(SpinScript::default()),
            Course::Dive => Script::Dive,
        }
    }

    /// `a` at the flight's start, its strips' memory settled there, not paused.
    fn start(self, a: &AircraftDefinition) -> Flying {
        let place = self.place();
        let light = Weather { turbulence: 1.0 / 3.0, ..gate_s::weather(0.0) };
        let (s, base, weather, env) = match (&place, self) {
            (Place::Gate(world), _) => {
                let north = if self == Course::Taxi { 0.0 } else { CIRCUIT_START_M };
                // The start is the wheels' own: on `a`'s.
                let mut under = trainer_m7_ground_wind();
                (under.version, under.gear) = (a.version, a.gear.clone());
                let (e, c) = replay_gate::engine_with(world.clone(), north, under, 172);
                let headwind = Weather { wind_direction: 10.0, wind_speed: 3.0, gust: 1.0, ..light };
                (e.state, c, headwind, e.environment)
            }
            (Place::Ridge(world), _) => {
                let (e, c) = flight_a_engine(world.clone(), trainer_m7_ground_wind());
                (e.state, c, e.environment.weather, e.environment)
            }
            (Place::Open(_), Course::Spin) => {
                let (f, c) = trimmed_with_systems(70.0, 0.0);
                (public(a, &f.state, &f.memory), c, light, env())
            }
            (Place::Open(_), _) => {
                let (dive, _) = the_dive();
                let (f, c) = trimmed_with_systems(90.0, 0.0);
                (public(a, &dive, &f.memory), c, light, range())
            }
        };
        let env = EnvironmentSnapshot { terrain: place.sampler(), weather, ..env };
        // The dive starts with a flight's memory, as S6's does: it's what the wreck must keep.
        let s = if self == Course::Dive { s } else { with_memory(&s, settled(a, &s, &base, &env)) };
        let mut engine = SimulationEngine::from_state(env, s, base, a.clone()).expect("the engine takes it");
        engine.paused = false;
        Flying { engine, place, base, script: self.script() }
    }
}

impl Flying {
    /// The next tick's inputs, set; false once the flight is over.
    fn input(&mut self) -> bool {
        let e = &mut self.engine;
        let controls = match (&mut self.script, &self.place) {
            (Script::Gate(script), Place::Gate(world)) => script.next(e, &self.base, world),
            (Script::Ridge, _) => {
                let tick = (e.state.time * 120.0).round() as u32;
                if tick < 1200 {
                    apply_flight_a_script(tick, self.base, e);
                    Some(e.controls)
                } else {
                    None
                }
            }
            (Script::Spin(script), _) => script.next(e, &self.base),
            (Script::Dive, _) => (!e.state.crashed).then_some(self.base),
            _ => unreachable!("the script's place"),
        };
        if let Some(c) = controls {
            e.set_controls(c).unwrap();
        }
        controls.is_some()
    }

    fn step(&mut self) -> SimulationSnapshot {
        let snapshot = self.engine.step().unwrap();
        let crashed = matches!(self.engine.pause_reason, Some(PauseReason::Crashed));
        assert!(!snapshot.paused || crashed, "{}: {:?}", self.engine.ticks(), self.engine.pause_reason);
        snapshot
    }
}

/// The spin's flight and the ridge's on each of `airplanes`, each tick's state's digest: gate ST8's.
pub(super) fn the_air_flights(airplanes: [&AircraftDefinition; 2]) -> [(String, [Vec<[u8; 32]>; 2]); 2] {
    [Course::Spin, Course::Ridge].map(|course| {
        let states = airplanes.map(|a| flown(course, a, |_| ()).trace.states);
        (format!("{course:?}"), states)
    })
}

/// Gate ST10's two flights, and how the circuit's landing comes down (docs/design/m7-stance-plan.md).
#[test]
#[ignore = "gate ST10, the taxi and the circuit on the strips' wheels: by hand, in release"]
fn st10_the_taxi_and_the_circuit_keep_the_tail_up() {
    let _admit = Admit::new();
    let a = released();
    for course in [Course::Taxi, Course::Circuit] {
        let mut f = course.start(&a);
        let (mut watch, mut down) = (Watch::default(), String::new());
        let mut last = pose(&f.engine.state, &f.engine.environment);
        let (mut climbed, mut touched) = (false, false);
        while f.input() {
            f.step();
            let (s, env) = (&f.engine.state, &f.engine.environment);
            watch.see(&a, s, env);
            let now = pose(s, env);
            climbed |= now.height > 10.0;
            let pressed = crate::stance::depths(&a, s, env);
            if climbed && !touched && pressed.iter().any(|d| *d > 0.0) {
                touched = true;
                down = format!(
                    "; it comes down at {:.2} m/s and {:.1} kt with the nose at {:+.1}°, wheels {pressed:.3?}",
                    -last.climb,
                    last.speed * 3600.0 / 1852.0,
                    last.pitch.to_degrees()
                );
            }
            last = now;
        }
        println!("ST10, version {}, {course:?}: {} ticks, {watch}{down}", a.version, f.engine.ticks());
        assert!(watch.clear[1] > 0.0 && watch.clear[2] > 0.0, "the tail touches");
    }
}

/// Not a gate: where each flight goes and when.
#[test]
#[ignore = "the flights' routes: run by hand"]
fn routes() {
    let _admit = Admit::new();
    for course in COURSES {
        let start = std::time::Instant::now();
        let mut f = course.start(&released());
        println!("{course:?}");
        let mut last = None;
        while f.input() {
            let snap = f.step();
            let k = f.engine.ticks();
            if k % 240 == 1 || f.engine.state.crashed {
                let p = pose(&f.engine.state, &f.engine.environment);
                println!(
                    "{k:6} h {:7.1} kt {:5.1} pitch {:6.1} roll {:6.1} hdg {:6.1} climb {:6.1} stall {:.2} contact {} {:?}",
                    p.height,
                    p.speed * 3600.0 / 1852.0,
                    p.pitch / DEG,
                    p.roll / DEG,
                    p.heading / DEG,
                    p.climb,
                    snap.sensors.stall,
                    f.engine.state.contact_mode,
                    if let Script::Spin(s) = f.script { Some(s) } else { None }
                );
            }
            last = Some(snap);
        }
        let r = f.engine.recording().unwrap();
        println!(
            "{course:?}: {} ticks, {} events, {} bytes, crashed {}, {:.1} s",
            f.engine.ticks(),
            r.body.events.len(),
            r.to_bytes().unwrap().len(),
            last.unwrap().state.crashed,
            start.elapsed().as_secs_f64()
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Each flight flown once and shared.

fn text(s: &SimulationState) -> String {
    serde_json::to_string(s).unwrap()
}

/// `s` without its memories, as text.
fn airplane(s: &SimulationState) -> String {
    text(&copy_without_flight_model(s))
}

/// What each tick left: its state and its frame, each digested.
#[derive(Clone, Debug, Default, PartialEq)]
struct Trace {
    states: Vec<[u8; 32]>,
    frames: Vec<[u8; 32]>,
}

impl Trace {
    fn push(&mut self, snapshot: &SimulationSnapshot) {
        self.states.push(Sha256::digest(text(&snapshot.state)).into());
        self.frames.push(Sha256::digest(serde_json::to_string(&snapshot.flight_model).unwrap()).into());
    }
}

fn assert_same(got: &Trace, states: &[[u8; 32]], frames: &[[u8; 32]], what: &str) {
    assert_eq!((got.states.len(), got.frames.len()), (states.len(), frames.len()), "{what}: ticks");
    let differs = |a: &[[u8; 32]], b: &[[u8; 32]]| a.iter().zip(b).position(|(a, b)| a != b);
    assert_eq!(differs(&got.states, states), None, "{what}: the first tick whose state differs");
    assert_eq!(differs(&got.frames, frames), None, "{what}: the first tick whose frame differs");
}

/// All that a flight resumes from: the public state with its memories, the inputs, and the script.
struct Checkpoint {
    tick: usize,
    state: SimulationState,
    controls: Controls,
    weather: Weather,
    script: Script,
}

struct Source {
    recording: Recording,
    bytes: Vec<u8>,
    trace: Trace,
    checkpoints: Vec<Checkpoint>,
    /// The airplane at the end, without its memories.
    end: String,
}

impl Course {
    /// T3's checkpoints: B's between its two contact phases, 10 m up; C's at its middle; D's once a
    /// second into the stall and once a turn into the spin.
    fn checkpoints(self) -> usize {
        match self {
            Course::Taxi | Course::Dive => 0,
            Course::Circuit | Course::Ridge => 1,
            Course::Spin => 2,
        }
    }

    fn at_checkpoint(self, i: usize, f: &Flying, stalled: usize) -> bool {
        let e = &f.engine;
        match (self, &f.script) {
            (Course::Circuit, _) => !e.state.contact_mode && pose(&e.state, &e.environment).height >= 10.0,
            (Course::Ridge, _) => e.ticks() == 600,
            (Course::Spin, Script::Spin(s)) if i == 0 => stalled >= 120 && s.side.is_none(),
            (Course::Spin, Script::Spin(s)) => s.turned.abs() >= TURN,
            _ => false,
        }
    }
}

/// `course` flown on `a` to its end; `before` sees the engine before every tick.
fn flown(course: Course, a: &AircraftDefinition, mut before: impl FnMut(&mut SimulationEngine)) -> Source {
    let mut f = course.start(a);
    let (mut trace, mut checkpoints, mut stalled) = (Trace::default(), vec![], 0);
    while f.input() {
        before(&mut f.engine);
        let snapshot = f.step();
        trace.push(&snapshot);
        stalled += usize::from(snapshot.sensors.stall >= 1.0);
        if checkpoints.len() < course.checkpoints() && course.at_checkpoint(checkpoints.len(), &f, stalled) {
            checkpoints.push(Checkpoint {
                tick: trace.states.len(),
                state: f.engine.state.clone(),
                controls: f.engine.controls,
                weather: f.engine.environment.weather,
                script: f.script,
            });
        }
    }
    assert_eq!(checkpoints.len(), course.checkpoints(), "{course:?}: its checkpoints");
    let recording = f.engine.recording().unwrap();
    let end = airplane(&f.engine.state);
    Source { bytes: recording.to_bytes().unwrap(), recording, trace, checkpoints, end }
}

fn source(course: Course) -> &'static Source {
    static SOURCES: [OnceLock<Source>; 5] = [const { OnceLock::new() }; 5];
    SOURCES[course as usize].get_or_init(|| flown(course, &released(), |_| {}))
}

/// A fresh engine that has flown on from `course`'s start in other weather, at another time and from
/// another seed (the dive's one tick ends it, so its engine hasn't flown), for a replay.
fn target(course: Course) -> Flying {
    let mut f = course.start(&released());
    f.engine.environment.weather = Weather::default();
    f.engine.environment.turbulence_seed = 999;
    if course != Course::Dive {
        for _ in 0..3 {
            f.step();
        }
    }
    f
}

/// `recording` replayed into a fresh engine to its end, a tick at a time.
fn replayed(course: Course, recording: &Recording) -> Trace {
    let mut f = target(course);
    let mut session = f.engine.begin_replay(recording.clone()).unwrap();
    let mut trace = Trace::default();
    loop {
        match session.advance(&mut f.engine, 1).unwrap() {
            ReplayProgress::Advanced { snapshot, .. } => trace.push(&snapshot),
            ReplayProgress::Complete(snapshot) => {
                trace.push(&snapshot);
                return trace;
            }
            ReplayProgress::WaitingForTerrain { tick, missing } => panic!("waiting at {tick}: {missing:?}"),
        }
    }
}

/// T1 for `recording`, returned as its bytes give it back.
fn round_trip(recording: &Recording, what: &str) -> Recording {
    assert_eq!(recording.header.version, 4, "{what}");
    assert_eq!(recording.header.physics_model, "vectorfs-native-m7-ground-wind-strips-v1", "{what}");
    let bytes = recording.to_bytes().unwrap();
    let decoded = Recording::from_bytes(&bytes, &released()).unwrap();
    assert_eq!(&decoded, recording, "{what}: decoded");
    assert_eq!(decoded.to_bytes().unwrap(), bytes, "{what}: encoded again");
    decoded
}

// ---------------------------------------------------------------------------------------------
// T1 and T2.

fn t1_and_t2(course: Course) {
    let _admit = Admit::new();
    let s = source(course);
    let decoded = round_trip(&s.recording, &format!("{course:?}"));
    for run in 0..2 {
        let what = format!("{course:?}, replay {run}");
        assert_same(&replayed(course, &decoded), &s.trace.states, &s.trace.frames, &what);
    }
    eprintln!("{course:?}: {} ticks, {} bytes, replayed twice", s.trace.states.len(), s.bytes.len());
}

#[test]
#[ignore = "slow (about 50 s in release); must pass before any change to the strips' recordings lands"]
fn t1_t2_the_taxi_round_trips_and_replays() {
    t1_and_t2(Course::Taxi);
}

#[test]
#[ignore = "slow (about 60 s in release); must pass before any change to the strips' recordings lands"]
fn t1_t2_the_take_off_and_landing_round_trips_and_replays() {
    t1_and_t2(Course::Circuit);
}

#[test]
fn t1_t2_the_ridge_the_spin_and_the_dive_round_trip_and_replay() {
    for course in [Course::Ridge, Course::Spin, Course::Dive] {
        t1_and_t2(course);
    }
    let _admit = Admit::new();
    // The dive's a wreck that kept the memory it had.
    let (a, dive) = (released(), Course::Dive);
    let mut f = dive.start(&a);
    let had = strips_memory(&f.engine.state).clone();
    assert!(f.input() && f.step().state.crashed);
    assert_eq!(strips_memory(&f.engine.state), &had);
}

/// Not one of the plan's: the taxi's first 12 s, so that every run of the suite replays the strips in
/// contact mode too.
#[test]
fn the_taxi_s_start_round_trips_and_replays() {
    let _admit = Admit::new();
    let mut f = Course::Taxi.start(&released());
    let mut trace = Trace::default();
    while f.engine.ticks() < 1440 && f.input() {
        trace.push(&f.step());
    }
    assert!(f.engine.state.contact_mode && trace.states.len() == 1440);
    let decoded = round_trip(&f.engine.recording().unwrap(), "the taxi's start");
    assert_same(&replayed(Course::Taxi, &decoded), &trace.states, &trace.frames, "the taxi's start");
}

// ---------------------------------------------------------------------------------------------
// T3.

/// `course` flown on from `at`, but with `state`: the ticks after it, their recording, and the
/// airplane at the end.
fn resumed(course: Course, at: &Checkpoint, state: SimulationState) -> (Trace, Recording, String) {
    let mut f = course.start(&released());
    f.engine.environment.weather = at.weather;
    f.engine.reset(state, at.controls).unwrap();
    f.engine.paused = false;
    f.script = at.script;
    let mut trace = Trace::default();
    while f.input() {
        trace.push(&f.step());
    }
    (trace, f.engine.recording().unwrap(), airplane(&f.engine.state))
}

fn t3(course: Course) {
    let _admit = Admit::new();
    let s = source(course);
    let a = released();
    for at in &s.checkpoints {
        let what = format!("{course:?} from tick {}", at.tick);
        // Through its text, as a file would keep it.
        let state: SimulationState = serde_json::from_str(&text(&at.state)).unwrap();
        let (trace, recording, end) = resumed(course, at, state);
        assert_eq!(end, s.end, "{what}: the end");
        let rest = (&s.trace.states[at.tick..], &s.trace.frames[at.tick..]);
        assert_same(&trace, rest.0, rest.1, &what);
        let decoded = round_trip(&recording, &what);
        for run in 0..2 {
            let replay = replayed(course, &decoded);
            assert_same(&replay, &trace.states, &trace.frames, &format!("{what}, replay {run}"));
        }
        // A lost memory shows in the airplane, at zero and at its targets there.
        let env = EnvironmentSnapshot {
            terrain: course.place().sampler(),
            weather: at.weather,
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let there = settled(&a, &at.state, &at.controls, &env);
        let memory = strips_memory(&at.state);
        let far = |m: &StripAerodynamicsState| {
            let pairs = memory.tail_downwash_mps.iter().zip(&m.tail_downwash_mps);
            let pairs = pairs.chain(memory.fin_sidewash_mps.iter().zip(&m.fin_sidewash_mps));
            pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
        };
        for (how, lost) in [("at zero", zero_memory(&a)), ("at its targets", there)] {
            let off = far(&lost);
            let state = with_memory(&at.state, lost);
            let (_, _, end) = resumed(course, at, state);
            assert_ne!(end, s.end, "{what}, the memory {how}: the same airplane");
            eprintln!("{what}, the memory {how}, up to {off:.2} m/s off: another end");
        }
    }
}

#[test]
#[ignore = "slow (about 70 s in release); must pass before any change to the strips' recordings lands"]
fn t3_the_take_off_and_landing_resumes_between_its_contact_phases() {
    t3(Course::Circuit);
}

#[test]
fn t3_the_ridge_and_the_spin_resume_from_their_state_and_memory() {
    t3(Course::Ridge);
    t3(Course::Spin);
}

/// Not a gate: what T3's circuit was doing when the ground's solve paused it, resumed with its
/// memory at its targets (m7-ground-pauses.md, P2).
#[test]
#[ignore = "a report, about 40 s in release"]
fn report_what_t3_s_circuit_was_doing_when_it_paused() {
    let _admit = Admit::new();
    let (course, a) = (Course::Circuit, released());
    let at = &source(course).checkpoints[0];
    let env = EnvironmentSnapshot {
        terrain: course.place().sampler(),
        weather: at.weather,
        utc: 1793545200000.0,
        turbulence_seed: 172,
    };
    let there = settled(&a, &at.state, &at.controls, &env);
    let mut f = course.start(&a);
    f.engine.environment.weather = at.weather;
    f.engine.reset(with_memory(&at.state, there), at.controls).unwrap();
    f.engine.paused = false;
    f.script = at.script;
    let capture = crate::ground::capture::Capture::new(1e-7);
    // As it was before a failing solve went on.
    crate::ground::pauses::under(crate::ground::pauses::ONE_ROUND, || {
        while f.input() {
            if f.engine.step().unwrap().paused {
                break;
            }
        }
    });
    let (p, c) = (pose(&f.engine.state, &f.engine.environment), &f.engine.controls);
    println!(
        "{:?} at tick {}, {:.1} kt, brakes {:.2} and {:.2}, rudder {:+.2}, aileron {:+.2}",
        f.engine.pause_reason,
        f.engine.ticks(),
        p.speed * 3600.0 / 1852.0,
        c.brake_left,
        c.brake_right,
        c.rudder,
        c.aileron
    );
    println!("{} solves; those at 1e-7 m/s or more:", capture.solves());
    for solve in capture.kept() {
        let (verdict, lines) = crate::ground::pauses::report(&solve);
        print!("    solve {}: {verdict}\n{lines}", solve.index);
    }
}

/// Not a gate: T3's whole circuit with the solves that fail going on (m7-ground-pauses.md, P4).
#[test]
#[ignore = "a trial, about 70 s in release"]
fn report_t3_s_circuit_with_the_failing_solves_going_on() {
    let ((), on) = super::ground_pauses::going_on(|| t3(Course::Circuit));
    let mut all = super::ground_pauses::WentOn::default();
    all.add(&on);
    println!("T3's circuit passes; {}", all.text());
}

// ---------------------------------------------------------------------------------------------
// T4.

#[test]
fn t4_waiting_consumes_nothing() {
    let _admit = Admit::new();
    let s = source(Course::Ridge);
    let mut waits = 0;
    let paused = flown(Course::Ridge, &released(), |e| {
        if e.ticks() == 400 {
            let before = e.held();
            e.paused = true;
            for _ in 0..120 {
                assert!(e.step().unwrap().paused);
                waits += 1;
            }
            assert_eq!(e.held(), before, "a paused step changed the engine");
            e.paused = false;
        }
    });
    assert_eq!(waits, 120);
    assert_eq!(paused.bytes, s.bytes, "the paused flight's recording");
    assert_same(&paused.trace, &s.trace.states, &s.trace.frames, "the paused flight");

    let mut f = target(Course::Ridge);
    let Place::Ridge(world) = f.place.clone() else { unreachable!() };
    let mut session = f.engine.begin_replay(s.recording.clone()).unwrap();
    let (mut trace, mut waited) = (Trace::default(), false);
    loop {
        if session.tick() == 300 && !waited {
            world.ready_center.store(false, Ordering::SeqCst);
            let before = f.engine.held();
            for _ in 0..120 {
                let waiting = session.advance(&mut f.engine, 1).unwrap();
                assert!(matches!(waiting, ReplayProgress::WaitingForTerrain { tick: 300, .. }));
            }
            assert_eq!((session.tick(), f.engine.held()), (300, before), "a wait changed the engine");
            world.ready_center.store(true, Ordering::SeqCst);
            waited = true;
        }
        match session.advance(&mut f.engine, 1).unwrap() {
            ReplayProgress::Advanced { snapshot, .. } => trace.push(&snapshot),
            ReplayProgress::Complete(snapshot) => {
                trace.push(&snapshot);
                break;
            }
            waiting => panic!("{waiting:?}"),
        }
    }
    assert!(waited);
    assert_same(&trace, &s.trace.states, &s.trace.frames, "the replay that waited");
}

// ---------------------------------------------------------------------------------------------
// T5.

#[test]
#[ignore = "slow (about 35 s in release); must pass before any change to the strips' recordings lands"]
fn t5_a_failed_solve_leaves_no_trace_in_the_recording() {
    let admit = Admit::new();
    let s = source(Course::Circuit);
    let contact: Vec<Fault> =
        (0..4).map(Fault::Substep).chain([Fault::Before, Fault::Targets, Fault::Snapshot]).collect();
    let air: Vec<Fault> =
        (1..=4).map(Fault::Stage).chain([Fault::Before, Fault::Targets, Fault::Snapshot]).collect();
    // The take-off roll's, the air's, and the landing roll's, ten ticks apart.
    let mut left = [contact.clone(), air, contact].map(VecDeque::from);
    let (mut flew, mut planted) = (false, 0);
    let faulted = flown(Course::Circuit, &released(), |e| {
        admit.fault(None);
        let p = pose(&e.state, &e.environment);
        let phase = match e.state.contact_mode {
            false if p.height >= 5.0 => 1,
            true if p.speed >= 10.0 => 2 * usize::from(flew),
            _ => return,
        };
        flew |= phase == 1;
        if !e.ticks().is_multiple_of(10) {
            return;
        }
        let Some(fault) = left[phase].pop_front() else { return };
        planted += 1;
        admit.fault(Some(fault));
        // The snapshot's fails after its tick is accepted: the flight's own next step meets it.
        if fault == Fault::Snapshot {
            return;
        }
        let before = e.held();
        let failed = e.step().unwrap();
        admit.fault(None);
        assert!(failed.paused && matches!(e.pause_reason, Some(PauseReason::AeroSolveFailed { .. })));
        assert_eq!(e.held(), before, "{fault:?} at tick {}", e.ticks());
        e.paused = false;
    });
    assert_eq!((planted, left.iter().all(VecDeque::is_empty)), (21, true), "every fault planted");
    assert_same(&faulted.trace, &s.trace.states, &s.trace.frames, "the flight that failed");
    assert!(faulted.bytes == s.bytes, "the flight that failed has another recording");
}

// ---------------------------------------------------------------------------------------------
// T6.

/// The path of every value in `v`, and the value.
fn values(v: &Value, at: &str, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Object(m) => m.iter().for_each(|(k, v)| values(v, &format!("{at}/{k}"), out)),
        Value::Array(a) => a.iter().enumerate().for_each(|(i, v)| values(v, &format!("{at}/{i}"), out)),
        _ => out.push((at.to_owned(), v.clone())),
    }
}

/// The path of every list in `v` that isn't empty.
fn lists(v: &Value, at: &str, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => m.iter().for_each(|(k, v)| lists(v, &format!("{at}/{k}"), out)),
        Value::Array(a) => {
            if !a.is_empty() {
                out.push(at.to_owned());
            }
            a.iter().enumerate().for_each(|(i, v)| lists(v, &format!("{at}/{i}"), out));
        }
        _ => {}
    }
}

fn strips_of(a: &AircraftDefinition) -> &StripAerodynamicsDefinition {
    a.flight_model.as_ref().unwrap().strips.as_ref().unwrap()
}

/// `a` with the value at `path` of its strip definition replaced; None if it's no definition then.
fn try_edited(a: &AircraftDefinition, path: &str, value: Value) -> Option<AircraftDefinition> {
    let mut d = serde_json::to_value(strips_of(a)).unwrap();
    *d.pointer_mut(path).unwrap() = value;
    let mut a = a.clone();
    a.flight_model.as_mut().unwrap().strips = Some(serde_json::from_value(d).ok()?);
    Some(a)
}

fn edited(a: &AircraftDefinition, path: &str, value: Value) -> AircraftDefinition {
    try_edited(a, path, value).unwrap_or_else(|| panic!("{path}: no definition"))
}

/// `a` with each number of its strip definition one ulp up (a count, one up), each zero's sign
/// turned, each name changed and each flag turned, one at a time: every value the definition's JSON
/// has, and the standing thrust's factor, which it leaves out at 1.
fn one_change_each(a: &AircraftDefinition) -> Vec<(String, AircraftDefinition)> {
    let mut all = vec![];
    values(&serde_json::to_value(strips_of(a)).unwrap(), "", &mut all);
    let mut changes = vec![];
    for (path, value) in all {
        let to = match &value {
            Value::Number(n) if n.is_f64() => {
                let x = n.as_f64().unwrap();
                if x == 0.0 {
                    changes.push((format!("{path}'s sign"), edited(a, &path, Value::from(-x))));
                }
                Value::from(x.next_up())
            }
            Value::Number(n) => Value::from(n.as_u64().unwrap() + 1),
            Value::Bool(b) => Value::from(!b),
            Value::String(s) if path.ends_with("/kind") => {
                Value::from(if s == "wing" { "fin" } else { "wing" })
            }
            Value::String(s) if path.ends_with("/control") => {
                Value::from(if s == "trim" { "flaps" } else { "trim" })
            }
            Value::String(s) => Value::from(format!("{s}2")),
            other => panic!("{path}: {other}"),
        };
        changes.push((path.clone(), edited(a, &path, to)));
    }
    let mut standing = a.clone();
    let factor = &mut standing.flight_model.as_mut().unwrap().strips.as_mut().unwrap().propeller;
    factor.standing_thrust_factor = factor.standing_thrust_factor.next_up();
    changes.push(("the standing thrust's factor".to_owned(), standing));
    changes
}

const INCOMPATIBLE: &str = "incompatible version, aircraft or duration";

fn incompatible<T>(r: Result<T, SimError>, what: &str) {
    match r {
        Err(SimError::InvalidRecording(why)) if why == INCOMPATIBLE => {}
        Err(e) => panic!("{what}: refused with {e:?}"),
        Ok(_) => panic!("{what}: taken"),
    }
}

/// `recording` refused by `engine`, which it leaves as it was.
fn refused(engine: &mut SimulationEngine, recording: Recording, what: &str) -> SimError {
    let before = engine.held();
    let error = engine.begin_replay(recording).map(drop).expect_err(what);
    assert_eq!(engine.held(), before, "{what}: the refusal changed the engine");
    error
}

#[test]
fn t6_a_changed_aircraft_is_refused_before_anything_is_replaced() {
    let _admit = Admit::new();
    let recording = &source(Course::Ridge).recording;
    let mut f = target(Course::Ridge);
    let before = f.engine.snapshot().unwrap();
    let changes = one_change_each(&released());
    eprintln!("{} changes", changes.len());
    assert!(changes.len() > 300, "the definition's values");
    let mut taken = 0;
    for (path, a) in changes {
        taken += usize::from(checked_group(&a, a.flight_model.as_ref().unwrap()).is_ok());
        let kept = std::mem::replace(&mut f.engine.aircraft, a);
        incompatible::<()>(Err(refused(&mut f.engine, recording.clone(), &path)), &path);
        f.engine.aircraft = kept;
        assert_eq!(f.engine.snapshot().unwrap(), before, "{path}: the target changed");
    }
    eprintln!("{taken} of them are definitions that pass the checks, refused by the digest alone");
    assert!(taken > 100);
}

/// Every edit of a header or an initial memory, the digests worked out again.
#[test]
fn t6_a_changed_memory_or_header_is_refused_before_anything_is_replaced() {
    let _admit = Admit::new();
    let recording = &source(Course::Ridge).recording;
    let mut f = target(Course::Ridge);
    let before = f.engine.snapshot().unwrap();
    type Edit = fn(&mut Recording);
    fn strips(r: &mut Recording) -> &mut Option<StripAerodynamicsState> {
        &mut r.body.initial.flight_model.as_mut().unwrap().strips
    }
    // The aircraft's groups first, then the state's own checks, then the digests.
    let evaluator = "flight model evaluator unavailable";
    let edits: [(&str, &str, Edit); 11] = [
        (INCOMPATIBLE, "no strip memory", |r| *strips(r) = None),
        (INCOMPATIBLE, "no ground memory", |r| r.body.initial.flight_model.as_mut().unwrap().ground = None),
        (INCOMPATIBLE, "no wind memory", |r| r.body.initial.flight_model.as_mut().unwrap().wind = None),
        (INCOMPATIBLE, "no memory", |r| r.body.initial.flight_model = None),
        (evaluator, "the tail's one short", |r| _ = strips(r).as_mut().unwrap().tail_downwash_mps.pop()),
        (evaluator, "the fin's one short", |r| _ = strips(r).as_mut().unwrap().fin_sidewash_mps.pop()),
        (evaluator, "the tail's one long", |r| strips(r).as_mut().unwrap().tail_downwash_mps.push(0.0)),
        (evaluator, "a NaN", |r| strips(r).as_mut().unwrap().tail_downwash_mps[3] = f64::NAN),
        (evaluator, "an infinity", |r| strips(r).as_mut().unwrap().fin_sidewash_mps[0] = f64::INFINITY),
        ("body size or checksum mismatch", "a stale digest", |r| {
            let x = &mut strips(r).as_mut().unwrap().tail_downwash_mps[3];
            *x = x.next_up();
        }),
        (INCOMPATIBLE, "another tick rate", |r| r.header.tick_rate = 60),
    ];
    for (why, what, edit) in edits {
        let mut r = recording.clone();
        edit(&mut r);
        if what != "a stale digest" {
            r.redigest(true).unwrap();
        }
        match refused(&mut f.engine, r.clone(), what) {
            SimError::InvalidRecording(w) | SimError::InvalidInput(w) if w == why => {}
            error => panic!("{what}: refused with {error:?}"),
        }
        assert!(Recording::from_bytes(&r.to_bytes().unwrap(), &released()).is_err(), "{what}: decoded");
        assert_eq!(f.engine.snapshot().unwrap(), before, "{what}: the target changed");
    }
    let ids = [
        crate::ground::live::MODEL_ID,
        crate::wind::field::GROUND_WIND_MODEL_ID,
        crate::wind::field::WIND_MODEL_ID,
        GROUND_MODEL_ID,
        crate::recording::SYSTEMS_PHYSICS_MODEL_ID,
        crate::recording::PHYSICS_MODEL_ID,
    ];
    for id in ids {
        let mut r = recording.clone();
        r.header.physics_model = id.to_owned();
        incompatible::<()>(Err(refused(&mut f.engine, r, id)), id);
    }
    for version in [1, 2, 3, 5] {
        let mut r = recording.clone();
        r.header.version = version;
        r.redigest(true).unwrap();
        refused(&mut f.engine, r, &format!("version {version}"));
    }
    assert_eq!(f.engine.snapshot().unwrap(), before, "the target changed");

    // One ulp on one entry of the memory is another valid recording, of another state: the memory's
    // own next ticks. The airplane's numbers are too coarse for an ulp; one part in a million on
    // the entry reaches them, and is another flight to its end.
    let s = source(Course::Ridge);
    for (what, change) in [("an ulp", f64::next_up as fn(f64) -> f64), ("a millionth", |x| x * (1.0 + 1e-6))]
    {
        let mut r = recording.clone();
        let x = &mut strips(&mut r).as_mut().unwrap().tail_downwash_mps[3];
        *x = change(*x);
        r.redigest(true).unwrap();
        let mut f = target(Course::Ridge);
        let mut session = f.engine.begin_replay(r).unwrap();
        let mut trace = Trace::default();
        while let ReplayProgress::Advanced { snapshot, .. } = session.advance(&mut f.engine, 1).unwrap() {
            trace.push(&snapshot);
        }
        let differ = trace.states.iter().zip(&s.trace.states).filter(|(a, b)| a != b).count();
        let ends = airplane(&f.engine.state) != s.end;
        eprintln!("{what} on an entry: {differ} ticks differ, and the airplane at the end: {ends}");
        assert!(differ > 0, "{what}: the memory isn't read");
        assert_eq!(ends, what == "a millionth", "{what}: the airplane at the end");
    }
}

// ---------------------------------------------------------------------------------------------
// T7.

fn t7(course: Course) {
    let a = released();
    let (recording, mut f, body) = {
        let _admit = Admit::new();
        let r = source(course).recording.clone();
        // The entry's the released definition's when the guard goes off.
        checked_group(&a, a.flight_model.as_ref().unwrap()).unwrap();
        (r.clone(), course.start(&a), r.body)
    };
    let (s, what) = (f.engine.state.clone(), format!("{course:?}"));
    let refused_group = |r: Result<(), SimError>, name: &str| match r {
        Err(SimError::InvalidInput(why)) if why == name => {}
        other => panic!("{what}: {other:?}"),
    };
    refused_group(checked_group(&a, a.flight_model.as_ref().unwrap()), "strip aerodynamics");
    refused_group(Strips::of(&a, &s).map(drop), "strip memory");
    let made = |body: RecordingBody| Recording::new(&a, 0.0, 172, recording.header.ticks, body);
    incompatible(made(body), &format!("{what}: new"));
    incompatible(recording.validate(&a), &format!("{what}: validate"));
    incompatible(Recording::from_bytes(&source(course).bytes, &a), &format!("{what}: from_bytes"));
    // The engine's own takes a snapshot first, which the evaluator refuses.
    match f.engine.recording() {
        Err(SimError::InvalidInput("flight model evaluator unavailable")) => {}
        other => panic!("{what}: the engine's recording: {other:?}"),
    }
    let what = format!("{what}: begin_replay");
    incompatible::<()>(Err(refused(&mut f.engine, recording, &what)), &what);
}

#[test]
fn t7_the_guard_off_refuses_every_strip_recording() {
    for course in [Course::Ridge, Course::Spin, Course::Dive] {
        t7(course);
    }
}

#[test]
#[ignore = "slow (about 35 s in release); must pass before any change to the strips' recordings lands"]
fn t7_the_guard_off_refuses_the_contact_flights_recordings() {
    t7(Course::Taxi);
    t7(Course::Circuit);
}

// ---------------------------------------------------------------------------------------------
// T8.

fn t8_cleared(course: Course) {
    let _admit = Admit::new();
    let s = source(course);
    let cleared = flown(course, &released(), |_| kept::clear());
    assert_same(&cleared.trace, &s.trace.states, &s.trace.frames, &format!("{course:?}, cleared"));
    assert!(cleared.bytes == s.bytes, "{course:?}, cleared: another recording");
}

#[test]
fn t8_the_ridge_the_spin_and_the_dive_are_the_same_with_nothing_kept() {
    for course in [Course::Ridge, Course::Spin, Course::Dive] {
        t8_cleared(course);
    }
}

#[test]
#[ignore = "slow (about 30 s in release); must pass before any change to the kept definition lands"]
fn t8_the_taxi_is_the_same_with_nothing_kept() {
    t8_cleared(Course::Taxi);
}

#[test]
#[ignore = "slow (about 35 s in release); must pass before any change to the kept definition lands"]
fn t8_the_take_off_and_landing_is_the_same_with_nothing_kept() {
    t8_cleared(Course::Circuit);
}

/// How many definitions `f` checks and prepares.
fn prepares<T>(f: impl FnOnce() -> T) -> (u64, T) {
    let before = kept::PREPARED.get();
    let result = f();
    (kept::PREPARED.get() - before, result)
}

#[test]
fn t8_any_change_of_the_key_is_checked_and_prepared_again() {
    let a = released();
    let original = kept::prepared(&a, strips_of(&a)).unwrap();
    assert_eq!(prepares(|| kept::prepared(&a, strips_of(&a)).unwrap()).0, 0, "the entry is used");
    let mut changes = one_change_each(&a);
    let json = serde_json::to_value(strips_of(&a)).unwrap();
    // Each list one short; a point's three numbers and a table's rows of two can't be.
    let (mut paths, mut short) = (vec![], 0);
    lists(&json, "", &mut paths);
    for path in paths {
        let mut list = json.pointer(&path).unwrap().as_array().unwrap().clone();
        list.pop();
        if let Some(b) = try_edited(&a, &path, Value::Array(list)) {
            changes.push((format!("{path}, one short"), b));
            short += 1;
        }
    }
    let signs = changes.iter().filter(|(path, _)| path.ends_with("sign")).count();
    for (what, x) in [("the wing's area", 0), ("the propeller's diameter", 1)] {
        let mut a = a.clone();
        let x = if x == 0 { &mut a.wing_area } else { &mut a.prop_diameter };
        *x = x.next_up();
        changes.push((what.to_owned(), a));
    }
    let mut failed = 0;
    for (path, b) in &changes {
        let check = || kept::prepared(b, strips_of(b)).map_err(|e| e.to_string());
        let (first, got) = prepares(check);
        assert_eq!(first, 1, "{path}: the change wasn't seen");
        let (second, again) = prepares(check);
        assert_eq!(got, again, "{path}: the next call's answer");
        assert_eq!(second, u64::from(got.is_err()), "{path}: a pass is kept and a failure isn't");
        failed += usize::from(got.is_err());
        // And back: the original's own again, and still the entry if the change failed.
        let (back, now) = prepares(|| kept::prepared(&a, strips_of(&a)).unwrap());
        assert_eq!((back, now == original), (u64::from(got.is_ok()), true), "{path}: the original again");
    }
    eprintln!(
        "{} changes, {signs} of them a zero's sign and {} a list's length; {failed} fail a check",
        changes.len(),
        short
    );
    assert!(short > 20);
    assert!(signs > 0 && failed > 0 && failed < changes.len());
}

#[test]
fn t8_two_aircraft_in_turns_are_each_as_flown_alone() {
    let _admit = Admit::new();
    let mut other = released();
    other.flight_model.as_mut().unwrap().strips.as_mut().unwrap().interference.fin_sideslip_factor *= 1.01;
    let alone = [source(Course::Ridge), &flown(Course::Ridge, &other, |_| {})];
    assert_ne!(alone[0].trace.states, alone[1].trace.states, "they're different airplanes");
    let mut both = [released(), other].map(|a| (Course::Ridge.start(&a), Trace::default()));
    let (n, ()) = prepares(|| {
        while both[0].0.input() & both[1].0.input() {
            for (f, trace) in &mut both {
                trace.push(&f.step());
            }
        }
    });
    for ((_, trace), alone) in both.iter().zip(alone) {
        assert_same(trace, &alone.trace.states, &alone.trace.frames, "in turns");
    }
    assert!(n >= 2 * 1200, "each turn prepared its own: {n}");
}

// ---------------------------------------------------------------------------------------------
// T9.

#[test]
fn t9_the_definition_is_prepared_once() {
    let _admit = Admit::new();
    let mut f = Course::Circuit.start(&released());
    kept::clear();
    let run = |f: &mut Flying, ticks: usize| {
        prepares(|| {
            let mut contact = 0;
            for _ in 0..ticks {
                assert!(f.input());
                f.step();
                contact += usize::from(f.engine.state.contact_mode);
            }
            contact
        })
    };
    assert_eq!(run(&mut f, 1200), (1, 1200), "on the runway");
    let (more, contact) = run(&mut f, 3600);
    assert_eq!(more, 0, "through the take-off and in the air");
    assert!((1..3600 - 600).contains(&contact), "it flew: {contact} ticks in contact");
}

// ---------------------------------------------------------------------------------------------
// Reported, with one limit: the tick's cost.

#[test]
#[ignore = "step 6's reported cost: run by hand, in release, alone"]
fn report_6_the_tick_s_cost() {
    let _admit = Admit::new();
    let a = released();
    let start = std::time::Instant::now();
    for _ in 0..10_000 {
        std::hint::black_box(kept::prepared(std::hint::black_box(&a), strips_of(&a)).unwrap());
    }
    println!("a comparison: {:.2} µs", start.elapsed().as_secs_f64() * 1e2);
    for at in [At::Air, At::Runway] {
        for (name, a) in [("ground, wind and strips", released()), ("without", trainer_m7_ground_wind())] {
            let mut engine = gate_s::engine_on(a, at, Weather::default());
            gate_s::fly(&mut engine, 120);
            EVALUATIONS.set(0);
            let (prepared, mut us) = prepares(|| {
                (0..1200)
                    .map(|_| {
                        let start = std::time::Instant::now();
                        gate_s::fly(&mut engine, 1);
                        start.elapsed().as_secs_f64() * 1e6
                    })
                    .collect::<Vec<f64>>()
            });
            us.sort_by(f64::total_cmp);
            println!(
                "{at:?}, {name}: median {:.0} µs, p99 {:.0} µs, prepared {prepared} times, {:.2} strips \
                 evaluations a tick, contact at the end {}",
                us[600],
                us[1188],
                EVALUATIONS.get() as f64 / 1200.0,
                engine.state.contact_mode
            );
            assert!(us[1188] < 6000.0, "the plan's ceiling");
        }
    }
}
