//! The ground's pauses, G's gates that fly (docs/design/m7-ground-pauses.md, GG2 to GG4 and GG6's
//! second half), fixed before they ran. GG1 is the standing suite; GG5, GG7 and GG6's made-up solve
//! are beside the solver (ground/solver/pauses.rs).
mod behind;

use std::collections::BTreeMap;
use std::time::Instant;

use vfs_core::geodesy::{from_ecef, ned_basis};
use vfs_core::math::scale;
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{AircraftDefinition, Controls, EnvironmentSnapshot, SimulationState};

use super::fit::optimizer::{in_order, threads};
use super::gate_a::{parked, released, runway_ready, windy};
use super::gate_h::{FULL_FUEL, KT, LIGHT_FUEL};
use super::gate_s::range;
use super::gate_t::{settled, with_memory};
use super::live::Admit;
use crate::aircraft::trainer_m7_ground_wind;
use crate::dynamics::PHYSICS_DT;
use crate::engine::{PauseReason, SimulationEngine};
use crate::ground::pilot::{Pilot, pose};
use crate::ground::replay_gate::{self, Change, World};
use crate::ground::{capture::Capture, pauses};
use crate::stance::worn;
use crate::trim::{InitialCondition, create_state_with_systems, drifting};

/// What a flight's next tick gets, or None once it's over.
type Script = Box<dyn FnMut(&SimulationEngine) -> Option<Controls>>;

/// One flight's own log.
#[derive(Default)]
struct Flown {
    ticks: usize,
    /// The ground's solve paused it: where, and what it said.
    paused: Option<String>,
    crashed: bool,
    /// The solves that went on: their rounds, and what each left.
    went_on: Vec<(usize, f64)>,
    /// The ticks with such a solve.
    with: usize,
    /// The most rounds that went on in one tick, past each solve's first, and the tick.
    most: (usize, usize),
    /// What each such solve was doing.
    verdicts: Vec<String>,
}

fn fly((mut engine, mut script): (SimulationEngine, Script)) -> Flown {
    let mut f = Flown::default();
    // It keeps the solves that go on, and none that passes leaves a metre a second.
    let capture = Capture::new(1.0);
    pauses::WENT_ON.with(|w| w.take());
    while let Some(c) = script(&engine) {
        engine.set_controls(c).unwrap();
        let paused = engine.step().unwrap().paused;
        let on = pauses::WENT_ON.with(|w| w.take());
        if !on.is_empty() {
            f.with += 1;
            f.most = f.most.max((on.iter().map(|w| w.0 - 1).sum(), f.ticks));
            f.went_on.extend(on);
        }
        if paused {
            match &engine.pause_reason {
                Some(PauseReason::Crashed) => f.crashed = true,
                other => f.paused = Some(format!("tick {}: {other:?}", f.ticks)),
            }
            break;
        }
        f.ticks += 1;
    }
    f.verdicts = capture.kept().iter().map(|c| pauses::report(c).0).collect();
    f
}

/// How long a flight's `tick` takes, ms: with each solve stopped at 48 sweeps, as before G, and then
/// with G. The first is of a tick that pauses at the solve that misses, so it's cut short.
fn cost((mut engine, mut script): (SimulationEngine, Script), tick: usize) -> [f64; 2] {
    let mut next = |engine: &mut SimulationEngine| {
        let c = script(engine).expect("the flight reaches the tick");
        engine.set_controls(c).unwrap();
    };
    for _ in 0..tick {
        next(&mut engine);
        assert!(!engine.step().unwrap().paused);
    }
    next(&mut engine);
    let timed = |engine: &mut SimulationEngine| {
        let start = Instant::now();
        let paused = engine.step().unwrap().paused;
        (1e3 * start.elapsed().as_secs_f64(), paused)
    };
    let mut before: Vec<f64> = pauses::under(pauses::ONE_ROUND, || {
        (0..21)
            .map(|_| {
                let (ms, paused) = timed(&mut engine);
                assert!(paused, "a solve misses in this tick");
                engine.paused = false;
                ms
            })
            .collect()
    });
    before.sort_by(f64::total_cmp);
    let (ms, paused) = timed(&mut engine);
    assert!(!paused);
    [before[10], ms]
}

/// A gate over its flights: each passes with no pause, no solve over 10 rounds, at most `share` of its
/// ticks with a solve that goes on, and no tick that adds more than 8 rounds.
struct Gate {
    name: &'static str,
    share: Option<f64>,
    flights: usize,
    ticks: usize,
    with: usize,
    crashed: usize,
    /// The flights with a solve that goes on, which are those that paused before G.
    any: usize,
    rounds: BTreeMap<usize, usize>,
    left: f64,
    verdicts: BTreeMap<String, usize>,
    failures: Vec<String>,
    /// The most rounds that went on in one tick, its flight's number and the tick.
    worst: (usize, usize, usize),
}

impl Gate {
    fn new(name: &'static str, share: Option<f64>) -> Self {
        Gate {
            name,
            share,
            flights: 0,
            ticks: 0,
            with: 0,
            crashed: 0,
            any: 0,
            rounds: BTreeMap::new(),
            left: 0.0,
            verdicts: BTreeMap::new(),
            failures: vec![],
            worst: (0, 0, 0),
        }
    }

    fn add(&mut self, what: &str, f: Flown) {
        let number = self.flights;
        self.flights += 1;
        self.ticks += f.ticks;
        self.with += f.with;
        self.crashed += usize::from(f.crashed);
        self.any += usize::from(!f.went_on.is_empty());
        self.worst = self.worst.max((f.most.0, number, f.most.1));
        for &(rounds, left) in &f.went_on {
            *self.rounds.entry(rounds).or_default() += 1;
            self.left = self.left.max(left);
        }
        for v in f.verdicts {
            *self.verdicts.entry(v).or_default() += 1;
        }
        let mut fails = |why: String| self.failures.push(format!("{what}: {why}"));
        if let Some(why) = f.paused {
            fails(why);
        }
        if let Some(most) = f.went_on.iter().map(|w| w.0).max().filter(|&m| m > 10) {
            fails(format!("a solve took {most} rounds"));
        }
        if self.share.is_some_and(|share| f.with as f64 > share * f.ticks as f64) {
            fails(format!("{} of its {} ticks have a solve that goes on", f.with, f.ticks));
        }
        if f.most.0 > 8 {
            fails(format!("tick {} adds {} rounds", f.most.1, f.most.0));
        }
    }

    /// The report, the worst tick's cost and the verdict. `again` starts a flight by its number.
    fn end(self, again: impl Fn(usize) -> (SimulationEngine, Script)) {
        let list = |m: &BTreeMap<usize, usize>| {
            m.iter().map(|(r, n)| format!("{r}: {n}")).collect::<Vec<_>>().join(", ")
        };
        println!(
            "{}: {} flights, {} ticks, {} crashed; {} have a solve that goes on, in {} ticks; {} such \
             solves, by rounds {}; at most {:.1e} m/s left",
            self.name,
            self.flights,
            self.ticks,
            self.crashed,
            self.any,
            self.with,
            self.rounds.values().sum::<usize>(),
            list(&self.rounds),
            self.left
        );
        println!("{}: what they were doing: {:?}", self.name, self.verdicts);
        let (most, flight, tick) = self.worst;
        if most > 0 {
            let mut ms: Vec<[f64; 2]> = (0..5)
                .map(|_| {
                    let _admit = Admit::new();
                    cost(again(flight), tick)
                })
                .collect();
            ms.sort_by(|a, b| a[1].total_cmp(&b[1]));
            println!(
                "{}: the worst tick adds {most} rounds: tick {tick} of flight {flight}, {:.3} ms, where with \
                 48 sweeps it stops after {:.3} ms",
                self.name, ms[2][1], ms[2][0]
            );
        }
        self.failures.iter().take(40).for_each(|f| println!("{} fails: {f}", self.name));
        assert!(self.failures.is_empty(), "{}: {} failures", self.name, self.failures.len());
    }
}

/// Flies `count` flights of `start` and judges them.
fn gate(
    name: &'static str,
    share: Option<f64>,
    count: usize,
    start: impl Fn(usize) -> (String, SimulationEngine, Script) + Sync,
) {
    let mut gate = Gate::new(name, share);
    let flown = in_order(count, threads(), |k| {
        let _admit = Admit::new();
        let (what, engine, script) = start(k);
        (what, fly((engine, script)))
    });
    flown.into_iter().for_each(|(what, f)| gate.add(&what, f));
    gate.end(|k| {
        let (_, engine, script) = start(k);
        (engine, script)
    });
}

/// The players' airplane, or the released one with the strips.
fn airplane(strips: bool) -> AircraftDefinition {
    if strips { released() } else { trainer_m7_ground_wind() }
}

pub(super) fn engine(
    a: AircraftDefinition,
    strips: bool,
    env: EnvironmentSnapshot,
    s: SimulationState,
    c: Controls,
) -> SimulationEngine {
    let s = if strips { with_memory(&s, settled(&a, &s, &c, &env)) } else { s };
    let mut engine = SimulationEngine::from_state(env, s, c, a).unwrap();
    engine.paused = false;
    engine
}

fn named(strips: bool, wind: &str, rest: &str) -> String {
    format!("{}, {wind}, {rest}", if strips { "strips" } else { "no strips" })
}

/// `k` as digits in `bases`, the last the fastest.
fn digits<const N: usize>(mut k: usize, bases: [usize; N]) -> [usize; N] {
    let mut out = [0; N];
    for i in (0..N).rev() {
        out[i] = k % bases[i];
        k /= bases[i];
    }
    assert_eq!(k, 0);
    out
}

/// Cold and dark on the parking brake for 20 s.
fn gg2(k: usize) -> (String, SimulationEngine, Script) {
    let [strips, light, rough, kt, from] = digits(k, [2, 2, 2, 4, 48]);
    let (strips, light, rough) = (strips == 1, light == 1, rough == 1);
    let (kt, from) = ([4.0, 7.0, 12.0, 20.0][kt], 7.5 * from as f64 + 3.75);
    let a = airplane(strips);
    let env = windy(range(), kt, from, rough);
    let at = InitialCondition { fuel: Some(if light { LIGHT_FUEL } else { FULL_FUEL }), ..parked() };
    let (s, c) = create_state_with_systems(&a, &env, &at, 0.0, SystemsInitialCondition::ColdAndDark).unwrap();
    assert!(c.systems.unwrap().parking_brake);
    let mut engine = SimulationEngine::from_state(env, s, c, a).unwrap();
    engine.paused = false;
    let script = move |e: &SimulationEngine| (e.ticks() < 2400).then_some(c);
    let fuel = if light { "light" } else { "full fuel" };
    let wind = format!("{kt} kt from {from}°{}", if rough { ", gusts" } else { "" });
    (named(strips, &wind, fuel), engine, Box::new(script))
}

#[test]
#[ignore = "gate GG2, 1,536 starts of 20 s: by hand, in release, once"]
fn gg2_parked_on_new_starts() {
    gate("GG2", None, 1536, gg2);
}

/// T1's taxi, in its own world, in another wind.
fn gg3(k: usize) -> (String, SimulationEngine, Script) {
    let [strips, rough, kt, from] = digits(k, [2, 2, 4, 16]);
    let (strips, rough) = (strips == 1, rough == 1);
    let (kt, from) = ([5.0, 10.0, 15.0, 20.0][kt], 22.5 * from as f64);
    let world = World::new(0, Change::None);
    let under = if strips { worn(trainer_m7_ground_wind()) } else { trainer_m7_ground_wind() };
    let (start, c) = replay_gate::engine_with(world.clone(), 0.0, under, 172);
    let env = windy(start.environment, kt, from, rough);
    let engine = engine(airplane(strips), strips, env, start.state, c);
    let mut taxi = replay_gate::Script::Taxi(Default::default());
    let script = move |e: &SimulationEngine| taxi.next(e, &c, &world);
    let wind = format!("{kt} kt from {from}°{}", if rough { ", gusts" } else { "" });
    (named(strips, &wind, "the taxi"), engine, Box::new(script))
}

#[test]
#[ignore = "gate GG3, 256 taxis of 60 s: by hand, in release, once"]
fn gg3_ordinary_taxiing() {
    gate("GG3", Some(1e-3), 256, gg3);
}

const BRAKES: [(&str, [f64; 2]); 5] = [
    ("no brake", [0.0, 0.0]),
    ("half brakes", [0.5, 0.5]),
    ("full brakes", [1.0, 1.0]),
    ("the left brake", [1.0, 0.0]),
    ("the right brake", [0.0, 1.0]),
];

/// The most a roll takes, s: without brakes the engine's idle may keep it rolling for good.
const ROLL_S: f64 = 180.0;

/// On its wheels at 50 kt heading north with full flaps and the engine at idle, the heading and the
/// wings held as the landing's pilot holds them, until it's stood still for 3 s.
fn gg4(k: usize) -> (String, SimulationEngine, Script) {
    let [strips, brake, wind] = digits(k, [2, 5, 7]);
    let strips = strips == 1;
    let (name, [left, right]) = BRAKES[brake];
    // From the east, positive, and the west.
    let kt: f64 = [0.0, 5.0, 10.0, 15.0, -5.0, -10.0, -15.0][wind];
    let a = airplane(strips);
    let env = windy(range(), kt.abs(), if kt < 0.0 { 270.0 } else { 90.0 }, false);
    let (mut s, c) = runway_ready(&a, &env, &parked()).unwrap();
    let at = from_ecef(s.position);
    s.velocity = scale(ned_basis(at.lat, at.lon)[0], 50.0 * KT);
    s.wheels = std::array::from_fn(|i| 50.0 * KT / a.gear[i].radius);
    let mut systems = c.systems;
    systems.as_mut().unwrap().parking_brake = false;
    let c = Controls { systems, throttle: 0.0, flaps: 1.0, brake_left: left, brake_right: right, ..c };
    s.surfaces[3] = a.limits.flaps;
    let engine = engine(a, strips, env, s, c);
    let mut still = 0.0;
    let script = move |e: &SimulationEngine| {
        let p = pose(&e.state, &e.environment);
        still = if p.speed < 0.05 { still + PHYSICS_DT } else { 0.0 };
        let c = Controls { rudder: Pilot::rudder(&p), aileron: Pilot::aileron(&p), ..c };
        (still < 3.0 && f64::from(e.ticks()) * PHYSICS_DT < ROLL_S).then_some(c)
    };
    let side = if kt < 0.0 { "west" } else { "east" };
    (named(strips, &format!("{} kt from the {side}", kt.abs()), name), engine, Box::new(script))
}

#[test]
#[ignore = "gate GG4, 70 landing rolls: by hand, in release, once"]
fn gg4_landing_rolls() {
    gate("GG4", Some(1e-3), 70, gg4);
}

/// The starts are what the gates say they are. It reads no solve.
#[test]
fn the_gates_starts_are_as_fixed() {
    let _admit = Admit::new();
    assert_eq!(digits(1535, [2, 2, 2, 4, 48]), [1, 1, 1, 3, 47]);
    assert_eq!(gg2(1535).0, "strips, 20 kt from 356.25°, gusts, light");
    assert_eq!(gg3(255).0, "strips, 20 kt from 337.5°, gusts, the taxi");
    let (what, engine, mut script) = gg4(69);
    assert_eq!(what, "strips, 15 kt from the west, the right brake");
    let p = pose(&engine.state, &engine.environment);
    // On its wheels: where the CG is at rest.
    let up = if crate::stance::on_the_first() { 1.32 } else { 1.045_163 };
    assert!((p.speed - 50.0 * KT).abs() < 1e-9 && p.climb.abs() < 1e-9);
    assert!((p.height - up).abs() < 1e-6, "{} m", p.height);
    let c = script(&engine).unwrap();
    assert_eq!((c.brake_left, c.brake_right, c.throttle, c.flaps), (0.0, 1.0, 0.0, 1.0));
    assert!(!c.systems.unwrap().parking_brake);
}

/// The log and the cost, on a start of the trial's whose solve is known to miss after 48 sweeps and to
/// meet the limit after 96: 5 kt from 262.5°, without the strips. The start moves with the wind, as it did
/// when it was found (docs/design/m8-runway-start-in-wind.md); at rest it doesn't miss.
#[test]
fn a_known_pause_is_logged_and_timed() {
    let _admit = Admit::new();
    let start = || -> (SimulationEngine, Script) {
        let env = windy(range(), 5.0, 262.5, false);
        let a = trainer_m7_ground_wind();
        let cold = SystemsInitialCondition::ColdAndDark;
        let (s, c) = drifting(|| create_state_with_systems(&a, &env, &parked(), 0.0, cold)).unwrap();
        let mut engine = SimulationEngine::from_state(env, s, c, a).unwrap();
        engine.paused = false;
        (engine, Box::new(move |e: &SimulationEngine| (e.ticks() < 360).then_some(c)))
    };
    let f = fly(start());
    assert_eq!((f.ticks, f.paused, f.crashed, f.with, f.most.0), (360, None, false, 1, 1));
    assert_eq!(f.went_on.iter().map(|w| w.0).collect::<Vec<_>>(), [2]);
    assert_eq!(f.verdicts, ["slow, held, stop"]);
    // `cost` asserts for itself that the tick pauses under 48 sweeps and not with G.
    assert!(cost(start(), f.most.1).iter().all(|ms| *ms > 0.0));
    // The same flight as it was before G pauses at that tick.
    let before = pauses::under(pauses::ONE_ROUND, || fly(start()));
    assert_eq!((before.ticks, before.went_on.len()), (f.most.1, 0));
    assert!(before.paused.is_some());
}
