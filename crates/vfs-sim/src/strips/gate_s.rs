//! M7 slice 2 step 5's gates (docs/design/m7-strip-step5.md), but S1, which is the existing gates,
//! S5 and the landing roll of S7, which are beside the ground-roll harness (ground/taxi/air.rs).
//!
//! "To the bit" compares `to_bits`, or JSON or `{:?}` text, both of which print an f64 so that it
//! reads back to the bit, the sign of a zero included.
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use vfs_core::flight_model::{
    FLIGHT_MODEL_SCHEMA_VERSION, FlightModelDefinition, FlightModelState, StripAerodynamicsState,
    WindDisturbanceState,
};
use vfs_core::geodesy::{EARTH_RATE, from_ecef, ned_basis, normal_gravity};
use vfs_core::math::{DEG, Vec3, cross, norm, rotate, scale, sub, unrotate};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{
    AircraftDefinition, AutopilotCommand, Controls, EnvironmentSnapshot, SimulationSnapshot, SimulationState,
    VerticalMode, Weather,
};

use super::evaluate::{Commands, Downwash, try_evaluate_with};
use super::flight::{Flight, Harness, Shadow, shadowed, trim_strips};
use super::gate_h::{FULL_FUEL, condition, env, memory_bits, state_bits, the_harness};
use super::gate7::{Model, flights};
use super::geometry::{FIN, TAIL, WING, prepare};
use super::live::{Admit, EVALUATIONS, Fault, GROUND_MODEL_ID, GROUND_WIND_MODEL_ID, Strips};
use super::profile::strip_profile;
use crate::aerodynamics::{evaluate_forces_legacy_view, evaluate_forces_without_airframe};
use crate::aircraft::{trainer, trainer_m7_ground, trainer_m7_ground_wind, trainer_with_systems};
use crate::dynamics::{PHYSICS_DT, advance, advance_with_autopilot, copy_without_flight_model};
use crate::engine::{PauseReason, SimulationEngine};
use crate::error::{AeroSolveFailure, AeroSystem, SimError};
use crate::ground::live as ground_live;
use crate::terrain::AnalyticTerrain;
use crate::trim::{InitialCondition, create_state_with_systems, trim_installed};
use crate::wind::dryden::DrydenOutput;
use crate::wind::field::{self as wind_field, TickAirField, with_active_field};

/// Step 4's three hands-off flights: the flaps, and the start's speed, kt.
const HANDS_OFF: [(&str, f64, f64); 3] =
    [("flaps 0, 90 kt", 0.0, 90.0), ("flaps 10, 80 kt", 1.0 / 3.0, 80.0), ("flaps 30, 80 kt", 1.0, 80.0)];

// ---------------------------------------------------------------------------------------------
// The guarded installations and their starts.

/// `a` as the strips fly it: on their wheels, with [`grouped`]'s group.
pub(super) fn with_group(a: AircraftDefinition) -> AircraftDefinition {
    grouped(crate::stance::worn(a))
}

/// `a` on its own wheels with the profile's strip group, and the model ID its groups go by.
pub(super) fn grouped(mut a: AircraftDefinition) -> AircraftDefinition {
    let model = a.flight_model.as_mut().expect("a flight model");
    model.strips = Some(strip_profile().0);
    let id = if model.wind.is_some() { GROUND_WIND_MODEL_ID } else { GROUND_MODEL_ID };
    model.model_id = id.to_owned();
    a
}

/// The ground installation with the group, and with the wind's if `wind`, without thermals: what
/// they add in calm weather isn't zero.
pub(super) fn installation(wind: bool) -> AircraftDefinition {
    if !wind {
        return with_group(trainer_m7_ground());
    }
    let mut a = with_group(trainer_m7_ground_wind());
    a.flight_model.as_mut().unwrap().wind.as_mut().unwrap().thermals = None;
    a
}

/// `s` as `a`'s public state: its groups' memories at their starts, the strips' `strips`.
pub(super) fn public(
    a: &AircraftDefinition,
    s: &SimulationState,
    strips: &StripAerodynamicsState,
) -> SimulationState {
    let model = a.flight_model.as_ref().unwrap();
    let profile = model.ground.as_ref().unwrap();
    SimulationState {
        flight_model: Some(FlightModelState {
            ground: Some(ground_live::parked_memory(a, profile).unwrap()),
            wind: model.wind.as_ref().map(|_| WindDisturbanceState::default()),
            strips: model.strips.as_ref().map(|_| strips.clone()),
        }),
        ..s.clone()
    }
}

/// The strips' trim over `env()` at `kt` and `flaps`, on the systems trainer, its systems running.
pub(super) fn trimmed_with_systems(kt: f64, flaps: f64) -> (Flight, Controls) {
    trimmed_with_systems_on(&the_harness(), kt, flaps)
}

pub(super) fn trimmed_with_systems_on(h: &Harness, kt: f64, flaps: f64) -> (Flight, Controls) {
    let (env, at) = (env(), condition(kt, FULL_FUEL, 0.0));
    let (flight, c, _) = trim_strips(h, &env, &at, flaps, &mut h.scratch()).expect("the strips trim");
    let (running, rc) =
        create_state_with_systems(&trainer_with_systems(), &env, &at, 0.0, SystemsInitialCondition::Running)
            .unwrap();
    let state = SimulationState { systems: running.systems, ..flight.state };
    (Flight { state, memory: flight.memory }, Controls { systems: rc.systems, ..c })
}

/// A level range at sea level.
pub(super) fn range() -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: Weather::default(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    }
}

/// At rest on the range, heading north, the systems running, the strips settled; full throttle, so
/// that it takes off.
fn on_the_runway() -> (Flight, Controls) {
    let at = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 1.32,
        fuel: Some(FULL_FUEL),
        ..Default::default()
    };
    let a = trainer_with_systems();
    let (state, c) =
        create_state_with_systems(&a, &range(), &at, 0.0, SystemsInitialCondition::Running).unwrap();
    let c = Controls { throttle: 1.0, ..c };
    let h = Harness::with_systems(a, strip_profile().0).unwrap();
    let memory = h.initial_memory(&range(), &state, &c, &mut h.scratch()).unwrap();
    (Flight { state, memory }, c)
}

pub(super) fn weather(turbulence: f64) -> Weather {
    Weather { wind_direction: 240.0, wind_speed: 4.0, gust: 4.0, turbulence, ..Weather::default() }
}

/// Where the engines start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum At {
    /// Trimmed at 90 kt, 10 km up.
    Air,
    /// The take-off roll's start.
    Runway,
}

/// An engine on `a` from `at`, not paused.
pub(super) fn engine_on(a: AircraftDefinition, at: At, weather: Weather) -> SimulationEngine {
    let (env, (flight, c)) = match at {
        At::Air => (env(), trimmed_with_systems(90.0, 0.0)),
        At::Runway => (range(), on_the_runway()),
    };
    let state = public(&a, &flight.state, &flight.memory);
    let env = EnvironmentSnapshot { weather, ..env };
    let mut engine = SimulationEngine::from_state(env, state, c, a).expect("the engine takes the group");
    engine.paused = false;
    engine
}

pub(super) fn fly(engine: &mut SimulationEngine, ticks: usize) -> SimulationSnapshot {
    let mut last = None;
    for k in 0..ticks {
        let snap = engine.step().unwrap_or_else(|e| panic!("tick {k}: {e}"));
        assert!(!snap.paused, "tick {k}: paused, {:?}", engine.pause_reason);
        last = Some(snap);
    }
    last.unwrap()
}

/// `s` without its flight model, as text.
fn public_text(s: &SimulationState) -> String {
    format!("{:?}", copy_without_flight_model(s))
}

pub(super) fn strips_memory(s: &SimulationState) -> &StripAerodynamicsState {
    s.flight_model.as_ref().and_then(|f| f.strips.as_ref()).expect("strip memory")
}

// ---------------------------------------------------------------------------------------------
// S2, the guard.

fn invalid<T>(r: Result<T, SimError>, why: &str, what: &str) {
    match r {
        Err(SimError::InvalidInput(w)) if w == why => {}
        Err(e) => panic!("{what}: {e:?}, not {why}"),
        Ok(_) => panic!("{what}: taken"),
    }
}

/// Every entry point that takes a state refuses `a` with `s`, and leaves the engine as it was.
/// `factory` is an engine on the factory `a` was made from.
fn refused(what: &str, a: &AircraftDefinition, s: &SimulationState, factory: &mut SimulationEngine) {
    const WHY: &str = "flight model evaluator unavailable";
    let (env, c) = (factory.environment.clone(), factory.controls);
    let from = SimulationEngine::from_state(env.clone(), s.clone(), c, a.clone());
    invalid(from, WHY, &format!("{what}: from_state"));
    let (kept, state) = (factory.aircraft.clone(), factory.state.clone());
    factory.aircraft = a.clone();
    let before = factory.held();
    invalid(factory.reset(s.clone(), c), WHY, &format!("{what}: reset"));
    assert_eq!(factory.held(), before, "{what}: reset changed the engine");
    factory.state = s.clone();
    let before = factory.held();
    invalid(factory.step(), WHY, &format!("{what}: step"));
    assert_eq!(factory.held(), before, "{what}: step changed the engine");
    (factory.aircraft, factory.state) = (kept, state);
    invalid(advance(s, &c, &env, a, PHYSICS_DT), WHY, &format!("{what}: advance"));
    assert!(ground_live::installed(a, s).is_none(), "{what}: live::installed");
    assert!(wind_field::installed(a, s).is_none(), "{what}: wind::field::installed");
}

/// They take the matched pair, and it flies a tick.
fn taken(what: &str, a: &AircraftDefinition, s: &SimulationState, factory: &SimulationEngine) {
    let (env, c) = (factory.environment.clone(), factory.controls);
    let profile = ground_live::checked_installation(a).unwrap_or_else(|e| panic!("{what}: {e}"));
    ground_live::checked_memory(s, a, profile).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(ground_live::installed(a, s).is_some(), "{what}: live::installed");
    let wind = a.flight_model.as_ref().unwrap().wind.is_some();
    assert_eq!(wind_field::installed(a, s).is_some(), wind, "{what}: wind::field::installed");
    let next = advance(s, &c, &env, a, PHYSICS_DT).unwrap_or_else(|e| panic!("{what}: advance: {e}"));
    let mut engine = SimulationEngine::from_state(env, s.clone(), c, a.clone()).unwrap();
    engine.reset(s.clone(), c).unwrap();
    engine.paused = false;
    fly(&mut engine, 1);
    assert_eq!(format!("{:?}", engine.state), format!("{next:?}"), "{what}: the engine's tick is advance's");
    assert_ne!(memory_bits(strips_memory(&next)), memory_bits(strips_memory(s)), "{what}: the memory moves");
}

/// The entry points that build their own state refuse the group.
fn refused_to_build(what: &str, a: &AircraftDefinition) {
    const WHY: &str = "flight model evaluator unavailable";
    let (env, at) = (env(), condition(90.0, FULL_FUEL, 0.0));
    invalid(SimulationEngine::new(env.clone(), &at, a.clone()), WHY, &format!("{what}: new"));
    for how in [SystemsInitialCondition::Running, SystemsInitialCondition::ColdAndDark] {
        let new = SimulationEngine::new_with_systems(env.clone(), &at, a.clone(), how);
        invalid(new, WHY, &format!("{what}: new_with_systems {how:?}"));
        let built = create_state_with_systems(a, &env, &at, 0.0, how);
        invalid(built, WHY, &format!("{what}: create_state_with_systems {how:?}"));
    }
    invalid(trim_installed(a, &env, &at), WHY, &format!("{what}: trim_installed"));
}

/// They build the released pair's, with its memory, and the engine flies it (step 7a,
/// m7-strip-step7.md, items 3 and 4).
fn builds(what: &str, a: &AircraftDefinition) {
    let (env, at) = (env(), condition(90.0, FULL_FUEL, 0.0));
    let [running, cold] = [SystemsInitialCondition::Running, SystemsInitialCondition::ColdAndDark];
    let built = |how| {
        let (s, c) = create_state_with_systems(a, &env, &at, 0.0, how)?;
        SimulationEngine::from_state(env.clone(), s, c, a.clone())
    };
    for mut engine in [
        SimulationEngine::new(env.clone(), &at, a.clone()),
        SimulationEngine::new_with_systems(env.clone(), &at, a.clone(), running),
        SimulationEngine::new_with_systems(env.clone(), &at, a.clone(), cold),
        built(running),
        built(cold),
    ]
    .map(|r| r.unwrap_or_else(|e| panic!("{what}: {e}")))
    {
        engine.paused = false;
        fly(&mut engine, 1);
    }
    let trimmed = trim_installed(a, &env, &at).unwrap_or_else(|e| panic!("{what}: trim_installed: {e}"));
    let profile = ground_live::checked_installation(a).unwrap();
    ground_live::checked_memory(&trimmed.state, a, profile).unwrap_or_else(|e| panic!("{what}: {e}"));
}

/// The factory's own recording under the group's names is refused.
fn refused_to_record(what: &str, a: &AircraftDefinition, factory: &mut SimulationEngine) {
    let mut recording = factory.recording().unwrap();
    recording.header.aircraft_digest = crate::recording::definition_hash(a).unwrap();
    recording.header.physics_model = a.flight_model.as_ref().unwrap().model_id.clone();
    let incompatible = |r: Result<(), SimError>, call: &str| {
        let why = "incompatible version, aircraft or duration";
        assert!(matches!(r, Err(SimError::InvalidRecording(w)) if w == why), "{what}: {call}: {r:?}");
    };
    incompatible(recording.validate(a), "validate");
    let kept = std::mem::replace(&mut factory.aircraft, a.clone());
    let before = factory.held();
    incompatible(factory.begin_replay(recording).map(drop), "begin_replay");
    assert_eq!(factory.held(), before, "{what}: begin_replay changed the engine");
    factory.aircraft = kept;
}

#[test]
fn s2_the_guard_admits_the_matched_pair_and_nothing_else() {
    for (name, factory) in [("ground", trainer_m7_ground()), ("wind", trainer_m7_ground_wind())] {
        let (flight, c) = trimmed_with_systems(90.0, 0.0);
        let bare = public(&factory, &flight.state, &flight.memory);
        let mut engine = SimulationEngine::from_state(env(), bare, c, factory.clone()).unwrap();
        engine.paused = false;
        fly(&mut engine, 2);
        let own = engine.state.clone();
        let mut paired = own.clone();
        paired.flight_model.as_mut().unwrap().strips = Some(flight.memory.clone());
        let group = with_group(factory.clone());

        let all_refused = |when: &str, engine: &mut SimulationEngine| {
            refused(&format!("{name}, {when}: the group"), &group, &own, engine);
            refused(&format!("{name}, {when}: the memory"), &factory, &paired, engine);
            refused(&format!("{name}, {when}: both"), &group, &paired, engine);
            refused_to_build(&format!("{name}, {when}"), &group);
            refused_to_record(&format!("{name}, {when}"), &group, engine);
        };
        all_refused("without the guard", &mut engine);

        let admit = Admit::new();
        taken(&format!("{name}, with the guard"), &group, &paired, &engine);
        refused(&format!("{name}, with the guard: the group alone"), &group, &own, &mut engine);
        refused(&format!("{name}, with the guard: the memory alone"), &factory, &paired, &mut engine);
        // The pair without wind stays refused: only the released one is built.
        if factory.flight_model.as_ref().unwrap().wind.is_some() {
            builds(&format!("{name}, with the guard"), &group);
        } else {
            refused_to_build(&format!("{name}, with the guard"), &group);
        }
        refused_to_record(&format!("{name}, with the guard"), &group, &mut engine);
        // Its own recording. Step 5 refused it here; step 6 takes it, while the guard is held
        // (m7-strip-step6.md, "What differs from the plan"; its replays are gate_t.rs's).
        let mut flown =
            SimulationEngine::from_state(env(), paired.clone(), c, group.clone()).expect("the pair");
        flown.paused = false;
        fly(&mut flown, 1);
        let recorded = flown.recording().expect("the pair's recording");
        recorded.validate(&group).expect("the pair's recording is valid");

        // A definition and memories their checks refuse.
        let mut wrong = group.clone();
        wrong.flight_model.as_mut().unwrap().strips.as_mut().unwrap().surfaces[0].strips = 0;
        refused(&format!("{name}: a surface with no strips"), &wrong, &paired, &mut engine);
        let memory = |change: fn(&mut StripAerodynamicsState)| {
            let mut s = paired.clone();
            change(s.flight_model.as_mut().unwrap().strips.as_mut().unwrap());
            s
        };
        let short = memory(|m| m.tail_downwash_mps.truncate(1));
        refused(&format!("{name}: a short memory"), &group, &short, &mut engine);
        let nan = memory(|m| m.fin_sidewash_mps[0] = f64::NAN);
        invalid(advance(&nan, &c, &env(), &group, PHYSICS_DT), "flight model evaluator unavailable", "NaN");
        assert!(ground_live::installed(&group, &nan).is_none(), "{name}: a memory that isn't finite");
        // The group under the factory's own ID, and without the ground group.
        let mut misnamed = group.clone();
        misnamed.flight_model.as_mut().unwrap().model_id =
            factory.flight_model.as_ref().unwrap().model_id.clone();
        refused(&format!("{name}: the factory's ID"), &misnamed, &paired, &mut engine);
        let mut groundless = group.clone();
        groundless.flight_model.as_mut().unwrap().ground = None;
        let mut afloat = paired.clone();
        afloat.flight_model.as_mut().unwrap().ground = None;
        refused(&format!("{name}: no ground group"), &groundless, &afloat, &mut engine);
        drop(admit);

        assert!(recorded.validate(&group).is_err(), "{name}: its recording, with the guard dropped");
        all_refused("with the guard dropped", &mut engine);
    }
}

#[test]
fn s2_a_panic_drops_the_guard_and_its_fault() {
    let caught = std::panic::catch_unwind(|| {
        let admit = Admit::new();
        admit.fault(Some(Fault::Targets));
        assert!(super::live::admitted());
        assert!(super::live::fault_at(Fault::Targets).is_err());
        panic!("a gate that fails");
    });
    assert!(caught.is_err());
    assert!(!super::live::admitted(), "admitted after a panic");
    assert!(super::live::fault_at(Fault::Targets).is_ok(), "the fault stands after a panic");
}

// ---------------------------------------------------------------------------------------------
// S3, airborne identical to the harness, without systems.

/// Production's flight beside the harness's: from the same start and with its controls, each tick
/// from production's own last state, and the two equal to the bit. Counts the ticks.
fn production_beside(ticks: Rc<Cell<usize>>) -> Shadow {
    let env = env();
    let mut a = trainer();
    a.flight_model = Some(FlightModelDefinition {
        schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
        model_id: String::new(),
        revision: 1,
        ground: None,
        wind: None,
        strips: Some(strip_profile().0),
        provenance: Default::default(),
    });
    let mut mine: Option<Flight> = None;
    Box::new(move |before, c, after| {
        let from = mine.take().unwrap_or_else(|| before.clone());
        let at = ticks.get();
        assert_eq!(state_bits(&from.state), state_bits(&before.state), "tick {at}: another flight's start");
        let fm = FlightModelState { ground: None, wind: None, strips: Some(from.memory) };
        let s = SimulationState { flight_model: Some(fm), ..from.state };
        let strips = Strips::of(&a, &s).unwrap().unwrap();
        let state = strips.advance_airborne(&s, c, &env, &a, false).unwrap();
        let memory = strips.advanced(&state, c, &env, &a).unwrap();
        assert_eq!(state_bits(&state), state_bits(&after.state), "tick {at}: the state");
        assert_eq!(memory_bits(&memory), memory_bits(&after.memory), "tick {at}: the memory");
        mine = Some(Flight { state, memory });
        ticks.set(at + 1);
    })
}

#[test]
fn s3_the_hands_off_flights_are_the_harness_s() {
    let _admit = Admit::new();
    let (h, env) = (the_harness(), env());
    for (name, flaps, kt) in HANDS_OFF {
        let mut scratch = h.scratch();
        let (mut f, c, _) =
            trim_strips(&h, &env, &condition(kt, FULL_FUEL, 0.0), flaps, &mut scratch).unwrap();
        f.state = super::report4::disturbed(&f.state);
        let ticks = Rc::new(Cell::new(0));
        shadowed(production_beside(ticks.clone()), || {
            for _ in 0..7200 {
                f = h.tick(&env, &f, &c, &mut scratch, PHYSICS_DT).expect("a tick");
            }
        });
        assert_eq!(ticks.get(), 7200);
        println!("S3 {name}: {} ticks identical", ticks.get());
    }
}

/// Gate 7 revision 1's 27 flights, its 23 gated ones among them, on `threads` threads.
fn gate_7_s_flights_are_the_harness_s(threads: usize) {
    let (h, env, specs) = (the_harness(), env(), flights());
    assert_eq!(specs.len(), 27, "gate 7's flights");
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let _admit = Admit::new();
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(spec) = specs.get(i) else { break };
                    let ticks = Rc::new(Cell::new(0));
                    let r = shadowed(production_beside(ticks.clone()), || {
                        super::gate7r1::fly(&h, &env, Model::Strips, spec)
                    });
                    assert!(r.base.error.is_none(), "{}: {:?}", spec.id, r.base.error);
                    assert!(ticks.get() > 0);
                    println!("S3 {}: {} ticks identical", spec.id, ticks.get());
                }
            });
        }
    });
}

#[test]
fn s3_gate_7_s_flights_are_the_harness_s_too() {
    gate_7_s_flights_are_the_harness_s(4);
}

// ---------------------------------------------------------------------------------------------
// S4, airborne with systems.

#[test]
fn s4_airborne_with_systems_production_is_the_harness() {
    let _admit = Admit::new();
    let h = Harness::with_systems(trainer_with_systems(), strip_profile().0).unwrap();
    let a = installation(false);
    let env = env();
    for (name, flaps, kt) in HANDS_OFF {
        let (start, c) = trimmed_with_systems(kt, flaps);
        let start = Flight { state: super::report4::disturbed(&start.state), ..start };
        let mut engine =
            SimulationEngine::from_state(env.clone(), public(&a, &start.state, &start.memory), c, a.clone())
                .unwrap();
        engine.paused = false;
        let mut scratch = h.scratch();
        let mut f = start;
        for tick in 1..=1200 {
            f = h.tick_with(&env, &f, &c, &mut scratch, PHYSICS_DT, false).expect("a tick");
            fly(&mut engine, 1);
            assert_eq!(public_text(&engine.state), format!("{:?}", f.state), "{name}, tick {tick}");
            assert_eq!(
                memory_bits(strips_memory(&engine.state)),
                memory_bits(&f.memory),
                "{name}, tick {tick}: the memory"
            );
        }
        println!("S4 {name}: 1200 ticks identical");
    }
}

#[test]
fn s4_and_with_the_autopilot_s_draw() {
    let _admit = Admit::new();
    let h = Harness::with_systems(trainer_with_systems(), strip_profile().0).unwrap();
    let a = installation(false);
    let env = env();
    let (start, mut c) = trimmed_with_systems(90.0, 0.0);
    // The alternator off, so that the draw shows in the battery: on line it carries both.
    c.systems.as_mut().unwrap().electrical.master_alternator = false;
    let mut scratch = h.scratch();
    let (mut f, mut without) = (start.clone(), start.clone());
    let mut s = public(&a, &start.state, &start.memory);
    for tick in 1..=1200 {
        f = h.tick_with(&env, &f, &c, &mut scratch, PHYSICS_DT, true).expect("a tick");
        without = h.tick_with(&env, &without, &c, &mut scratch, PHYSICS_DT, false).expect("a tick");
        s = advance_with_autopilot(&s, &c, &env, &a, PHYSICS_DT, true).unwrap();
        assert_eq!(public_text(&s), format!("{:?}", f.state), "tick {tick}");
        assert_eq!(memory_bits(strips_memory(&s)), memory_bits(&f.memory), "tick {tick}: the memory");
    }
    assert_ne!(f.state.systems, without.state.systems, "the draw shows in the systems");
}

// ---------------------------------------------------------------------------------------------
// S6, a failed tick commits nothing.

/// The autopilot holding what `engine` is at.
fn hold(engine: &mut SimulationEngine) {
    let s = engine.snapshot().unwrap().sensors;
    engine.ap = AutopilotCommand {
        enabled: true,
        heading_hold: true,
        vertical_mode: VerticalMode::Altitude,
        heading: s.heading,
        altitude: s.altitude_indicated,
        airspeed: s.ias,
        ..Default::default()
    };
}

/// Each engine S6 fails: its name, start, weather and installation.
fn engines() -> Vec<(String, At, SimulationEngine)> {
    let mut v = vec![];
    for at in [At::Air, At::Runway] {
        for wind in [false, true] {
            let weather = if wind { weather(2.0 / 3.0) } else { Weather::default() };
            let mut engine = engine_on(installation(wind), at, weather);
            if at == At::Air {
                hold(&mut engine);
            }
            fly(&mut engine, 40);
            assert_eq!(engine.ap.enabled, at == At::Air, "the autopilot flies");
            assert_eq!(engine.state.contact_mode, at == At::Runway);
            v.push((format!("{at:?}, {}", if wind { "with wind" } else { "still" }), at, engine));
        }
    }
    v
}

/// A second engine at `from`'s accepted state: its 40 ticks flown again.
fn again(name: &str) -> SimulationEngine {
    engines().into_iter().find(|(n, _, _)| n == name).unwrap().2
}

#[test]
fn s6_a_failed_tick_commits_nothing_and_resumes_as_if_it_hadnt() {
    let admit = Admit::new();
    for (name, at, mut engine) in engines() {
        let faults: Vec<(Fault, usize)> = match at {
            At::Air => [Fault::Before, Fault::Targets]
                .into_iter()
                .chain((1..=4).map(Fault::Stage))
                .map(|f| (f, 0))
                .collect(),
            At::Runway => (0..4)
                .map(|i| (Fault::Substep(i), i))
                .chain([(Fault::Before, 0), (Fault::Targets, 3)])
                .collect(),
        };
        let mut clean = again(&name);
        assert_eq!(clean.held(), engine.held(), "{name}: the flights are the same");
        for (fault, substep) in faults {
            let before = engine.held();
            let wind = engine.state.flight_model.as_ref().unwrap().wind;
            admit.fault(Some(fault));
            for attempt in 0..2 {
                engine.paused = false;
                let snap = engine.step().unwrap_or_else(|e| panic!("{name}, {fault:?}: {e}"));
                assert!(snap.paused && engine.paused, "{name}, {fault:?}: it flew on");
                assert_eq!(
                    engine.pause_reason,
                    Some(PauseReason::AeroSolveFailed {
                        tick: engine.ticks(),
                        substep,
                        system: AeroSystem::Wing,
                        reason: AeroSolveFailure::Check
                    }),
                    "{name}, {fault:?}"
                );
                assert_eq!(engine.held(), before, "{name}, {fault:?}, attempt {attempt}: it committed");
                assert_eq!(engine.state.flight_model.as_ref().unwrap().wind, wind, "{name}: the noise");
                assert!(snap.sensors.valid, "{name}, {fault:?}: the accepted state still reads");
            }
            admit.fault(None);
            engine.paused = false;
            for tick in 0..20 {
                let (a, b) = (fly(&mut engine, 1), fly(&mut clean, 1));
                assert_eq!(engine.held(), clean.held(), "{name}, {fault:?}: tick {tick} after it");
                assert_eq!(format!("{:?}", a.sensors), format!("{:?}", b.sensors), "{name}, {fault:?}");
            }
        }
    }
}

#[test]
fn s6_a_snapshot_whose_strips_fail_is_returned_and_not_valid() {
    let admit = Admit::new();
    for (name, _, mut engine) in engines() {
        let mut clean = again(&name);
        admit.fault(Some(Fault::Snapshot));
        for tick in 0..10 {
            let failed = engine.step().unwrap_or_else(|e| panic!("{name}, tick {tick}: {e}"));
            admit.fault(None);
            let good = fly(&mut clean, 1);
            admit.fault(Some(Fault::Snapshot));
            assert!(!failed.paused, "{name}: {:?}", engine.pause_reason);
            assert_eq!(engine.held(), clean.held(), "{name}, tick {tick}: the state");
            assert!(good.sensors.valid && !failed.sensors.valid, "{name}: validity");
            assert_eq!(failed.sensors.stall.to_bits(), 0.0f64.to_bits(), "{name}: a stall");
            assert!(!failed.systems.as_ref().unwrap().annunciators.stall, "{name}: the horn");
            // In contact mode the load factor is the held contact force's; in the air it's the
            // propeller's alone, whose lift is nothing.
            if engine.state.contact_mode {
                assert_eq!(failed.sensors.load_factor.to_bits(), good.sensors.load_factor.to_bits());
            } else {
                assert_eq!(failed.sensors.load_factor, 0.0, "{name}: an airframe force");
                assert!(good.sensors.load_factor > 0.5, "{name}: {}", good.sensors.load_factor);
            }
        }
        admit.fault(None);
    }
    // At rest before any tick no contact force is held, so the frame works out its own.
    let engine = engine_on(installation(false), At::Runway, Weather::default());
    admit.fault(Some(Fault::Snapshot));
    let snap = engine.snapshot().unwrap();
    assert!(!snap.sensors.valid && snap.sensors.stall == 0.0);
}

/// 2.05 m up, out of contact mode, in a 45° dive at 300 m/s: under 0.4 m within the tick. Nose
/// down 75° or more, the wing's solve fails with the CG under about 0.35 m, where only a stage of
/// a tick falling at over 200 m/s gets (the as-run in m7-strip-step5.md).
pub(super) fn the_dive() -> (SimulationState, InitialCondition) {
    let at = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 2.05,
        airspeed: 300.0,
        flight_path: Some(-45.0 * DEG),
        fuel: Some(FULL_FUEL),
        ..Default::default()
    };
    let (dive, _) = create_state_with_systems(
        &trainer_with_systems(),
        &range(),
        &at,
        0.0,
        SystemsInitialCondition::Running,
    )
    .unwrap();
    (SimulationState { contact_mode: false, ..dive }, at)
}

#[test]
fn s6_a_crash_ends_as_a_crash_with_the_memory_it_started_with() {
    let admit = Admit::new();
    let a = installation(false);
    let (flight, c) = trimmed_with_systems(90.0, 0.0);
    let (dive, at) = the_dive();
    // And from contact mode, 0.45 m up and sinking 60 m/s.
    let low = InitialCondition { altitude_msl: 0.45, airspeed: 5.0, flight_path: None, ..at };
    let (low, _) = create_state_with_systems(
        &trainer_with_systems(),
        &range(),
        &low,
        0.0,
        SystemsInitialCondition::Running,
    )
    .unwrap();
    let down = ned_basis(40.0 * DEG, -75.0 * DEG)[2];
    let low = SimulationState { contact_mode: true, velocity: scale(down, 60.0), ..low };
    for (name, state) in [("airborne", dive), ("in contact mode", low)] {
        for fault in [None, Some(Fault::Targets)] {
            admit.fault(fault);
            let s = public(&a, &state, &flight.memory);
            let mut engine = SimulationEngine::from_state(range(), s, c, a.clone()).unwrap();
            engine.paused = false;
            let snap = engine.step().unwrap_or_else(|e| panic!("{name}, {fault:?}: {e}"));
            assert_eq!(engine.pause_reason, Some(PauseReason::Crashed), "{name}, {fault:?}");
            assert!(snap.state.crashed && engine.ticks() == 1, "{name}, {fault:?}");
            assert_eq!(
                memory_bits(strips_memory(&engine.state)),
                memory_bits(&flight.memory),
                "{name}, {fault:?}: the memory"
            );
        }
        admit.fault(None);
    }
}

// ---------------------------------------------------------------------------------------------
// S7, resume, in the air; the landing roll's is beside the ground-roll harness.

#[test]
fn s7_a_flight_resumes_from_its_state_and_memory_to_the_bit() {
    let _admit = Admit::new();
    let mut engine = engine_on(installation(false), At::Air, Weather::default());
    engine.state = SimulationState {
        flight_model: engine.state.flight_model.clone(),
        ..super::report4::disturbed(&engine.state)
    };
    fly(&mut engine, 1200);
    let json = serde_json::to_string(&engine.state).unwrap();
    let state: SimulationState = serde_json::from_str(&json).unwrap();
    let mut resumed =
        SimulationEngine::from_state(env(), state, engine.controls, engine.aircraft.clone()).unwrap();
    resumed.paused = false;
    for tick in 1..=2400 {
        fly(&mut engine, 1);
        fly(&mut resumed, 1);
        assert_eq!(format!("{:?}", resumed.state), format!("{:?}", engine.state), "tick {tick}");
    }
}

// ---------------------------------------------------------------------------------------------
// S8, the wind.

/// What a flight with the wind group must share with one without: everything but the wind's own
/// memory and frame, and the model's ID.
fn but_the_wind(e: &SimulationEngine, snap: &SimulationSnapshot) -> String {
    let fm = e.state.flight_model.clone().unwrap();
    let ground_frame = snap.flight_model.as_ref().unwrap().ground.clone();
    format!(
        "{} {:?} {:?} {:?} {:?} {ground_frame:?}",
        public_text(&e.state),
        fm.ground,
        fm.strips,
        snap.sensors,
        snap.systems
    )
}

#[test]
fn s8_at_zero_intensity_the_wind_group_changes_nothing() {
    let _admit = Admit::new();
    for at in [At::Air, At::Runway] {
        let mut with = engine_on(installation(true), at, weather(0.0));
        let mut without = engine_on(installation(false), at, weather(0.0));
        for tick in 1..=1200 {
            let (a, b) = (fly(&mut with, 1), fly(&mut without, 1));
            assert_eq!(but_the_wind(&with, &a), but_the_wind(&without, &b), "{at:?}, tick {tick}");
        }
        let wind = with.state.flight_model.as_ref().unwrap().wind.unwrap();
        assert_eq!(wind.noise_counter, 1200, "{at:?}: the wind group flew");
    }
}

/// A field about a tick that began at `attitude_0`: the mean `weather`, the gust and the three
/// rotary gusts.
fn field(s: &SimulationState, attitude_0: [f64; 4], gust: Vec3, rotary: Vec3) -> TickAirField {
    let at = from_ecef(s.position);
    let dryden = DrydenOutput { linear_body_mps: gust, rotary_body_rad_s: rotary };
    TickAirField::synthetic(
        weather(0.0),
        attitude_0,
        ned_basis(at.lat, at.lon)[2],
        dryden,
        0.0,
        0.0,
        [0.0; 3],
    )
}

const GUST: Vec3 = [1.5, -2.0, 1.0];
const ROTARY: Vec3 = [0.11, -0.07, 0.05];

/// J r worked out from the field's definition (m7-wind-step3.md): the air's extra velocity at r
/// from the CG, in the axes the tick began in, [0, −r_g x, q_g x + p_g y].
fn extra(rotary: Vec3, r: Vec3) -> Vec3 {
    let [p, q, r_g] = rotary;
    [0.0, -r_g * r[0], q * r[0] + p * r[1]]
}

/// The trim at 90 kt on `installation(false)`, and the attitude its tick began in, 2° off.
fn in_the_field() -> (AircraftDefinition, SimulationState, Controls, [f64; 4]) {
    let a = installation(false);
    let (flight, c) = trimmed_with_systems(90.0, 0.0);
    let s = public(&a, &flight.state, &flight.memory);
    let turn = vfs_core::math::q_euler(1.0 * DEG, 2.0 * DEG, -1.5 * DEG);
    let attitude_0 = vfs_core::math::qmul(s.attitude, turn);
    (a, s, c, attitude_0)
}

#[test]
fn s8_each_strip_s_onset_reads_the_gradient_at_itself() {
    let _admit = Admit::new();
    let (a, s, c, attitude_0) = in_the_field();
    let env = EnvironmentSnapshot { weather: weather(0.0), ..env() };
    let strips = Strips::of(&a, &s).unwrap().unwrap();
    let h = the_harness();
    let look = |rotary: Vec3| {
        with_active_field(&field(&s, attitude_0, GUST, rotary), || {
            let f = strips.forces(&s, &c, &env, &a).unwrap();
            let scratch = strips.scratch.borrow();
            let onsets: [Vec<Vec3>; 3] = std::array::from_fn(|k| scratch.work[k].onset.clone());
            (onsets, scratch.tail_tau.clone(), scratch.fin_tau.clone(), f)
        })
    };
    let (without, tail_tau, fin_tau, f) = look([0.0; 3]);
    let (with, tail_tau_with, fin_tau_with, g) = look(ROTARY);
    assert_eq!((f.cg, f.wind, f.thrust.to_bits()), (g.cg, g.wind, g.thrust.to_bits()));
    let mut worst = 0.0f64;
    for k in [WING, TAIL, FIN] {
        for (i, strip) in h.p.systems[k].strips.iter().enumerate() {
            // From the axes the tick began in to this state's.
            let j_r = extra(ROTARY, sub(strip.reference, f.cg));
            let want = unrotate(s.attitude, rotate(attitude_0, j_r));
            let got = sub(with[k][i], without[k][i]);
            worst = worst.max(norm(sub(got, want)));
            assert!(norm(sub(got, want)) < 1e-12 * f.tas, "system {k}, strip {i}: {got:?}, not {want:?}");
            assert!(norm(want) > 0.0);
        }
    }
    println!("S8: the onsets are off J (r - CG) by at most {worst:.1e} m/s, at {:.2} m/s", f.tas);
    // Each lag's U is its strip's own.
    let moved = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(x, y)| x != y);
    assert!(moved(&tail_tau, &tail_tau_with) && moved(&fin_tau, &fin_tau_with), "the lags' τ");
}

/// With every section's coefficients 0 and no control deflected, the strips' force and moment are the
/// body element's alone.
#[test]
fn s8_the_body_element_and_the_hub_dont_read_the_gradient() {
    let _admit = Admit::new();
    let (a, s, c, attitude_0) = in_the_field();
    let env = EnvironmentSnapshot { weather: weather(0.0), ..env() };
    let strips = Strips::of(&a, &s).unwrap().unwrap();
    let mut p = prepare(&strip_profile().0, a.wing_area, a.prop_diameter).unwrap();
    for polar in &mut p.polars {
        polar.silence();
    }
    let look = |rotary: Vec3| {
        with_active_field(&field(&s, attitude_0, GUST, rotary), || {
            let bare =
                evaluate_forces_without_airframe(&copy_without_flight_model(&s), &c, &env, &a).unwrap();
            let mut input = strips.input(&s, &c, &env, &a, &bare);
            input.commands = Commands { elevator: 0.0, aileron: 0.0, rudder: 0.0, trim: 0.0, flaps: 0.0 };
            assert_eq!(input.gradient.is_some(), rotary != [0.0; 3] || GUST != [0.0; 3]);
            let mut scratch = super::evaluate::Scratch::new(&p);
            let lagged = Downwash::Lagged(strips_memory(&s));
            let out = try_evaluate_with(&p, &strips.settings, &input, lagged, &mut scratch).unwrap();
            let v = [out.force, out.moment, [out.induced, out.forward, bare.thrust]];
            v.map(|v| v.map(f64::to_bits))
        })
    };
    let (without, with) = (look([0.0; 3]), look(ROTARY));
    assert_eq!(without, with);
    let drag = f64::from_bits(without[0][0]);
    assert!((-600.0..-50.0).contains(&drag), "the body element's drag: {drag} N");
}

#[test]
fn s8_each_rotary_gust_s_moment_has_the_legacy_s_sign() {
    let _admit = Admit::new();
    let (a, s, c, _) = in_the_field();
    let env = EnvironmentSnapshot { weather: weather(0.0), ..env() };
    let strips = Strips::of(&a, &s).unwrap().unwrap();
    let legacy = copy_without_flight_model(&s);
    let moments = |rotary: Vec3| {
        with_active_field(&field(&s, s.attitude, [0.0; 3], rotary), || {
            (
                strips.forces(&s, &c, &env, &a).unwrap().moment,
                evaluate_forces_legacy_view(&legacy, &c, &env, &a).unwrap().moment,
            )
        })
    };
    let still = moments([0.0; 3]);
    for (axis, name) in ["p", "q", "r"].iter().enumerate() {
        for sign in [1.0, -1.0] {
            let mut rotary = [0.0; 3];
            rotary[axis] = 0.05 * sign;
            let gust = moments(rotary);
            let (mine, its) = (gust.0[axis] - still.0[axis], gust.1[axis] - still.1[axis]);
            println!(
                "S8 {name} {:+.2} rad/s: {mine:+.1} N m on the strips, {its:+.1} on the legacy",
                0.05 * sign
            );
            assert!(mine * its > 0.0, "{name}: {mine} against {its}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// S9, the legacy's airframe isn't read.

#[test]
fn s9_the_legacy_s_surfaces_arent_read() {
    let _admit = Admit::new();
    let changed = |mut a: AircraftDefinition| {
        assert_eq!(a.surfaces.len(), 4);
        for s in &mut a.surfaces {
            s.lift_slope *= 1.7;
            s.area *= 0.6;
            s.incidence += 0.05;
        }
        a
    };
    for at in [At::Air, At::Runway] {
        let mut one = engine_on(installation(false), at, Weather::default());
        let mut other = engine_on(changed(installation(false)), at, Weather::default());
        for tick in 1..=1200 {
            let (a, b) = (fly(&mut one, 1), fly(&mut other, 1));
            assert_eq!(format!("{:?}", a.state), format!("{:?}", b.state), "{at:?}, tick {tick}");
            assert_eq!(format!("{:?}", a.sensors), format!("{:?}", b.sensors), "{at:?}, tick {tick}");
            assert_eq!(format!("{:?}", a.systems), format!("{:?}", b.systems), "{at:?}, tick {tick}");
        }
    }
    let trim = |a: AircraftDefinition| {
        let h = Harness::new(a, strip_profile().0).unwrap();
        let (f, c, t) =
            trim_strips(&h, &env(), &condition(90.0, FULL_FUEL, 0.0), 0.0, &mut h.scratch()).unwrap();
        format!("{f:?} {c:?} {:?} {:?}", t.residual, t.x)
    };
    assert_eq!(trim(trainer()), trim(changed(trainer())), "the trim");
}

// ---------------------------------------------------------------------------------------------
// S10, the sensors.

/// The load factor of the path flown from `s` to `next`: the specific force that gives the
/// velocity's change, by the motion's equation on the turning Earth, along the body's z.
fn path_s_load_factor(s: &SimulationState, next: &SimulationState) -> f64 {
    let at = from_ecef(s.position);
    let g = normal_gravity(at.lat, at.altitude);
    let gravity = scale(ned_basis(at.lat, at.lon)[2], g);
    let rate = scale(sub(next.velocity, s.velocity), 1.0 / PHYSICS_DT);
    let turning = scale(cross(EARTH_RATE, s.velocity), 2.0);
    let felt = sub(rate, sub(gravity, turning));
    -unrotate(s.attitude, felt)[2] / g
}

#[test]
fn s10_the_trimmed_frame_reads_the_strips() {
    let _admit = Admit::new();
    let mut engine = engine_on(installation(false), At::Air, Weather::default());
    let h = Harness::with_systems(trainer_with_systems(), strip_profile().0).unwrap();
    let mut worst = 0.0f64;
    for tick in 0..240 {
        let (s, frame) = (engine.state.clone(), engine.snapshot().unwrap().sensors);
        fly(&mut engine, 1);
        let path = path_s_load_factor(&s, &engine.state);
        worst = worst.max((frame.load_factor - path).abs());
        assert!((frame.load_factor - path).abs() < 1e-3, "tick {tick}: {} not {path}", frame.load_factor);
        let c = engine.controls;
        let warning = h
            .evaluate(&env(), &copy_without_flight_model(&s), &c, strips_memory(&s), &mut h.scratch())
            .unwrap()
            .warning;
        assert_eq!(frame.stall.to_bits(), warning.to_bits(), "tick {tick}");
    }
    println!("S10: the load factor is within {worst:.1e} of the path's");
}

/// The autopilot holding the heading alone, so the wings stay level, while the elevator comes aft
/// slowly from the trim's at 55 kt: the stall comes before it's 0.3 further aft, which would take the
/// autopilot off. The throttle isn't closed: at idle the vacuum pump doesn't hold the gyros, and the
/// autopilot goes off for that. It started at 80 kt until the profile's revision, and the wings swung
/// 11° on the way down (m7-strip-profile-revision.md, "A finding").
#[test]
fn s10_the_autopilot_disconnects_on_the_strips_warning() {
    let _admit = Admit::new();
    let h = Harness::with_systems(trainer_with_systems(), strip_profile().0).unwrap();
    let a = installation(false);
    let (flight, c) = trimmed_with_systems(55.0, 1.0);
    let mut c = Controls { throttle: 0.1, ..c };
    let s = public(&a, &flight.state, &flight.memory);
    let mut engine = SimulationEngine::from_state(env(), s, c, a).unwrap();
    engine.paused = false;
    let trim = c.elevator;
    let mut pull = |engine: &mut SimulationEngine, by: f64| {
        c.elevator = trim + by;
        engine.set_controls(c).unwrap();
    };
    const RATE: f64 = 0.02 * PHYSICS_DT;
    hold(&mut engine);
    engine.ap.vertical_mode = VerticalMode::Off;
    let mut off = None;
    for tick in 0..1700 {
        pull(&mut engine, RATE * f64::from(tick));
        let c = engine.controls;
        // The frame the coming tick starts from, by the harness's own evaluation.
        let s = engine.state.clone();
        let warning = h
            .evaluate(&env(), &copy_without_flight_model(&s), &c, strips_memory(&s), &mut h.scratch())
            .unwrap()
            .warning;
        let snap = engine.snapshot().unwrap();
        let (frame, horn) = (snap.sensors, snap.systems.unwrap().annunciators.stall);
        assert_eq!(frame.stall.to_bits(), warning.to_bits(), "tick {tick}: the frame's stall");
        assert_eq!(horn, warning > 0.0, "tick {tick}: the horn at a warning of {warning}");
        fly(&mut engine, 1);
        assert_eq!(engine.ap.enabled, warning <= 0.85, "tick {tick}: warning {warning}, {frame:?}");
        if !engine.ap.enabled {
            assert!(frame.roll.abs() < 5.0 * DEG && frame.valid && frame.ias >= 26.0, "{frame:?}");
            off = Some((tick, warning, frame.ias, frame.alpha / DEG));
            break;
        }
    }
    let (tick, warning, ias, alpha) = off.expect("it stalls");
    println!("S10: off at tick {tick}, the warning {warning:.3}, {ias:.2} m/s indicated, α {alpha:.2}°");
}

// ---------------------------------------------------------------------------------------------
// Reported, not gated: the tick's cost.

#[test]
#[ignore = "step 5's reported cost: run by hand, in release"]
fn report_5_the_tick_s_cost() {
    let _admit = Admit::new();
    for at in [At::Air, At::Runway] {
        for (name, a) in [("with the strips", installation(false)), ("without", trainer_m7_ground())] {
            let mut engine = engine_on(a, at, Weather::default());
            fly(&mut engine, 120);
            EVALUATIONS.with(|c| c.set(0));
            let mut us: Vec<f64> = (0..1200)
                .map(|_| {
                    let start = std::time::Instant::now();
                    fly(&mut engine, 1);
                    start.elapsed().as_secs_f64() * 1e6
                })
                .collect();
            us.sort_by(f64::total_cmp);
            println!(
                "{at:?}, {name}: median {:.0} µs, p99 {:.0} µs, {:.2} strips evaluations a tick, contact at the end {}",
                us[600],
                us[1188],
                EVALUATIONS.with(Cell::get) as f64 / 1200.0,
                engine.state.contact_mode
            );
        }
    }
}
