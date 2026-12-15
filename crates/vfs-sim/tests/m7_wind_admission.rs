//! M7 Slice 3 Step 7a (`docs/design/m7-wind-admission.md`, Gate 7.2), compiled WITHOUT `cfg(test)`
//! on `vfs-sim`, so every test exercises production admission:
//! - `trainer_m7_ground_wind()` with `create_state_with_systems` is admitted by `from_state` and
//!   `new_with_systems(ColdAndDark)` and steps cleanly; `new` and `new_with_systems(Running)` stay
//!   refused in Step 7a.
//! - Standalone `vectorfs-native-m7-wind-v1` is refused everywhere in production.
//! - Each single-field edit of `trainer_m7_ground_wind()` and each memory mismatch is refused
//!   atomically by `from_state`, `reset`, unpaused `step`, and `dynamics::advance`.
//! - Zero-intensity airborne flight with `trainer_m7_ground_wind()` matches `trainer_m7_ground()`
//!   and `trainer_with_systems()` tick-for-tick to the exact bit on body state/systems,
//!   `SensorFrame`, and `FlightModelFrame` apart from `wind` and `model_id`.
use std::sync::Arc;
use vfs_core::{flight_model::*, math::DEG, systems::SystemsInitialCondition, types::*};
use vfs_sim::{
    SimError,
    aircraft::{trainer_m7_ground, trainer_m7_ground_wind, trainer_with_systems},
    dynamics::{PHYSICS_DT, advance, pack},
    engine::SimulationEngine,
    recording::Recording,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state_with_systems},
};

const GROUND_WIND_MODEL_ID: &str = "vectorfs-native-m7-ground-wind-v1";
const WIND_ONLY_MODEL_ID: &str = "vectorfs-native-m7-wind-v1";
/// Night UTC at 40 N 75 W (04:00 UTC = 23:00 local EST -> sun well below horizon -> 0 thermals).
const NIGHT_UTC_MS: f64 = 1793505600000.0;

fn calm_night_env() -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: Weather { wind_speed: 0.0, gust: 0.0, turbulence: 0.0, ..Weather::default() },
        utc: NIGHT_UTC_MS,
        turbulence_seed: 172,
    }
}

fn turbulent_env() -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: Weather {
            wind_direction: 270.0,
            wind_speed: 0.0,
            gust: 0.0,
            turbulence: 2.0 / 3.0,
            ..Weather::default()
        },
        utc: 1793545200000.0,
        turbulence_seed: 172,
    }
}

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

fn held(engine: &SimulationEngine) -> String {
    format!("{:?} {:?} {}", engine.state, engine.controls, engine.ticks())
}

fn state_bits(s: &SimulationState) -> String {
    let words: Vec<u64> = pack(s).iter().chain([&s.time]).map(|v| v.to_bits()).collect();
    format!("{words:x?} {:?} {} {}", s.systems, s.contact_mode, s.crashed)
}

fn sensor_bits(s: &SensorFrame) -> Vec<u8> {
    serde_json::to_vec(s).expect("serialize SensorFrame")
}

fn ground_frame_bits(g: &GroundHandlingFrame) -> Vec<u8> {
    serde_json::to_vec(g).expect("serialize GroundHandlingFrame")
}

fn steps_ground_wind(engine: &mut SimulationEngine) {
    engine.paused = false;
    let ticks = engine.ticks();
    let mut last_ground = None;
    let mut last_wind = None;
    for _ in 0..120 {
        let snapshot = engine.step().unwrap();
        assert!(!snapshot.paused, "{:?}", engine.pause_reason);
        let frame = snapshot.flight_model.expect("ground+wind flight_model frame");
        assert_eq!(frame.model_id, GROUND_WIND_MODEL_ID);
        last_ground = frame.ground;
        last_wind = frame.wind;
    }
    assert_eq!(engine.ticks(), ticks + 120);
    assert!(engine.state.contact_mode);
    assert!(last_ground.expect("ground frame").wheels.iter().all(|w| w.contact));
    let wf = last_wind.expect("wind frame");
    assert_eq!(wf.noise_counter, u64::from(ticks) + 119);
}

fn factory_engine() -> SimulationEngine {
    let env = turbulent_env();
    let (state, controls) = create_state_with_systems(
        &trainer_m7_ground_wind(),
        &env,
        &parked(),
        0.0,
        SystemsInitialCondition::Running,
    )
    .unwrap();
    let mut engine = SimulationEngine::from_state(env, state, controls, trainer_m7_ground_wind()).unwrap();
    steps_ground_wind(&mut engine);
    engine
}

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

#[test]
fn gate7_2_factory_admitted_and_running_trim_matches_legacy_in_step_7b() {
    let env = turbulent_env();
    let (state, controls) = create_state_with_systems(
        &trainer_m7_ground_wind(),
        &env,
        &parked(),
        0.0,
        SystemsInitialCondition::Running,
    )
    .unwrap();
    let fm = state.flight_model.as_ref().expect("initial flight_model memory");
    assert!(fm.ground.is_some(), "initial parked ground memory");
    assert_eq!(fm.wind, Some(WindDisturbanceState::default()), "initial zeroed wind memory");

    let mut engine =
        SimulationEngine::from_state(env.clone(), state, controls, trainer_m7_ground_wind()).unwrap();
    steps_ground_wind(&mut engine);

    let mut cold = SimulationEngine::new_with_systems(
        env.clone(),
        &parked(),
        trainer_m7_ground_wind(),
        SystemsInitialCondition::ColdAndDark,
    )
    .unwrap();
    assert!(cold.state.flight_model.as_ref().and_then(|f| f.ground.as_ref()).is_some());
    assert_eq!(cold.state.flight_model.as_ref().and_then(|f| f.wind), Some(WindDisturbanceState::default()));
    steps_ground_wind(&mut cold);

    // Legacy `trim_aircraft` stays refused; Step 7b extends `trim_installed`, `new`, and
    // `new_with_systems(Running)` by GROUND_WIND_MODEL_ID, matching legacy/ground trim bit-for-bit.
    let airborne = InitialCondition { altitude_msl: 2000.0, airspeed: 45.0, ..parked() };
    unavailable(
        vfs_sim::trim::trim_aircraft(&trainer_m7_ground_wind(), &env, &airborne),
        "legacy trim_aircraft",
    );
    let legacy_trim = vfs_sim::trim::trim_installed(&trainer_with_systems(), &env, &airborne).unwrap();
    let ground_trim = vfs_sim::trim::trim_installed(&trainer_m7_ground(), &env, &airborne).unwrap();
    let gw_trim = vfs_sim::trim::trim_installed(&trainer_m7_ground_wind(), &env, &airborne).unwrap();
    assert_eq!(gw_trim.residual.to_bits(), legacy_trim.residual.to_bits());
    assert_eq!(gw_trim.iterations, legacy_trim.iterations);
    assert_eq!(format!("{:?}", gw_trim.controls), format!("{:?}", legacy_trim.controls));
    assert_eq!(state_bits(&gw_trim.state), state_bits(&legacy_trim.state));
    assert_eq!(
        gw_trim.state.flight_model.as_ref().unwrap().ground,
        ground_trim.state.flight_model.as_ref().unwrap().ground,
    );
    assert_eq!(gw_trim.state.flight_model.as_ref().unwrap().wind, Some(WindDisturbanceState::default()));
    let via_new = SimulationEngine::new(env.clone(), &airborne, trainer_m7_ground_wind()).unwrap();
    let mut running = SimulationEngine::new_with_systems(
        env.clone(),
        &airborne,
        trainer_m7_ground_wind(),
        SystemsInitialCondition::Running,
    )
    .unwrap();
    assert_eq!(format!("{:?}", via_new.state), format!("{:?}", running.state));
    assert_eq!(via_new.controls, running.controls);
    running.paused = false;
    let snap = running.step().unwrap();
    assert!(!snap.paused);
    assert_eq!(snap.flight_model.as_ref().unwrap().model_id, GROUND_WIND_MODEL_ID);
    assert!(snap.flight_model.as_ref().unwrap().wind.is_some());

    // Production v4 recording roundtrip & model mismatch refusal.
    let rec = engine.recording().unwrap();
    assert_eq!(rec.header.version, 4);
    assert_eq!(rec.header.physics_model, GROUND_WIND_MODEL_ID);
    let bytes = rec.to_bytes().unwrap();
    let decoded = Recording::from_bytes(&bytes, &trainer_m7_ground_wind()).unwrap();
    assert_eq!(decoded, rec);
    assert!(
        Recording::from_bytes(&bytes, &trainer_m7_ground()).is_err(),
        "ground+wind recording must be refused against trainer_m7_ground()"
    );
}

#[test]
fn gate7_2_standalone_wind_only_model_refused_in_production() {
    let mut wind_only = trainer_m7_ground_wind();
    {
        let fm = wind_only.flight_model.as_mut().unwrap();
        fm.model_id = WIND_ONLY_MODEL_ID.to_owned();
        fm.ground = None;
    }
    let env = turbulent_env();
    let (mut state, controls) = create_state_with_systems(
        &trainer_with_systems(),
        &env,
        &parked(),
        0.0,
        SystemsInitialCondition::Running,
    )
    .unwrap();
    state.flight_model =
        Some(FlightModelState { ground: None, wind: Some(WindDisturbanceState::default()), strips: None });

    unavailable(
        SimulationEngine::new_with_systems(
            env.clone(),
            &parked(),
            wind_only.clone(),
            SystemsInitialCondition::ColdAndDark,
        ),
        "wind-only ColdAndDark",
    );
    unavailable(
        SimulationEngine::new_with_systems(
            env.clone(),
            &InitialCondition { altitude_msl: 2000.0, airspeed: 45.0, ..parked() },
            wind_only.clone(),
            SystemsInitialCondition::Running,
        ),
        "wind-only Running",
    );
    unavailable(
        vfs_sim::trim::trim_installed(
            &wind_only,
            &env,
            &InitialCondition { altitude_msl: 2000.0, airspeed: 45.0, ..parked() },
        ),
        "wind-only trim_installed",
    );
    let mut engine = factory_engine();
    engine.state = state.clone();
    engine.controls = controls;
    refused_everywhere(&mut engine, &wind_only, &state, "standalone WIND_MODEL_ID in production");
}

fn model(a: &mut AircraftDefinition) -> &mut FlightModelDefinition {
    a.flight_model.as_mut().unwrap()
}

fn wind(a: &mut AircraftDefinition) -> &mut WindDisturbanceDefinition {
    model(a).wind.as_mut().unwrap()
}

fn ground(a: &mut AircraftDefinition) -> &mut GroundHandlingDefinition {
    model(a).ground.as_mut().unwrap()
}

#[test]
fn gate7_2_each_single_edit_of_ground_wind_definition_is_refused() {
    let edit = |change: fn(&mut AircraftDefinition)| {
        let mut a = trainer_m7_ground_wind();
        change(&mut a);
        a
    };
    let edits = vec![
        ("changed model_id", edit(|a| model(a).model_id = "vectorfs-native-m7-ground-wind-v2".to_owned())),
        ("changed revision (2)", edit(|a| model(a).revision = 2)),
        ("changed schema_version (2)", edit(|a| model(a).schema_version = 2)),
        ("wind group removed", edit(|a| model(a).wind = None)),
        ("ground group removed", edit(|a| model(a).ground = None)),
        ("min_convection_speed_mps = 0", edit(|a| wind(a).dryden.min_convection_speed_mps = 0.0)),
        ("ridge.height_scale_m = 0", edit(|a| wind(a).ridge.as_mut().unwrap().height_scale_m = 0.0)),
        (
            "thermals.max_core_speed_mps = -1",
            edit(|a| wind(a).thermals.as_mut().unwrap().max_core_speed_mps = -1.0),
        ),
        ("non-finite pitot_position_body_m", edit(|a| wind(a).pitot_position_body_m[0] = f64::NAN)),
        (
            "dirt maximum_gradient too small for RMS",
            edit(|a| {
                ground(a)
                    .surfaces
                    .iter_mut()
                    .find(|s| s.material == GroundMaterial::Dirt)
                    .unwrap()
                    .roughness
                    .as_mut()
                    .unwrap()
                    .maximum_gradient = 1e-6;
            }),
        ),
    ];
    for (what, aircraft) in edits {
        let mut engine = factory_engine();
        let state = engine.state.clone();
        refused_everywhere(&mut engine, &aircraft, &state, what);
    }
}

#[test]
fn gate7_2_memory_mismatches_and_nan_wind_memory_are_refused() {
    let base = factory_engine();
    let gw_state = base.state.clone();
    let mut ground_only_state = gw_state.clone();
    ground_only_state.flight_model.as_mut().unwrap().wind = None;
    let stripped = SimulationState { flight_model: None, ..gw_state.clone() };
    let mut nan_u = gw_state.clone();
    nan_u.flight_model.as_mut().unwrap().wind.as_mut().unwrap().u_state = f64::NAN;
    let mut nan_offset = gw_state.clone();
    nan_offset.flight_model.as_mut().unwrap().wind.as_mut().unwrap().thermal_air_offset_m[0] = f64::NAN;
    let mut nan_anchor = gw_state.clone();
    nan_anchor.flight_model.as_mut().unwrap().wind.as_mut().unwrap().thermal_anchor = Some([f64::NAN, 0.0]);

    for (what, aircraft, state) in [
        ("wind memory on trainer_m7_ground()", trainer_m7_ground(), gw_state.clone()),
        ("wind memory on trainer_with_systems()", trainer_with_systems(), gw_state.clone()),
        ("stripped wind memory on trainer_m7_ground_wind()", trainer_m7_ground_wind(), ground_only_state),
        ("stripped flight_model on trainer_m7_ground_wind()", trainer_m7_ground_wind(), stripped),
        ("NaN u_state on trainer_m7_ground_wind()", trainer_m7_ground_wind(), nan_u),
        ("NaN thermal_air_offset_m on trainer_m7_ground_wind()", trainer_m7_ground_wind(), nan_offset),
        ("NaN thermal_anchor on trainer_m7_ground_wind()", trainer_m7_ground_wind(), nan_anchor),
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

#[test]
fn gate7_2_production_zero_intensity_airborne_matches_ground_and_legacy_to_the_bit() {
    let env = calm_night_env();
    let initial = InitialCondition { altitude_msl: 3000.0, airspeed: 50.0, ..parked() };
    let start = |aircraft: AircraftDefinition| {
        let (state, controls) =
            create_state_with_systems(&aircraft, &env, &initial, 0.0, SystemsInitialCondition::Running)
                .unwrap();
        let mut engine = SimulationEngine::from_state(env.clone(), state, controls, aircraft).unwrap();
        engine.paused = false;
        engine
    };
    let mut gw = start(trainer_m7_ground_wind());
    let mut g = start(trainer_m7_ground());
    let mut legacy = start(trainer_with_systems());

    assert_eq!(state_bits(&gw.state), state_bits(&g.state));
    assert_eq!(state_bits(&gw.state), state_bits(&legacy.state));
    let c = gw.controls;

    for tick in 0..1200 {
        let t = f64::from(tick) / 120.0;
        let controls = Controls {
            elevator: c.elevator + 0.05 * (0.5 * t).sin(),
            aileron: c.aileron + 0.1 * (0.7 * t).sin(),
            rudder: c.rudder + 0.1 * (0.3 * t).sin(),
            throttle: (c.throttle + 0.1 * (0.2 * t).sin()).clamp(0.0, 1.0),
            ..c
        };
        gw.set_controls(controls).unwrap();
        g.set_controls(controls).unwrap();
        legacy.set_controls(controls).unwrap();

        let s_gw = gw.step().unwrap();
        let s_g = g.step().unwrap();
        let s_l = legacy.step().unwrap();
        assert!(!s_gw.paused && !s_g.paused && !s_l.paused, "tick {tick}");
        assert!(!gw.state.contact_mode && !gw.state.crashed, "tick {tick}");

        // 1) Body state & systems match both trainer_m7_ground() and legacy to the bit.
        assert_eq!(state_bits(&gw.state), state_bits(&g.state), "tick {tick}: state vs ground");
        assert_eq!(state_bits(&gw.state), state_bits(&legacy.state), "tick {tick}: state vs legacy");
        assert_eq!(
            gw.state.flight_model.as_ref().unwrap().ground,
            g.state.flight_model.as_ref().unwrap().ground,
            "tick {tick}: ground memory"
        );

        // 2) SensorFrame matches both trainer_m7_ground() and legacy to the bit.
        assert_eq!(sensor_bits(&s_gw.sensors), sensor_bits(&s_g.sensors), "tick {tick}: sensors vs ground");
        assert_eq!(sensor_bits(&s_gw.sensors), sensor_bits(&s_l.sensors), "tick {tick}: sensors vs legacy");

        // 3) FlightModelFrame apart from wind and model_id matches trainer_m7_ground() to the bit.
        let fm_gw = s_gw.flight_model.as_ref().expect("gw flight_model frame");
        let fm_g = s_g.flight_model.as_ref().expect("g flight_model frame");
        assert_eq!(fm_gw.model_id, GROUND_WIND_MODEL_ID);
        assert_eq!(
            ground_frame_bits(fm_gw.ground.as_ref().unwrap()),
            ground_frame_bits(fm_g.ground.as_ref().unwrap()),
            "tick {tick}: ground frame"
        );
        let wf = fm_gw.wind.expect("wind frame");
        assert_eq!(wf.linear_gust_body_mps.map(f64::to_bits), [0.0f64.to_bits(); 3], "tick {tick}");
        assert_eq!(wf.rotary_gust_body_rad_s.map(f64::to_bits), [0.0f64.to_bits(); 3], "tick {tick}");
        assert_eq!(wf.ridge_updraft_mps.to_bits(), 0.0f64.to_bits(), "tick {tick}");
        assert_eq!(wf.thermal_updraft_mps.to_bits(), 0.0f64.to_bits(), "tick {tick}");
    }
}
