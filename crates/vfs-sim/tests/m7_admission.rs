//! M7 adapter step 4 (docs/design/m7-adapter-step4.md), in a production build: these tests link
//! the library built without `cfg(test)`, so they see production's admission. Gate 2: the
//! factory's aircraft with its initial state is admitted and steps, and each single edit of the
//! factory's definition, memory with another aircraft and the factory's aircraft without its
//! memory are refused with the evaluator's error, the engine unchanged. Gate 5's airborne half:
//! from the factory, never entering contact mode, the flight is the systems trainer's bit for
//! bit. Step 6's trim (m7-adapter-step6.md, C): the running start trims the factory on its
//! legacy view, the systems trainer, bit for bit, with the parked memory, and refuses the
//! factory with another model ID or revision.
use std::sync::Arc;
use vfs_core::{flight_model::*, math::DEG, systems::SystemsInitialCondition, types::*};
use vfs_sim::{
    SimError,
    aircraft::{trainer_m7_ground, trainer_with_systems},
    dynamics::{PHYSICS_DT, advance, pack},
    engine::SimulationEngine,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state_with_systems, trim_aircraft, trim_installed},
};

/// The harness's range: a level plane through sea level at 40 N 75 W, calm.
fn environment() -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: Weather::default(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    }
}

/// At rest on the range's asphalt, heading north with full fuel, the CG 1.32 m over the plane:
/// the harness's start, the wheels just touching (ground/taxi.rs, `START_HEIGHT_M`).
fn parked() -> InitialCondition {
    InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 1.32,
        heading: 0.0,
        fuel: Some(144.0),
        ..Default::default()
    }
}

fn unavailable<T: std::fmt::Debug>(result: Result<T, SimError>, what: &str) {
    assert!(
        matches!(result, Err(SimError::InvalidInput("flight model evaluator unavailable"))),
        "{what}: {result:?}"
    );
}

/// What a refused call must leave as it was: the engine's state, controls and tick count.
fn held(engine: &SimulationEngine) -> String {
    format!("{:?} {:?} {}", engine.state, engine.controls, engine.ticks())
}

/// The state's numbers, bit for bit, and its systems memory and flags, without its flight model.
fn bits(s: &SimulationState) -> String {
    let words: Vec<u64> = pack(s).iter().chain([&s.time]).map(|v| v.to_bits()).collect();
    format!("{words:x?} {:?} {} {}", s.systems, s.contact_mode, s.crashed)
}

/// One second of ticks from the engine's state, unpaused: each accepted with the installation's
/// frame, and at the end, settled, in contact mode with every wheel in contact.
fn steps(engine: &mut SimulationEngine) {
    engine.paused = false;
    let ticks = engine.ticks();
    let mut last = None;
    for _ in 0..120 {
        let snapshot = engine.step().unwrap();
        assert!(!snapshot.paused, "{:?}", engine.pause_reason);
        let frame = snapshot.flight_model.expect("the installation's frame");
        assert_eq!(frame.model_id, "vectorfs-native-m7-ground-v1");
        last = frame.ground;
    }
    assert_eq!(engine.ticks(), ticks + 120);
    assert!(engine.state.contact_mode);
    assert!(last.expect("its ground frame").wheels.iter().all(|w| w.contact));
}

/// Gate 2: the factory's aircraft with `create_state_with_systems`'s state, its parked memory,
/// is accepted by `from_state` and, in the cold-and-dark start, by `new_with_systems`, and
/// steps. Restated by step 6 (m7-adapter-step6.md, "Step 4's gate 2 test, restated"): `new` and
/// the running start of `new_with_systems` trim it on its legacy view, so from the parked start
/// they give the systems trainer's own result, which is a failed trim at rest. The airborne
/// start that builds is `the_running_start_trims_the_factory_on_its_legacy_view`'s.
#[test]
fn the_factorys_aircraft_is_admitted_from_its_initial_state_and_steps() {
    let env = environment();
    let (state, controls) = create_state_with_systems(
        &trainer_m7_ground(),
        &env,
        &parked(),
        0.0,
        SystemsInitialCondition::Running,
    )
    .unwrap();
    let memory = state.flight_model.as_ref().and_then(|f| f.ground.as_ref()).expect("the parked memory");
    let wheels: Vec<_> =
        memory.wheels.iter().map(|w| (w.gear_id.as_str(), w.tire_sticking, w.brake_holding)).collect();
    assert_eq!(wheels, [("nose", false, false), ("left-main", false, false), ("right-main", false, false)]);
    let steering = memory.steering.as_ref().expect("the steering memory");
    assert_eq!(
        (
            steering.gear_id.as_str(),
            steering.linkage_angle_rad,
            steering.caster_angle_rad,
            steering.caster_rate_rad_s
        ),
        ("nose", 0.0, 0.0, 0.0)
    );
    assert_eq!(memory.roughness_chart, None);
    // The same numbers as the systems trainer's state, the memory aside.
    let (plain, plain_controls) = create_state_with_systems(
        &trainer_with_systems(),
        &env,
        &parked(),
        0.0,
        SystemsInitialCondition::Running,
    )
    .unwrap();
    assert_eq!(bits(&state), bits(&plain));
    assert_eq!(controls, plain_controls);
    let mut engine = SimulationEngine::from_state(env.clone(), state, controls, trainer_m7_ground()).unwrap();
    steps(&mut engine);
    let mut engine = SimulationEngine::new_with_systems(
        env.clone(),
        &parked(),
        trainer_m7_ground(),
        SystemsInitialCondition::ColdAndDark,
    )
    .unwrap();
    assert!(engine.state.flight_model.as_ref().and_then(|f| f.ground.as_ref()).is_some());
    steps(&mut engine);
    let failed = |a: AircraftDefinition| {
        let result = SimulationEngine::new(env.clone(), &parked(), a.clone()).map(|_| ());
        let running =
            SimulationEngine::new_with_systems(env.clone(), &parked(), a, SystemsInitialCondition::Running)
                .map(|_| ());
        assert!(matches!(result, Err(SimError::TrimFailed { .. })), "{result:?}");
        format!("{result:?} {running:?}")
    };
    assert_eq!(failed(trainer_m7_ground()), failed(trainer_with_systems()));
}

/// Step 6's approach start: airborne on the range at 300 m and 85 kt, heading north.
fn airborne() -> InitialCondition {
    InitialCondition { altitude_msl: 300.0, airspeed: 85.0 * 1852.0 / 3600.0, ..parked() }
}

/// The factory's parked memory, as `create_state` gives it.
fn parked_memory() -> Option<FlightModelState> {
    let (state, _) = create_state_with_systems(
        &trainer_m7_ground(),
        &environment(),
        &parked(),
        0.0,
        SystemsInitialCondition::Running,
    )
    .unwrap();
    assert!(state.flight_model.as_ref().and_then(|f| f.ground.as_ref()).is_some());
    state.flight_model
}

/// Step 6, C (m7-adapter-step6.md): the running start trims the factory on its legacy view.
/// `trim_installed` gives the systems trainer's trim bit for bit (the controls, the residual and
/// iterations, and every field of the state but its flight model) with the parked memory, and
/// so do `new` and the running start of `new_with_systems`. The factory with another model ID,
/// or another revision, is refused by all three with the evaluator's error.
#[test]
fn the_running_start_trims_the_factory_on_its_legacy_view() {
    let env = environment();
    let systems = trim_aircraft(&trainer_with_systems(), &env, &airborne()).unwrap();
    let installed = trim_installed(&trainer_m7_ground(), &env, &airborne()).unwrap();
    assert_eq!(bits(&installed.state), bits(&systems.state));
    assert_eq!(installed.controls, systems.controls);
    assert_eq!(
        (installed.residual.to_bits(), installed.iterations),
        (systems.residual.to_bits(), systems.iterations)
    );
    assert_eq!(installed.state.flight_model, parked_memory());
    let without = trim_installed(&trainer_with_systems(), &env, &airborne()).unwrap();
    assert_eq!(format!("{without:?}"), format!("{systems:?}"));
    let plain = SimulationEngine::new(env.clone(), &airborne(), trainer_with_systems()).unwrap();
    for (what, engine) in [
        ("new", SimulationEngine::new(env.clone(), &airborne(), trainer_m7_ground())),
        (
            "new_with_systems, running",
            SimulationEngine::new_with_systems(
                env.clone(),
                &airborne(),
                trainer_m7_ground(),
                SystemsInitialCondition::Running,
            ),
        ),
    ] {
        let engine = engine.unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_eq!(bits(&engine.state), bits(&plain.state), "{what}");
        assert_eq!(engine.controls, plain.controls, "{what}");
        assert_eq!(engine.state.flight_model, parked_memory(), "{what}");
    }
    let edits: Vec<_> =
        edits().into_iter().filter(|(what, _)| ["the model ID", "the revision, 2"].contains(what)).collect();
    assert_eq!(edits.len(), 2);
    for (what, aircraft) in edits {
        unavailable(trim_installed(&aircraft, &env, &airborne()), &format!("{what}: trim_installed"));
        unavailable(
            SimulationEngine::new(env.clone(), &airborne(), aircraft.clone()),
            &format!("{what}: new"),
        );
        unavailable(
            SimulationEngine::new_with_systems(
                env.clone(),
                &airborne(),
                aircraft,
                SystemsInitialCondition::Running,
            ),
            &format!("{what}: new_with_systems, running"),
        );
    }
}

fn model(a: &mut AircraftDefinition) -> &mut FlightModelDefinition {
    a.flight_model.as_mut().unwrap()
}

fn ground(a: &mut AircraftDefinition) -> &mut GroundHandlingDefinition {
    model(a).ground.as_mut().unwrap()
}

fn surface(a: &mut AircraftDefinition, material: GroundMaterial) -> &mut GroundSurfaceDefinition {
    ground(a).surfaces.iter_mut().find(|s| s.material == material).unwrap()
}

/// Gate 2's single edits of the factory's definition, each named.
fn edits() -> Vec<(&'static str, AircraftDefinition)> {
    let edit = |change: fn(&mut AircraftDefinition)| {
        let mut a = trainer_m7_ground();
        change(&mut a);
        a
    };
    assert_eq!(FLIGHT_MODEL_SCHEMA_VERSION, 1);
    vec![
        ("the model ID", edit(|a| model(a).model_id = "vectorfs-native-m7-ground-v2".to_owned())),
        ("the revision, 2", edit(|a| model(a).revision = 2)),
        ("the schema version, 2", edit(|a| model(a).schema_version = 2)),
        ("the ground group removed", edit(|a| model(a).ground = None)),
        (
            "asphalt's kinetic friction ratio, 1.5",
            edit(|a| surface(a, GroundMaterial::Asphalt).kinetic_friction_ratio = 1.5),
        ),
        (
            "the steering group's gear, left-main",
            edit(|a| ground(a).steering.as_mut().unwrap().gear_id = "left-main".to_owned()),
        ),
        (
            "a fourth gear",
            edit(|a| {
                let mut tail = a.gear[0].clone();
                (tail.id, tail.steering, tail.position) = ("tail".to_owned(), false, [-4.2, 0.0, 0.45]);
                a.gear.push(tail);
            }),
        ),
        (
            "dirt's maximum gradient too small for its RMS",
            edit(|a| surface(a, GroundMaterial::Dirt).roughness.as_mut().unwrap().maximum_gradient = 1e-6),
        ),
    ]
}

/// The factory's engine at rest, after a second of ticks, with its running controls.
fn factory_engine() -> SimulationEngine {
    let env = environment();
    let (state, controls) = create_state_with_systems(
        &trainer_m7_ground(),
        &env,
        &parked(),
        0.0,
        SystemsInitialCondition::Running,
    )
    .unwrap();
    let mut engine = SimulationEngine::from_state(env, state, controls, trainer_m7_ground()).unwrap();
    steps(&mut engine);
    engine
}

/// `state` refused with the aircraft `aircraft` by `from_state`, by `reset` and an unpaused `step`
/// on `engine` holding that aircraft, and by `dynamics::advance`; the engine unchanged after each.
fn refused_everywhere(
    engine: &mut SimulationEngine,
    aircraft: &AircraftDefinition,
    state: &SimulationState,
    what: &str,
) {
    let (env, controls) = (engine.environment.clone(), engine.controls);
    unavailable(
        SimulationEngine::from_state(env.clone(), state.clone(), controls, aircraft.clone()),
        &format!("{what}: from_state"),
    );
    engine.aircraft = aircraft.clone();
    let before = held(engine);
    unavailable(engine.reset(state.clone(), controls), &format!("{what}: reset"));
    assert_eq!(held(engine), before, "{what}: reset changed the engine");
    engine.paused = false;
    let before = held(engine);
    unavailable(engine.step(), &format!("{what}: step"));
    assert_eq!(held(engine), before, "{what}: step changed the engine");
    unavailable(advance(state, &controls, &env, aircraft, PHYSICS_DT), &format!("{what}: advance"));
}

/// Gate 2: each single edit of the factory's definition is refused with "flight model evaluator
/// unavailable" by `from_state`, `reset` and `step` (the engine's public `aircraft` set to the
/// edit, as no engine can be built with one; unpaused, since a paused engine's `step` checks
/// nothing) and `dynamics::advance` with the factory's state; the engine's state, controls and
/// tick count unchanged after each.
#[test]
fn each_single_edit_of_the_factorys_definition_is_refused() {
    let edits = edits();
    assert_eq!(edits.len(), 8);
    for (what, aircraft) in edits {
        let mut engine = factory_engine();
        let state = engine.state.clone();
        refused_everywhere(&mut engine, &aircraft, &state, what);
    }
}

/// Gate 2: memory with the systems trainer, and the factory's aircraft with a state stripped of
/// its memory, are refused the same way. For `step` the engine holds the refused pair, its
/// public `state` set to it.
#[test]
fn memory_without_the_installation_and_the_installation_without_memory_are_refused() {
    let engine = factory_engine();
    let with_memory = engine.state.clone();
    let stripped = SimulationState { flight_model: None, ..with_memory.clone() };
    let empty = SimulationState { flight_model: Some(FlightModelState::default()), ..with_memory.clone() };
    for (what, aircraft, state) in [
        ("memory with the systems trainer", trainer_with_systems(), with_memory),
        ("the factory's aircraft without its memory", trainer_m7_ground(), stripped),
        ("the factory's aircraft with an empty flight model state", trainer_m7_ground(), empty),
    ] {
        let mut engine = factory_engine();
        unavailable(
            SimulationEngine::from_state(
                engine.environment.clone(),
                state.clone(),
                engine.controls,
                aircraft.clone(),
            ),
            &format!("{what}: from_state"),
        );
        engine.aircraft = aircraft.clone();
        let before = held(&engine);
        unavailable(engine.reset(state.clone(), engine.controls), &format!("{what}: reset"));
        assert_eq!(held(&engine), before, "{what}: reset changed the engine");
        engine.state = state.clone();
        engine.paused = false;
        let before = held(&engine);
        unavailable(engine.step(), &format!("{what}: step"));
        assert_eq!(held(&engine), before, "{what}: step changed the engine");
        unavailable(
            advance(&state, &engine.controls, &engine.environment, &aircraft, PHYSICS_DT),
            &format!("{what}: advance"),
        );
    }
}

/// Gate 5's airborne half (the proposal's airborne gate): from the factory, at 3 000 m and
/// 50 m/s untrimmed, 60 s of elevator, aileron, rudder and throttle inputs (the prototype's
/// check 1) through the engine. Neither flight enters contact mode, and every tick's state is
/// the systems trainer's from the same initial condition bit for bit, the factory's memory
/// staying its parked start.
#[test]
fn airborne_the_factorys_flight_is_the_systems_trainers_bit_for_bit() {
    let env = environment();
    let initial = InitialCondition { altitude_msl: 3000.0, airspeed: 50.0, ..parked() };
    let start = |aircraft: AircraftDefinition| {
        let (state, controls) =
            create_state_with_systems(&aircraft, &env, &initial, 0.0, SystemsInitialCondition::Running)
                .unwrap();
        let mut engine = SimulationEngine::from_state(env.clone(), state, controls, aircraft).unwrap();
        engine.paused = false;
        engine
    };
    let (mut factory, mut plain) = (start(trainer_m7_ground()), start(trainer_with_systems()));
    let memory = factory.state.flight_model.clone();
    assert!(memory.as_ref().and_then(|f| f.ground.as_ref()).is_some());
    assert_eq!(bits(&factory.state), bits(&plain.state));
    let c = factory.controls;
    let mut lowest = f64::INFINITY;
    for tick in 0..60 * 120 {
        let t = f64::from(tick) / 120.0;
        let controls = Controls {
            elevator: c.elevator + 0.05 * (0.5 * t).sin(),
            aileron: c.aileron + 0.1 * (0.7 * t).sin(),
            rudder: c.rudder + 0.1 * (0.3 * t).sin(),
            throttle: (c.throttle + 0.1 * (0.2 * t).sin()).clamp(0.0, 1.0),
            ..c
        };
        for engine in [&mut factory, &mut plain] {
            engine.set_controls(controls).unwrap();
            assert!(!engine.step().unwrap().paused, "tick {tick}: {:?}", engine.pause_reason);
            assert!(!engine.state.contact_mode && !engine.state.crashed, "tick {tick}");
        }
        assert_eq!(bits(&factory.state), bits(&plain.state), "tick {tick}");
        assert_eq!(factory.state.flight_model, memory, "tick {tick}");
        lowest = lowest.min(vfs_core::geodesy::from_ecef(factory.state.position).altitude);
    }
    eprintln!(
        "airborne from the factory: 7200 ticks identical to the systems trainer's, lowest {lowest:.0} m"
    );
}
