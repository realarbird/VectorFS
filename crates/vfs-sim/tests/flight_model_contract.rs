//! A shared type must not silently opt a flight into equations that have not landed yet.
use std::sync::Arc;
use vfs_core::{flight_model::*, math::DEG, types::*};
use vfs_sim::{
    SimError,
    aerodynamics::evaluate_forces,
    aircraft::trainer,
    dynamics::{PHYSICS_DT, advance},
    engine::SimulationEngine,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state},
};

fn environment() -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: standard_weather(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    }
}

fn model() -> FlightModelDefinition {
    serde_json::from_value(serde_json::json!({
        "schemaVersion": FLIGHT_MODEL_SCHEMA_VERSION,
        "modelId": "vectorfs-native-m7-ground-v1",
        "revision": 1,
        "provenance": {}
    }))
    .unwrap()
}

fn unavailable<T>(result: Result<T, SimError>) {
    assert!(matches!(result, Err(SimError::InvalidInput("flight model evaluator unavailable"))));
}

#[test]
fn definitions_and_state_cannot_run_on_legacy_equations() {
    let env = environment();
    let initial = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 1000.0,
        airspeed: 50.0,
        ..Default::default()
    };
    let mut engine = SimulationEngine::new(env.clone(), &initial, trainer()).unwrap();
    let before = engine.snapshot().unwrap();
    let mut aircraft = engine.aircraft.clone();
    aircraft.flight_model = Some(model());
    unavailable(create_state(&aircraft, &env, &initial, 0.0));
    unavailable(evaluate_forces(&engine.state, &engine.controls, &env, &aircraft));
    unavailable(SimulationEngine::from_state(env.clone(), engine.state.clone(), engine.controls, aircraft));

    let mut state = engine.state.clone();
    state.flight_model = Some(FlightModelState::default());
    unavailable(evaluate_forces(&state, &engine.controls, &env, &engine.aircraft));
    unavailable(advance(&state, &engine.controls, &env, &engine.aircraft, PHYSICS_DT));
    unavailable(engine.reset(state, engine.controls));
    assert_eq!(engine.snapshot().unwrap(), before, "failed admission never replaces the live flight");
}

#[test]
fn existing_recording_versions_refuse_new_flight_model_memory() {
    let env = environment();
    let initial = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 1000.0,
        airspeed: 50.0,
        ..Default::default()
    };
    let mut engine = SimulationEngine::new(env, &initial, trainer()).unwrap();
    engine.paused = false;
    engine.step().unwrap();
    let mut recording = engine.recording().unwrap();
    recording.body.initial.flight_model = Some(FlightModelState::default());
    let before = engine.snapshot().unwrap();
    unavailable(engine.begin_replay(recording));
    assert_eq!(engine.snapshot().unwrap(), before);
}

#[test]
fn wind_definitions_and_memory_are_refused_everywhere() {
    let env = environment();
    let initial = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 1000.0,
        airspeed: 50.0,
        ..Default::default()
    };
    let mut engine = SimulationEngine::new(env.clone(), &initial, trainer()).unwrap();
    let before = engine.snapshot().unwrap();

    let wind_model: FlightModelDefinition = serde_json::from_value(serde_json::json!({
        "schemaVersion": FLIGHT_MODEL_SCHEMA_VERSION,
        "modelId": "vectorfs-native-m7-wind-v1",
        "revision": 1,
        "wind": {
            "dryden": {
                "wingSpanM": 11.0,
                "minConvectionSpeedMps": 5.0,
                "severeW20Mps": 23.15,
                "gustSpreadToW20Ratio": 1.73,
                "lowAltitudeFloorM": 3.048,
                "lowAltitudeCeilingM": 304.8,
                "highAltitudeFloorM": 609.6,
                "highAltitudeScaleLengthM": 533.4,
                "highAltitudeExceedance": []
            }
        },
        "provenance": {}
    }))
    .unwrap();

    let mut aircraft = engine.aircraft.clone();
    aircraft.flight_model = Some(wind_model);
    unavailable(create_state(&aircraft, &env, &initial, 0.0));
    unavailable(evaluate_forces(&engine.state, &engine.controls, &env, &aircraft));
    unavailable(SimulationEngine::from_state(env.clone(), engine.state.clone(), engine.controls, aircraft));

    let mut state = engine.state.clone();
    state.flight_model =
        Some(FlightModelState { ground: None, wind: Some(WindDisturbanceState::default()), strips: None });
    unavailable(evaluate_forces(&state, &engine.controls, &env, &engine.aircraft));
    unavailable(advance(&state, &engine.controls, &env, &engine.aircraft, PHYSICS_DT));
    unavailable(engine.reset(state.clone(), engine.controls));
    assert_eq!(engine.snapshot().unwrap(), before);

    engine.paused = false;
    engine.step().unwrap();
    let mut recording = engine.recording().unwrap();
    recording.body.initial.flight_model = state.flight_model;
    let before_replay = engine.snapshot().unwrap();
    unavailable(engine.begin_replay(recording));
    assert_eq!(engine.snapshot().unwrap(), before_replay);
}
