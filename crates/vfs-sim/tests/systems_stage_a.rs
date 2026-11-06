//! Independent behavioral and exact-bit gates for the opt-in Stage A installation.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use vfs_core::{math::DEG, systems::*, types::*};
use vfs_sim::{
    aircraft::{trainer, trainer_with_systems},
    dynamics::{PHYSICS_DT, advance, pack},
    engine::{ReplayProgress, SimulationEngine},
    recording::{Recording, SYSTEMS_PHYSICS_MODEL_ID},
    systems,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state, create_state_with_systems},
};

fn environment() -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: standard_weather(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    }
}
fn initial(ground: bool) -> InitialCondition {
    InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: if ground { 1.35 } else { 1000.0 },
        airspeed: if ground { 0.0 } else { 50.0 },
        ..Default::default()
    }
}
fn engine(cold: bool) -> SimulationEngine {
    let a = trainer_with_systems();
    let env = environment();
    let (s, mut c) = create_state_with_systems(
        &a,
        &env,
        &initial(cold),
        0.0,
        if cold { SystemsInitialCondition::ColdAndDark } else { SystemsInitialCondition::Running },
    )
    .unwrap();
    c.throttle = if cold { 0.0 } else { 0.7 };
    c.brake_left = 1.0;
    c.brake_right = 1.0;
    let mut e = SimulationEngine::from_state(env, s, c, a).unwrap();
    e.paused = false;
    e
}
fn command(e: &mut SimulationEngine, f: impl FnOnce(&mut SystemsControls)) {
    let mut c = e.controls;
    let mut systems = c.systems.unwrap();
    f(&mut systems);
    c.systems = Some(systems);
    e.set_controls(c).unwrap();
}
fn ticks(e: &mut SimulationEngine, n: usize) {
    for _ in 0..n {
        e.step().unwrap();
        assert!(!e.state.crashed);
    }
}
fn bits(s: &SimulationState) -> Vec<u64> {
    pack(s).iter().chain([s.time].iter()).map(|v| v.to_bits()).collect()
}
fn start(e: &mut SimulationEngine) {
    e.controls.throttle = 0.15;
    command(e, |c| {
        c.engine.mixture = 1.0;
        c.engine.magnetos = MagnetoPosition::Start;
        c.fuel.shutoff = false;
        c.electrical.master_battery = true;
        c.electrical.master_alternator = true;
    });
}

#[test]
fn running_and_cold_spawn_have_explicit_complete_memory() {
    let a = trainer_with_systems();
    systems::checked_definition(&a).unwrap();
    let env = environment();
    let p = initial(false);
    let legacy = create_state(&trainer(), &env, &p, 0.04).unwrap();
    let running = create_state(&a, &env, &p, 0.04).unwrap();
    assert_eq!(bits(&running), bits(&legacy));
    let s = running.systems.as_ref().unwrap();
    assert!(s.engine.combusting);
    assert!(s.electrical.alternator_online);
    let mut e = SimulationEngine::new_with_systems(
        env.clone(),
        &initial(true),
        a.clone(),
        SystemsInitialCondition::ColdAndDark,
    )
    .unwrap();
    assert_eq!(e.state.rpm, 0.0);
    let s = e.state.systems.as_ref().unwrap();
    assert!(!s.engine.combusting);
    assert_eq!(s.engine.oil_pressure_pa, 0.0);
    assert_eq!(s.electrical.main_bus_v, 0.0);
    let c = e.controls.systems.unwrap();
    assert_eq!(c.engine.magnetos, MagnetoPosition::Off);
    assert!(c.fuel.shutoff);
    let before = e.state.clone();
    for _ in 0..10 {
        assert!(e.snapshot().unwrap().systems.is_some());
        e.step().unwrap();
    }
    assert_eq!(e.state, before, "paused elapsed memory stays fixed");
    let normal = SimulationEngine::new(env, &p, a).unwrap();
    assert!(normal.state.systems.as_ref().unwrap().engine.combusting);
}

#[test]
fn nominal_systems_match_every_legacy_flight_and_sensor_bit() {
    let env = environment();
    let legacy = trainer();
    let a = trainer_with_systems();
    let mut plain = create_state(&legacy, &env, &initial(false), 0.04).unwrap();
    let mut sys = plain.clone();
    let mut c = Controls { throttle: 0.7, ..neutral_controls() };
    let mut sc = c;
    systems::initialize(&mut sys, &mut sc, &a, &env, Default::default()).unwrap();
    for i in 0..1200 {
        if i == 300 {
            c.throttle = 0.5;
            sc.throttle = 0.5;
        }
        if i == 600 {
            c.elevator = 0.02;
            sc.elevator = 0.02;
        }
        if i == 900 {
            c.throttle = 0.8;
            sc.throttle = 0.8;
        }
        plain = advance(&plain, &c, &env, &legacy, PHYSICS_DT).unwrap();
        sys = advance(&sys, &sc, &env, &a, PHYSICS_DT).unwrap();
        assert_eq!(bits(&sys), bits(&plain), "packed state at tick{i}");
        let x = vfs_sim::sensors::read_sensors(&plain, &c, &env, &legacy).unwrap();
        let y = vfs_sim::sensors::read_sensors(&sys, &sc, &env, &a).unwrap();
        assert_eq!(
            serde_json::to_vec(&x).unwrap(),
            serde_json::to_vec(&y).unwrap(),
            "raw sensors at tick{i}"
        );
    }
}

#[test]
fn cold_start_release_and_master_off_keep_magnetos_independent() {
    let mut e = engine(true);
    start(&mut e);
    ticks(&mut e, 600);
    assert!(e.state.rpm > 600.0, "rpm {}", e.state.rpm);
    assert!(e.snapshot().unwrap().systems.unwrap().engine.combusting);
    command(&mut e, |c| c.engine.magnetos = MagnetoPosition::Both);
    ticks(&mut e, 120);
    assert!(!e.snapshot().unwrap().systems.unwrap().engine.starter_engaged);
    let fuel = e.state.fuel;
    command(&mut e, |c| {
        c.electrical.master_battery = false;
        c.electrical.master_alternator = false;
    });
    ticks(&mut e, 120);
    let frame = e.snapshot().unwrap().systems.unwrap();
    assert!(frame.engine.combusting);
    assert_eq!(frame.electrical.main_bus_v, 0.0);
    assert!(e.state.fuel < fuel);
    command(&mut e, |c| c.engine.magnetos = MagnetoPosition::Off);
    ticks(&mut e, 1);
    let frame = e.snapshot().unwrap().systems.unwrap();
    assert!(!frame.engine.combusting);
    assert_eq!(frame.engine.fuel_flow_kg_s, 0.0);
}

#[test]
fn start_requires_mixture_ignition_fuel_and_loaded_voltage() {
    for fault in 0..8 {
        let mut e = engine(true);
        start(&mut e);
        match fault {
            0 => command(&mut e, |c| c.engine.mixture = 0.0),
            1 => command(&mut e, |c| c.engine.magnetos = MagnetoPosition::Off),
            2 => command(&mut e, |c| c.fuel.shutoff = true),
            3 => command(&mut e, |c| c.fuel.selector = 3),
            4 => command(&mut e, |c| c.electrical.master_battery = false),
            5..=7 => {
                let mut s = e.state.clone();
                let memory = s.systems.as_mut().unwrap();
                if fault == 5 {
                    memory.electrical.battery_charge_c = 0.0;
                }
                if fault == 6 {
                    memory.faults.starter_failed = true;
                }
                if fault == 7 {
                    memory.faults.left_magneto_failed = true;
                }
                e.reset(s, e.controls).unwrap();
                e.paused = false;
            }
            _ => unreachable!(),
        }
        ticks(&mut e, 360);
        assert!(!e.snapshot().unwrap().systems.unwrap().engine.combusting, "case{fault}");
        assert_eq!(e.state.fuel, 144.0);
    }
    let mut e = engine(true);
    e.aircraft.systems.as_mut().unwrap().electrical.battery.internal_resistance_ohm = 1.0;
    start(&mut e);
    ticks(&mut e, 60);
    assert_eq!(e.state.rpm, 0.0, "loaded voltage cannot crank");
    assert!(!e.snapshot().unwrap().systems.unwrap().engine.starter_engaged);
}

#[test]
fn single_magnetos_drop_power_and_faults_do_not_ground_the_other_mag() {
    let mut e = engine(false);
    let force = |e: &SimulationEngine| {
        vfs_sim::aerodynamics::evaluate_forces(&e.state, &e.controls, &e.environment, &e.aircraft).unwrap()
    };
    let both = force(&e);
    command(&mut e, |c| c.engine.magnetos = MagnetoPosition::Left);
    let left = force(&e);
    command(&mut e, |c| c.engine.magnetos = MagnetoPosition::Right);
    let right = force(&e);
    assert!(both.rpm_derivative > right.rpm_derivative && right.rpm_derivative > left.rpm_derivative);
    let mut s = e.state.clone();
    s.systems.as_mut().unwrap().faults.left_magneto_failed = true;
    command(&mut e, |c| c.engine.magnetos = MagnetoPosition::Both);
    e.reset(s, e.controls).unwrap();
    assert_eq!(force(&e).rpm_derivative.to_bits(), right.rpm_derivative.to_bits());
}

/// Steady exhaust gas temperature in °F after `seconds` at `throttle` and `mixture`.
fn steady_egt_f(e: &mut SimulationEngine, throttle: f64, mixture: f64, seconds: usize) -> f64 {
    e.controls.throttle = throttle;
    command(e, |c| c.engine.mixture = mixture);
    ticks(e, seconds * 120);
    (e.snapshot().unwrap().systems.unwrap().engine.egt_k - 273.15) * 1.8 + 32.0
}

#[test]
fn egt_reads_like_a_piston_engine_from_idle_to_full_power() {
    // Closed-throttle idle on the ground, full rich.
    let mut e = engine(true);
    start(&mut e);
    ticks(&mut e, 600);
    command(&mut e, |c| c.engine.magnetos = MagnetoPosition::Both);
    let idle = steady_egt_f(&mut e, 0.0, 1.0, 20);
    assert!((700.0..900.0).contains(&idle), "idle {idle:.0} °F");

    // In flight, full rich: up steeply off idle, flattening towards full power, and on the
    // panel gauge's 1100 to 1600 °F scale from low cruise power up.
    let mut e = engine(false);
    // Falling readings get longer to settle: EGT cools with an 8 s lag and heats with a 2 s one.
    let low = steady_egt_f(&mut e, 0.45, 1.0, 40);
    let cruise = steady_egt_f(&mut e, 0.65, 1.0, 15);
    let full = steady_egt_f(&mut e, 1.0, 1.0, 15);
    assert!((1100.0..1250.0).contains(&low), "45% throttle {low:.0} °F");
    assert!((1180.0..1320.0).contains(&cruise), "65% throttle {cruise:.0} °F");
    assert!((1250.0..1400.0).contains(&full), "full throttle {full:.0} °F");
    let (rising, flattening) = ((cruise - low) / 0.2, (full - cruise) / 0.35);
    assert!(
        rising > flattening,
        "per unit throttle {rising:.0} then {flattening:.0} °F: {low:.0}, {cruise:.0}, {full:.0}"
    );

    // Leaning to best power raises it by about 100 °F; airspeed does not cool the probe.
    let rich = steady_egt_f(&mut e, 0.65, 1.0, 40);
    let lean = steady_egt_f(&mut e, 0.65, 0.75, 15);
    assert!((80.0..130.0).contains(&(lean - rich)), "leaned {lean:.0} vs rich {rich:.0} °F");
    assert!(lean < 1600.0);
}

#[test]
fn mixture_changes_burn_and_egt_but_cutoff_stops_actual_fuel_flow() {
    let mut rich = engine(false);
    let mut lean = engine(false);
    command(&mut lean, |c| c.engine.mixture = 0.75);
    ticks(&mut rich, 120);
    ticks(&mut lean, 120);
    let r = rich.snapshot().unwrap().systems.unwrap();
    let l = lean.snapshot().unwrap().systems.unwrap();
    assert!(l.engine.egt_k > r.engine.egt_k);
    assert!(l.engine.fuel_flow_kg_s < r.engine.fuel_flow_kg_s);
    assert!(lean.state.fuel > rich.state.fuel);
    command(&mut lean, |c| c.engine.mixture = 0.0);
    let fuel = lean.state.fuel;
    ticks(&mut lean, 10);
    assert_eq!(lean.state.fuel.to_bits(), fuel.to_bits());
    assert_eq!(lean.snapshot().unwrap().systems.unwrap().engine.fuel_flow_kg_s, 0.0);
}

#[test]
fn fuel_selection_conserves_mass_and_cannot_drain_an_unselected_tank() {
    for selector in 0..3 {
        let mut e = engine(false);
        command(&mut e, |c| c.fuel.selector = selector);
        let before = systems::tank_masses(&e.state, e.aircraft.systems.as_ref().unwrap()).unwrap();
        ticks(&mut e, 120);
        let frame = e.snapshot().unwrap().systems.unwrap();
        let tanks = &frame.fuel.tanks;
        assert_eq!((tanks[0].quantity_kg + tanks[1].quantity_kg).to_bits(), e.state.fuel.to_bits());
        assert!(tanks[0].quantity_kg >= 0.0 && tanks[1].quantity_kg >= 0.0);
        if selector == 1 {
            assert!((tanks[1].quantity_kg - before[1]).abs() < 1e-12);
            assert!(tanks[0].quantity_kg < before[0]);
        }
        if selector == 2 {
            assert_eq!(tanks[0].quantity_kg, before[0]);
            assert!(tanks[1].quantity_kg < before[1]);
        }
    }
    let mut e = engine(false);
    let mut s = e.state.clone();
    s.fuel = 72.0;
    s.systems.as_mut().unwrap().fuel.tank_masses_kg[0] = 0.0;
    command(&mut e, |c| c.fuel.selector = 1);
    e.reset(s, e.controls).unwrap();
    e.paused = false;
    ticks(&mut e, 10);
    assert_eq!(e.state.fuel, 72.0);
    assert!(e.snapshot().unwrap().systems.unwrap().fuel.starved);
    command(&mut e, |c| {
        c.fuel.selector = 2;
        c.engine.magnetos = MagnetoPosition::Start;
    });
    // Windmilling restarts use the same catch dwell; high RPM does not engage a starter gear.
    ticks(&mut e, 120);
    assert!(
        e.snapshot().unwrap().systems.unwrap().engine.combusting,
        "windmilling restart after restoring selected fuel"
    );
}

#[test]
fn selected_tank_exhaustion_stops_at_zero_and_state_replacement_rejects_bad_implicit_tank() {
    for selected in 1..=2 {
        let mut e = engine(false);
        let mut s = e.state.clone();
        s.fuel = 1.0 + 1e-6;
        s.systems.as_mut().unwrap().fuel.tank_masses_kg[0] = if selected == 1 { 1e-6 } else { 1.0 };
        command(&mut e, |c| c.fuel.selector = selected);
        e.reset(s, e.controls).unwrap();
        e.paused = false;
        ticks(&mut e, 20);
        let masses = systems::tank_masses(&e.state, e.aircraft.systems.as_ref().unwrap()).unwrap();
        assert!(masses.iter().all(|v| *v >= 0.0));
        assert!((e.state.fuel - 1.0).abs() < 1e-12);
        assert!(e.snapshot().unwrap().systems.unwrap().fuel.starved);
    }
    let mut e = engine(false);
    let original = e.state.clone();
    for invalid in [-1.0, 73.0, f64::NAN, f64::INFINITY] {
        let mut s = original.clone();
        s.fuel = 72.0;
        s.systems.as_mut().unwrap().fuel.tank_masses_kg[0] = invalid;
        assert!(e.reset(s, e.controls).is_err());
        assert_eq!(e.state, original);
    }
    for total in [71.0, 72.0_f64.next_down()] {
        let mut s = original.clone();
        s.fuel = total; // Reject even a one-ulp negative derived tank on external replacement.
        s.systems.as_mut().unwrap().fuel.tank_masses_kg[0] = 72.0;
        assert!(e.reset(s, e.controls).is_err());
    }
    let mut s = original.clone();
    s.systems.as_mut().unwrap().fuel.tank_masses_kg[0] = 0.0; // implicit last over capacity
    assert!(e.reset(s, e.controls).is_err());
    assert_eq!(e.state, original);
}

#[test]
fn pump_supply_pressure_and_engine_pump_fault_are_deterministic() {
    let mut e = engine(true);
    let mut a = e.aircraft.clone();
    a.systems.as_mut().unwrap().fuel.gravity_pressure_pa = 0.0;
    // The pump's voltage/pressure curve is independent of the alternator's excitation threshold.
    a.systems.as_mut().unwrap().electrical.alternator.minimum_field_voltage_v = 23.99;
    let (mut s, mut c) = create_state_with_systems(
        &a,
        &e.environment,
        &initial(true),
        0.0,
        SystemsInitialCondition::ColdAndDark,
    )
    .unwrap();
    s.systems.as_mut().unwrap().faults.engine_fuel_pump_failed = true;
    c.throttle = 0.15;
    e = SimulationEngine::from_state(e.environment, s, c, a).unwrap();
    e.paused = false;
    start(&mut e);
    command(&mut e, |c| c.electrical.master_alternator = false);
    ticks(&mut e, 300);
    assert!(!e.snapshot().unwrap().systems.unwrap().engine.combusting);
    command(&mut e, |c| c.fuel.auxiliary_pump = true);
    ticks(&mut e, 400);
    assert!(e.snapshot().unwrap().systems.unwrap().engine.combusting);
    command(&mut e, |c| c.fuel.auxiliary_pump = false);
    ticks(&mut e, 240);
    assert!(!e.snapshot().unwrap().systems.unwrap().engine.combusting);
}

#[test]
fn battery_load_sag_alternator_charge_and_main_bus_obey_current_balance() {
    let mut e = engine(false);
    let mut s = e.state.clone();
    s.systems.as_mut().unwrap().electrical.battery_charge_c = 60000.0;
    e.reset(s, e.controls).unwrap();
    e.paused = false;
    let f = e.snapshot().unwrap().systems.unwrap().electrical;
    assert!(f.alternator_online);
    assert!(f.battery_current_a > 0.0);
    assert!((f.alternator_current_a - f.load_current_a - f.battery_current_a).abs() < 1e-10);
    let charge = e.state.systems.as_ref().unwrap().electrical.battery_charge_c;
    ticks(&mut e, 1);
    let next = e.state.systems.as_ref().unwrap().electrical.battery_charge_c;
    let efficiency = e.aircraft.systems.as_ref().unwrap().electrical.battery.charge_efficiency;
    assert!((next - charge - f.battery_current_a * PHYSICS_DT * efficiency).abs() < 1e-9);
    command(&mut e, |c| {
        c.electrical.master_alternator = false;
        c.fuel.auxiliary_pump = true;
    });
    ticks(&mut e, 1); // snapshots expose controls from the last accepted tick
    let f = e.snapshot().unwrap().systems.unwrap().electrical;
    assert!(!f.alternator_online);
    assert!(f.battery_current_a < 0.0);
    assert!(f.main_bus_v < 24.0);
    assert!((f.load_current_a + f.battery_current_a).abs() < 1e-10);
    let q = e.state.systems.as_ref().unwrap().electrical.battery_charge_c;
    ticks(&mut e, 120);
    assert!(e.state.systems.as_ref().unwrap().electrical.battery_charge_c < q);
    command(&mut e, |c| c.electrical.master_alternator = true);
    ticks(&mut e, 1);
    command(&mut e, |c| c.electrical.master_battery = false);
    ticks(&mut e, 1);
    let f = e.snapshot().unwrap().systems.unwrap().electrical;
    assert!(f.alternator_online);
    assert_eq!(f.battery_current_a, 0.0);
    assert!(f.main_bus_v > 24.0);
}

#[test]
fn unsupported_groups_bad_definitions_and_commands_fail_before_publication() {
    let e = engine(false);
    for case in 0..9 {
        let mut a = e.aircraft.clone();
        let d = a.systems.as_mut().unwrap();
        match case {
            0 => d.model_id = "unknown".into(),
            1 => d.fuel.tanks.clear(),
            2 => d.fuel.selectors[0].tank_mask = 128,
            3 => d.engine.mixture.points[2].command = 0.0,
            4 => d.electrical.loads[1].slot = 0,
            5 => d.engine.starter.rated_voltage_v = f64::NAN,
            6 => d.fuel.tanks[1].initial_fraction = 0.1,
            7 => d.electrical.loads[0].consumer = ElectricalLoadKind::FlapMotor { power_w: 120.0 },
            8 => d.engine.mixture.points.last_mut().unwrap().power_factor = 0.99,
            _ => unreachable!(),
        }
        assert!(
            SimulationEngine::from_state(e.environment.clone(), e.state.clone(), e.controls, a).is_err(),
            "case{case}"
        );
    }
    let mut e = e;
    let old = e.controls;
    for case in 0..5 {
        let mut c = e.controls;
        let x = c.systems.as_mut().unwrap();
        match case {
            0 => x.engine.mixture = f64::NAN,
            1 => x.engine.carb_heat = 1.0,
            2 => x.fuel.selector = 99,
            3 => x.electrical.breakers_closed = 1 << 63,
            4 => x.lights.switches_on = 1 << 63,
            _ => unreachable!(),
        }
        assert!(e.set_controls(c).is_err());
        assert_eq!(e.controls, old);
    }
    let mut c = e.controls;
    c.systems.as_mut().unwrap().engine.mixture = -2.0;
    e.set_controls(c).unwrap();
    assert_eq!(e.controls.systems.unwrap().engine.mixture, 0.0);
    c.systems.as_mut().unwrap().engine.mixture = 2.0;
    e.set_controls(c).unwrap();
    assert_eq!(e.controls.systems.unwrap().engine.mixture, 1.0);
    let mut s = e.state.clone();
    s.systems.as_mut().unwrap().faults.alternator_failed = true;
    e.state = s;
    assert!(e.step().is_err());
    assert!(e.recording().is_err(), "fault changes require a new capture");
}

#[test]
fn systems_recording_v3_replays_full_memory_and_rejects_incompatible_headers_atomically() {
    let mut e = engine(true);
    start(&mut e);
    ticks(&mut e, 60);
    let q = e.state.systems.as_ref().unwrap().electrical.battery_charge_c;
    assert!(q < 126000.0); // checkpoint while cranking captures nontrivial memory
    e.reset(e.state.clone(), e.controls).unwrap();
    e.paused = false;
    for i in 0..600 {
        if i == 350 {
            command(&mut e, |c| c.engine.magnetos = MagnetoPosition::Both);
        }
        if i == 450 {
            command(&mut e, |c| c.engine.mixture = 0.75);
        }
        e.step().unwrap();
    }
    let record = e.recording().unwrap();
    assert_eq!(record.header.version, 3);
    assert_eq!(record.header.physics_model, SYSTEMS_PHYSICS_MODEL_ID);
    let bytes = record.to_bytes().unwrap();
    let decoded = Recording::from_bytes(&bytes, &e.aircraft).unwrap();
    assert_eq!(decoded, record);
    assert_eq!(decoded.to_bytes().unwrap(), bytes);
    for _ in 0..2 {
        let mut target = engine(true);
        let mut replay = target.begin_replay(decoded.clone()).unwrap();
        assert!(matches!(replay.advance(&mut target, 600).unwrap(), ReplayProgress::Complete(_)));
        assert_eq!(target.state, e.state);
        assert_eq!(bits(&target.state), bits(&e.state));
    }
    let mut target = engine(true);
    let old = target.state.clone();
    for version in [1, 2, 4] {
        let mut bad = record.clone();
        bad.header.version = version;
        assert!(target.begin_replay(bad).is_err());
        assert_eq!(target.state, old);
    }
    let mut bad = record.clone();
    bad.header.physics_model = "vectorfs-native-m1-rk4-bristle-v1".into();
    assert!(target.begin_replay(bad).is_err());
    assert_eq!(target.state, old);
    let mut bad = record.clone();
    bad.body.initial.fuel = 0.0; // Explicit masses remain valid; the derived last tank is negative.
    assert!(matches!(
        target.begin_replay(bad),
        Err(vfs_sim::SimError::InvalidInput("tank state including derived final mass"))
    ));
    assert_eq!(target.state, old);
    let mut wrong = e.aircraft.clone();
    wrong.systems.as_mut().unwrap().revision += 1;
    assert!(Recording::from_bytes(&bytes, &wrong).is_err());
}

#[test]
fn pre_recalibration_systems_models_are_rejected_before_replay_or_state_replacement() {
    const LINEAR_THERMAL_MODEL: &str = "vectorfs-native-m3-systems-v1";
    let mut source = engine(false);
    ticks(&mut source, 1);
    let record = source.recording().unwrap();
    assert_ne!(record.header.physics_model, LINEAR_THERMAL_MODEL);

    // An old header must be refused even when its definition/body digests otherwise match.
    let mut old_capture = record.clone();
    old_capture.header.physics_model = LINEAR_THERMAL_MODEL.into();
    let bytes = old_capture.to_bytes().unwrap();
    let error = Recording::from_bytes(&bytes, &source.aircraft).unwrap_err();
    assert!(error.to_string().contains("EGT thermal model changed"));
    assert!(matches!(
        error,
        vfs_sim::SimError::RecordingSystemsModelChanged { recorded, supported }
            if recorded == LINEAR_THERMAL_MODEL && supported == systems::MODEL_ID
    ));
    let mut target = engine(false);
    let mut pending = target.state.systems.as_ref().unwrap().faults;
    pending.vacuum_failed = true;
    target.queue_faults(pending).unwrap();
    let before = target.snapshot().unwrap();
    assert!(matches!(
        target.begin_replay(old_capture),
        Err(vfs_sim::SimError::RecordingSystemsModelChanged { .. })
    ));
    assert_eq!(target.snapshot().unwrap(), before);
    ticks(&mut target, 1);
    assert_eq!(target.state.systems.as_ref().unwrap().faults, pending, "failed replay keeps pending input");

    // Keeping the original aircraft JSON cannot make the new equation masquerade as the old one.
    let mut saved = source.aircraft.clone();
    let d = saved.systems.as_mut().unwrap();
    d.model_id = LINEAR_THERMAL_MODEL.into();
    d.engine.thermal.egt.idle_delta_k = 500.0;
    d.engine.thermal.egt.rated_delta_k = 800.0;
    d.engine.thermal.egt.airspeed_cooling_per_mps = 0.003;
    d.engine.thermal.egt.warm_k = 1050.0;
    assert!(matches!(
        systems::checked_definition(&saved),
        Err(vfs_sim::SimError::InvalidInput("unsupported systems physics model"))
    ));
    assert!(SimulationEngine::from_state(environment(), source.state, source.controls, saved).is_err());
}

#[derive(Debug)]
struct Waiting {
    surface: AnalyticTerrain,
    ready: AtomicBool,
}
impl TerrainSampler for Waiting {
    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
        self.surface.replay_identity(lat, lon)
    }
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let mut s = self.surface.sample(lat, lon);
        if !self.ready.load(Ordering::SeqCst) {
            s.quality = TerrainQuality::Parent;
        }
        s
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        self.ready.load(Ordering::SeqCst)
    }
    fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
        0.0
    }
}
#[test]
fn terrain_wait_and_failed_tick_never_advance_system_memory() {
    let mut e = engine(true);
    start(&mut e);
    let surface = Arc::new(Waiting {
        surface: AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0),
        ready: AtomicBool::new(false),
    });
    e.publish_terrain_snapshot(surface.clone());
    let old = e.state.clone();
    assert!(e.step().unwrap().paused);
    assert_eq!(e.state, old);
    e.paused = false;
    surface.ready.store(true, Ordering::SeqCst);
    assert!(e.step_with_dt(0.1).is_err());
    assert_eq!(e.state, old);
    ticks(&mut e, 1);
    assert_ne!(e.state.systems, old.systems);
}

#[test]
fn all_supported_tank_counts_keep_selected_and_derived_bounds() {
    for count in 1..=8 {
        for chosen in 0..count {
            let mut a = trainer_with_systems();
            let d = a.systems.as_mut().unwrap();
            let cap = 144.0 / (count as f64);
            d.fuel.tanks = (0..count)
                .map(|i| FuelTankDefinition {
                    id: format!("tank-{i}"),
                    capacity_kg: cap,
                    initial_fraction: 1.0 / (count as f64),
                    low_quantity_kg: 1.0,
                })
                .collect();
            d.fuel.selectors = (0..count)
                .map(|i| FuelSelectorDefinition { id: format!("tank-{i}"), slot: i as u8, tank_mask: 1 << i })
                .collect();
            let env = environment();
            let (s, mut c) =
                create_state_with_systems(&a, &env, &initial(false), 0.04, Default::default()).unwrap();
            c.throttle = 0.7;
            c.systems.as_mut().unwrap().fuel.selector = chosen as u8;
            let mut e = SimulationEngine::from_state(env, s, c, a).unwrap();
            e.paused = false;
            ticks(&mut e, 120);
            let masses = systems::tank_masses(&e.state, e.aircraft.systems.as_ref().unwrap()).unwrap();
            assert_eq!(masses.len(), count);
            for (i, m) in masses.iter().enumerate() {
                assert!(*m >= 0.0 && *m <= cap, "count{count} chosen{chosen} tank{i} mass{m}");
                if i == chosen {
                    assert!(*m < cap);
                } else {
                    assert!((*m - cap).abs() < 1e-12);
                }
            }
            assert_eq!(e.state.systems.as_ref().unwrap().fuel.tank_masses_kg.len(), count - 1);
        }
    }
}

#[test]
fn battery_and_regulator_limits_do_not_create_charge_or_bootstrap_dead_sources() {
    for q in [0.0, 1e-9, 126000.0 - 1e-9, 126000.0] {
        let mut e = engine(false);
        let mut s = e.state.clone();
        let sys = s.systems.as_mut().unwrap();
        sys.electrical.battery_charge_c = q;
        sys.electrical.alternator_online = false;
        sys.electrical.main_bus_v = 0.0;
        e.reset(s, e.controls).unwrap();
        e.paused = false;
        ticks(&mut e, 20);
        let f = e.snapshot().unwrap().systems.unwrap().electrical;
        assert!((0.0..=126000.0).contains(&f.battery_charge_c));
        assert!((0.0..=60.0).contains(&f.alternator_current_a));
        if q == 0.0 {
            assert_eq!(f.battery_charge_c, 0.0);
            assert_eq!(f.main_bus_v, 0.0);
            assert!(!f.alternator_online);
        }
    }
    let mut e = engine(false);
    // Overload collapses the actual loaded field path, despite a healthy open-circuit battery.
    e.aircraft.systems.as_mut().unwrap().electrical.loads.push(ElectricalLoadDefinition {
        id: "overload".into(),
        slot: 63,
        bus: ElectricalBus::Main,
        circuit: None,
        consumer: ElectricalLoadKind::Constant { power_w: 100000.0 },
    });
    let mut s = e.state.clone();
    s.systems.as_mut().unwrap().electrical.alternator_online = false;
    e.reset(s, e.controls).unwrap();
    e.paused = false;
    ticks(&mut e, 1);
    let f = e.snapshot().unwrap().systems.unwrap().electrical;
    assert!(f.main_bus_v < 16.0);
    assert!(!f.alternator_online);
    // A failed source cannot charge, while magneto combustion continues on gravity/engine feed.
    let mut e = engine(false);
    let mut s = e.state.clone();
    s.systems.as_mut().unwrap().faults.alternator_failed = true;
    e.reset(s, e.controls).unwrap();
    e.paused = false;
    ticks(&mut e, 10);
    let f = e.snapshot().unwrap().systems.unwrap();
    assert!(!f.electrical.alternator_online);
    assert!(f.engine.combusting);
    assert!(f.electrical.battery_current_a < 0.0);
}

#[test]
fn generated_full_and_near_empty_partitions_work_without_relaxing_imported_bounds() {
    for count in 1..=8 {
        let mut a = trainer_with_systems();
        let d = a.systems.as_mut().unwrap();
        let cap = 144.0 / (count as f64);
        d.fuel.tanks = (0..count)
            .map(|i| FuelTankDefinition {
                id: format!("tank{i}"),
                capacity_kg: cap,
                initial_fraction: 1.0 / (count as f64),
                low_quantity_kg: 0.0,
            })
            .collect();
        d.fuel.selectors = vec![FuelSelectorDefinition {
            id: "all".into(),
            slot: 0,
            tank_mask: ((1u16 << count) - 1) as u8,
        }];
        for fuel in [0.0, 1e-12, 1e-8, 1e-5, 0.1, 144.0] {
            let env = environment();
            let mut p = initial(false);
            p.fuel = Some(fuel);
            let (mut s, mut c) = create_state_with_systems(&a, &env, &p, 0.04, Default::default()).unwrap();
            assert_eq!(s.fuel.to_bits(), fuel.to_bits(), "initial total must not be reconciled");
            c.throttle = 0.7;
            for _ in 0..100 {
                s = advance(&s, &c, &env, &a, PHYSICS_DT).unwrap();
                let masses = systems::tank_masses(&s, a.systems.as_ref().unwrap()).unwrap();
                assert!(masses.iter().all(|m| *m >= 0.0 && *m <= cap), "count{count} fuel{fuel}: {masses:?}");
            }
            if fuel <= 1e-5 {
                assert_eq!(s.fuel, 0.0, "all selected usable fuel exhausts, count{count}");
            }
        }
    }
}

#[test]
fn cold_start_then_closed_throttle_holds_warm_ground_idle_for_thirty_seconds() {
    let mut e = engine(true);
    start(&mut e);
    ticks(&mut e, 600);
    command(&mut e, |c| c.engine.magnetos = MagnetoPosition::Both);
    ticks(&mut e, 1800);
    assert!(e.state.rpm > 750.0, "run-up before idle: {}", e.state.rpm);

    // Resume the started aircraft with warm oil to exercise the normal warm-idle warning gate.
    let mut warm = e.state.clone();
    warm.systems.as_mut().unwrap().engine.oil_temperature_k =
        e.aircraft.systems.as_ref().unwrap().engine.thermal.oil.warm_k;
    let mut idle = e.controls;
    idle.throttle = 0.0;
    e.reset(warm, idle).unwrap();
    e.paused = false;
    let mut minimum = f64::INFINITY;
    let mut maximum: f64 = 0.0;
    let mut minimum_oil = f64::INFINITY;
    for tick in 0..4200 {
        let snapshot = e.step().unwrap();
        assert!(!snapshot.state.crashed);
        let frame = snapshot.systems.unwrap();
        assert!(frame.engine.combusting, "closed-throttle flameout at tick {tick}");
        assert!(!frame.engine.starter_engaged);
        if tick >= 600 {
            // Let the initial 0.15-throttle run-up settle toward idle.
            minimum = minimum.min(frame.engine.rpm);
            maximum = maximum.max(frame.engine.rpm);
            minimum_oil = minimum_oil.min(frame.engine.oil_pressure_pa);
            assert!(
                (550.0..=750.0).contains(&frame.engine.rpm),
                "idle RPM {} at tick {tick}",
                frame.engine.rpm
            );
            assert!(
                !frame.annunciators.low_oil_pressure,
                "warm idle oil {} at tick {tick}",
                frame.engine.oil_pressure_pa
            );
        }
    }
    let warning = e.aircraft.systems.as_ref().unwrap().engine.warnings.low_oil_pressure_pa;
    assert!(minimum_oil > warning);
    println!(
        "35 s closed-throttle idle (30 s after settling): RPM {minimum:.3}..{maximum:.3}, minimum warm oil {minimum_oil:.3} Pa (warning {warning:.0} Pa)"
    );
}

#[test]
fn stopped_engine_map_returns_to_field_pressure_and_zero_shaft_oil_decays_to_zero() {
    let mut e = engine(true);
    let field = vfs_sim::atmosphere::isa_with_qnh(
        initial(true).altitude_msl,
        e.environment.weather.temperature_delta,
        e.environment.weather.qnh,
    )
    .pressure;
    let mut stopped = e.state.clone();
    stopped.rpm = 8.0; // The old <1-RPM gate left a nearly stopped engine reading idle MAP.
    let memory = stopped.systems.as_mut().unwrap();
    memory.engine.manifold_pressure_pa = field * 0.3;
    memory.engine.oil_temperature_k = 360.0;
    memory.engine.oil_pressure_pa = 400000.0;
    e.reset(stopped, e.controls).unwrap();
    e.paused = false;
    ticks(&mut e, 240);
    let snapshot = e.snapshot().unwrap();
    let frame = snapshot.systems.unwrap();
    let field = vfs_sim::atmosphere::isa_with_qnh(
        snapshot.sensors.msl,
        e.environment.weather.temperature_delta,
        e.environment.weather.qnh,
    )
    .pressure;
    assert!(!frame.engine.combusting);
    assert!(frame.engine.rpm > 1.0 && frame.engine.rpm < 180.0);
    assert!(
        (frame.engine.manifold_pressure_pa - field).abs() < 10.0,
        "stopped MAP {} Pa versus field {field} Pa",
        frame.engine.manifold_pressure_pa
    );
    println!(
        "stopped MAP at {:.3} RPM: {:.3} Pa, field {:.3} Pa",
        frame.engine.rpm, frame.engine.manifold_pressure_pa, field
    );

    let mut stationary = e.state.clone();
    stationary.rpm = 0.0;
    e.reset(stationary, e.controls).unwrap();
    e.paused = false;
    ticks(&mut e, 1200);
    let frame = e.snapshot().unwrap().systems.unwrap();
    assert_eq!(frame.engine.rpm, 0.0);
    assert!(frame.engine.oil_pressure_pa < 1.0);
    assert!(frame.annunciators.low_oil_pressure);
    println!("zero-shaft oil after decay: {:.6} Pa", frame.engine.oil_pressure_pa);
}
