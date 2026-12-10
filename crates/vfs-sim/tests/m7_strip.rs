//! M7 slice 2, step 1 (docs/design/m7-strip-step1.md), in a production build. Gate 1's pins:
//! the legacy, systems and installation trainers' JSON bytes and definition hashes, committed
//! before the strip types exist, so adding the types can't change a byte. The installation's
//! initial state at the replay gate's start is pinned beside that gate (ground/replay_gate.rs).
//! Gate 3: the strip group and its memory refused by every entry point; `live::installed`'s
//! refusal is tested in the crate (ground/live.rs).
use sha2::{Digest, Sha256};
use std::sync::Arc;
use vfs_core::{flight_model::*, math::DEG, systems::SystemsInitialCondition, types::*};
use vfs_sim::{
    SimError,
    aircraft::{trainer, trainer_m7_ground, trainer_with_systems},
    dynamics::{PHYSICS_DT, advance},
    engine::SimulationEngine,
    recording::definition_hash,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state_with_systems, trim_installed},
};

#[test]
fn gate_1_the_trainers_json_bytes_and_definition_hashes_are_pinned() {
    let got: Vec<_> = [trainer(), trainer_with_systems(), trainer_m7_ground()]
        .iter()
        .map(|aircraft| {
            let json = serde_json::to_vec(aircraft).unwrap();
            [format!("{:x}", Sha256::digest(&json)), definition_hash(aircraft).unwrap()]
        })
        .collect();
    // Each factory's JSON bytes' SHA-256, then its definition_hash.
    let pinned = [
        // trainer()
        [
            "bd060a83915d4b5d9f6052e6dba9dfc42bb0eb7bf6215e28338c4c1fb6f81b5f",
            "9b49087a5dd6488927bb2992b1569c018da018771ad339ce2650c331702e876f",
        ],
        // trainer_with_systems()
        [
            "ed1bb62130f86eb6a6b249579f700c45ffb194e930afca1bb8a684e5a67065ba",
            "6a2ab33638ee76392032ad4865a5ec097b24967f73428d1ba3997b8328c6dc5a",
        ],
        // trainer_m7_ground()
        [
            "cafeb42d8dd6a9704c56f6d977aa4280bff89cd24e7e240f8f9013104bcb7d2e",
            "a49fe26325254a63258dc2b92221a7240509d8dcfba6e18ab396f3002fc768b2",
        ],
    ];
    assert_eq!(got, pinned);
}

/// The harness's range: a level plane through sea level at 40 N 75 W, calm (as m7_admission.rs).
fn environment() -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: Weather::default(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    }
}

/// At rest on the range's asphalt, heading north with full fuel, the wheels just touching.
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

/// Airborne on the range at 300 m and 85 kt, where the factory's trim succeeds, so a refusal by
/// the entry points that trim is the group's.
fn airborne() -> InitialCondition {
    InitialCondition { altitude_msl: 300.0, airspeed: 85.0 * 1852.0 / 3600.0, ..parked() }
}

/// Gate 3's stated test group (m7-strip-step1.md, "Gate 3 and gate 2, made exact"): a wing pair,
/// a half-tail pair and a fin on one polar. Only its presence is under test.
fn group() -> StripAerodynamicsDefinition {
    let surface = |id: &str, kind, mirror_of: Option<&str>, y: f64| LiftingSurfaceDefinition {
        id: id.into(),
        kind,
        mirror_of: mirror_of.map(Into::into),
        panels: vec![PanelDefinition {
            root_leading_edge_m: [0.5, 0.0, -0.7],
            tip_leading_edge_m: [0.4, y, -0.8],
            root_chord_m: 1.5,
            tip_chord_m: 1.1,
            root_incidence_rad: 0.0,
            tip_incidence_rad: 0.0,
            polar: "section".into(),
        }],
        strips: 8,
        controls: vec![],
        reflected_at_root: kind == LiftingSurfaceKind::Fin,
    };
    let pi = std::f64::consts::PI;
    StripAerodynamicsDefinition {
        surfaces: vec![
            surface("left-wing", LiftingSurfaceKind::Wing, None, -5.5),
            surface("right-wing", LiftingSurfaceKind::Wing, Some("left-wing"), 5.5),
            surface("left-tail", LiftingSurfaceKind::HorizontalTail, None, -1.72),
            surface("right-tail", LiftingSurfaceKind::HorizontalTail, Some("left-tail"), 1.72),
            surface("fin", LiftingSurfaceKind::Fin, None, 0.0),
        ],
        polars: vec![SectionPolarDefinition {
            id: "section".into(),
            reynolds_number: 3.0e6,
            alpha_rad: vec![-pi, 0.0, pi],
            cl: vec![0.0, 0.0, 0.0],
            cd: vec![0.01, 0.006, 0.01],
            cm_quarter_chord: vec![0.0, 0.0, 0.0],
        }],
        body: BodyElementDefinition {
            drag_area_m2: 0.19,
            drag_point_m: [0.12, 0.0, -0.75],
            wing_height_roll_per_rad: -0.0304,
        },
        interference: WingBodyInterferenceDefinition {
            fuselage_half_width_m: 0.5,
            fin_sideslip_factor: 0.8607,
        },
        stall_warning: StallWarningDefinition {
            surface: "left-wing".into(),
            span_station_m: 1.5,
            margin_rad: 0.1,
        },
    }
}

/// 24 lag states: 16 half-tail strips and 8 fin strips.
fn strip_memory() -> StripAerodynamicsState {
    StripAerodynamicsState { tail_downwash_mps: vec![0.0; 16], fin_sidewash_mps: vec![0.0; 8] }
}

fn with_group(mut a: AircraftDefinition) -> AircraftDefinition {
    let model = a.flight_model.get_or_insert_with(|| FlightModelDefinition {
        schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
        model_id: "vectorfs-native-m7-ground-v1".into(),
        revision: 1,
        ground: None,
        strips: None,
        provenance: Default::default(),
    });
    model.strips = Some(group());
    a
}

fn with_memory(mut s: SimulationState) -> SimulationState {
    s.flight_model.get_or_insert_with(FlightModelState::default).strips = Some(strip_memory());
    s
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

/// The factory's engine at rest after a second of ticks, and its recording (v4).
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
    engine.paused = false;
    for _ in 0..120 {
        assert!(!engine.step().unwrap().paused);
    }
    engine
}

/// The legacy trainer's engine, airborne, after a tick, and its recording (v2).
fn legacy_engine() -> SimulationEngine {
    let mut engine = SimulationEngine::new(environment(), &airborne(), trainer()).unwrap();
    engine.paused = false;
    engine.step().unwrap();
    engine
}

/// The four cases: (a) the systems trainer with a flight model holding only the group, with its
/// own state; (b) the factory with the group added, with its state and memory; (c) the factory
/// with strip memory added to its state; (d) the legacy trainer with a state holding only strip
/// memory. Each with the engine whose recording it is checked against.
fn cases() -> Vec<(&'static str, AircraftDefinition, SimulationState, SimulationEngine)> {
    let factory = factory_engine();
    let systems = create_state_with_systems(
        &trainer_with_systems(),
        &environment(),
        &parked(),
        0.0,
        SystemsInitialCondition::Running,
    )
    .unwrap()
    .0;
    let legacy = legacy_engine();
    let legacy_memory = SimulationState {
        flight_model: Some(FlightModelState { ground: None, strips: Some(strip_memory()) }),
        ..legacy.state.clone()
    };
    vec![
        (
            "(a) the systems trainer with only the group",
            with_group(trainer_with_systems()),
            systems,
            factory_engine(),
        ),
        (
            "(b) the factory with the group",
            with_group(trainer_m7_ground()),
            factory.state.clone(),
            factory_engine(),
        ),
        (
            "(c) the factory with strip memory",
            trainer_m7_ground(),
            with_memory(factory.state.clone()),
            factory,
        ),
        ("(d) the legacy trainer with strip memory", trainer(), legacy_memory, legacy),
    ]
}

/// Gate 3 (m7-strip-step1.md): each case refused with the evaluator's error by `from_state`, by
/// `reset` and an unpaused `step` on an engine holding the case's aircraft and state, and by
/// `dynamics::advance`; the engine unchanged after each.
#[test]
fn gate_3_each_case_is_refused_by_every_entry_point_that_takes_a_state() {
    for (what, aircraft, state, mut engine) in cases() {
        let (env, controls) = (engine.environment.clone(), engine.controls);
        unavailable(
            SimulationEngine::from_state(env.clone(), state.clone(), controls, aircraft.clone()),
            &format!("{what}: from_state"),
        );
        engine.aircraft = aircraft.clone();
        let before = held(&engine);
        unavailable(engine.reset(state.clone(), controls), &format!("{what}: reset"));
        assert_eq!(held(&engine), before, "{what}: reset changed the engine");
        engine.state = state.clone();
        engine.paused = false;
        let before = held(&engine);
        unavailable(engine.step(), &format!("{what}: step"));
        assert_eq!(held(&engine), before, "{what}: step changed the engine");
        unavailable(advance(&state, &controls, &env, &aircraft, PHYSICS_DT), &format!("{what}: advance"));
    }
}

/// Gate 3: the entry points that build their own state take cases (a) and (b): `new`,
/// `new_with_systems` (Running and ColdAndDark), `create_state_with_systems` and
/// `trim_installed`, airborne, where the factory itself trims and builds.
#[test]
fn gate_3_the_definition_cases_are_refused_by_every_entry_point_that_builds_a_state() {
    let env = environment();
    assert!(trim_installed(&trainer_m7_ground(), &env, &airborne()).is_ok());
    for (what, aircraft) in [
        ("(a) the systems trainer with only the group", with_group(trainer_with_systems())),
        ("(b) the factory with the group", with_group(trainer_m7_ground())),
    ] {
        unavailable(
            SimulationEngine::new(env.clone(), &airborne(), aircraft.clone()),
            &format!("{what}: new"),
        );
        for condition in [SystemsInitialCondition::Running, SystemsInitialCondition::ColdAndDark] {
            unavailable(
                SimulationEngine::new_with_systems(env.clone(), &airborne(), aircraft.clone(), condition),
                &format!("{what}: new_with_systems {condition:?}"),
            );
        }
        for condition in [SystemsInitialCondition::Running, SystemsInitialCondition::ColdAndDark] {
            unavailable(
                create_state_with_systems(&aircraft, &env, &airborne(), 0.0, condition),
                &format!("{what}: create_state_with_systems {condition:?}"),
            );
        }
        unavailable(trim_installed(&aircraft, &env, &airborne()), &format!("{what}: trim_installed"));
    }
}

/// Gate 3, as made exact before it ran: a recording whose definition has the group (its header's
/// digest set to that definition's) fails v4's compatibility check, as every definition
/// `checked_installation` refuses does; one whose initial state has strip memory fails the
/// state's validation with the evaluator's error. `Recording::validate` and `begin_replay`
/// alike, the engine unchanged.
#[test]
fn gate_3_recordings_with_the_group_or_its_memory_are_refused() {
    for (what, aircraft, state, mut engine) in cases() {
        let mut recording = engine.recording().unwrap();
        let definition_case = state.flight_model.as_ref().is_none_or(|f| f.strips.is_none());
        if definition_case {
            recording.header.aircraft_digest = definition_hash(&aircraft).unwrap();
        } else {
            recording.body.initial = state.clone();
        }
        let check = |result: Result<(), SimError>, call: &str| {
            if definition_case {
                assert!(
                    matches!(
                        result,
                        Err(SimError::InvalidRecording("incompatible version, aircraft or duration"))
                    ),
                    "{what}: {call}: {result:?}"
                );
            } else {
                unavailable(result, &format!("{what}: {call}"));
            }
        };
        check(recording.validate(&aircraft), "validate");
        engine.aircraft = aircraft.clone();
        let before = held(&engine);
        check(engine.begin_replay(recording).map(|_| ()), "begin_replay");
        assert_eq!(held(&engine), before, "{what}: begin_replay changed the engine");
    }
}
