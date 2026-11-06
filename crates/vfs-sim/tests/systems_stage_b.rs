//! Observable Stage B behavior, including power loss, protection, atomic failure and replay.
use std::sync::Arc;
use vfs_core::{math::DEG, systems::*, types::*};
use vfs_sim::{
    aircraft::trainer_with_systems,
    dynamics::{PHYSICS_DT, advance, pack},
    engine::{ReplayProgress, SimulationEngine},
    recording::Recording,
    systems,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state_with_systems},
};
fn engine(cold: bool) -> SimulationEngine {
    let a = trainer_with_systems();
    let env = EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: standard_weather(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    };
    let initial = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: if cold { 1.35 } else { 1000.0 },
        airspeed: if cold { 0.0 } else { 50.0 },
        ..Default::default()
    };
    let (s, mut c) = create_state_with_systems(
        &a,
        &env,
        &initial,
        0.04,
        if cold { SystemsInitialCondition::ColdAndDark } else { SystemsInitialCondition::Running },
    )
    .unwrap();
    c.brake_left = 1.0;
    c.brake_right = 1.0;
    let mut e = SimulationEngine::from_state(env, s, c, a).unwrap();
    e.paused = false;
    e
}
fn command(e: &mut SimulationEngine, f: impl FnOnce(&mut SystemsControls)) {
    let mut c = e.controls;
    f(c.systems.as_mut().unwrap());
    e.set_controls(c).unwrap();
}
fn ticks(e: &mut SimulationEngine, n: usize) {
    for _ in 0..n {
        e.step().unwrap();
        assert!(!e.state.crashed);
    }
}
fn frame(e: &SimulationEngine) -> SystemsFrame {
    e.snapshot().unwrap().systems.unwrap()
}
fn circuit(e: &SimulationEngine, slot: u8) -> CircuitState {
    *e.state.systems.as_ref().unwrap().electrical.circuits.iter().find(|v| v.slot == slot).unwrap()
}
fn battery_on(e: &mut SimulationEngine) {
    command(e, |c| c.electrical.master_battery = true);
    ticks(e, 1);
}
fn reset(e: &mut SimulationEngine, s: SimulationState) {
    e.reset(s, e.controls).unwrap();
    e.paused = false;
}

#[test]
fn installed_map_matches_cockpit_ids_and_both_spawn_presets() {
    let e = engine(false);
    let d = e.aircraft.systems.as_ref().unwrap();
    let ids: Vec<_> = d.electrical.circuits.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "alt_field",
            "warn_annun",
            "fuel_pump",
            "beacon_strobe",
            "ldg_light",
            "nav_lights",
            "inst_lights",
            "pitot_heat",
            "flaps",
            "turn_coord",
            "avionics",
            "nav_com1",
            "xpdr",
            "autopilot"
        ]
    );
    for (slot, c) in d.electrical.circuits.iter().enumerate() {
        assert_eq!(usize::from(c.slot), slot);
        assert_eq!(c.parent, (slot > 10).then_some(10));
    }
    let f = frame(&e);
    let power = f.electrical.circuits.unwrap();
    assert_eq!(power.commanded_closed, 0x3fff);
    assert_eq!(power.tripped, 0);
    assert!(
        power.flap_motor_powered
            && power.autopilot_powered
            && power.turn_coordinator_powered
            && power.annunciators_powered
    );
    assert!(f.electrical.avionics_bus_v.unwrap() > 24.0);
    assert!(f.vacuum.is_some() && f.pitot_static.is_some());
    let cold = engine(true);
    let f = frame(&cold);
    assert!(f.controls.parking_brake);
    assert_eq!(f.electrical.main_bus_v, 0.0);
    assert_eq!(f.electrical.circuits.unwrap().commanded_closed, 0x3fff);
    assert_eq!(f.electrical.circuits.unwrap().powered, 0);
    assert_eq!(f.lighting.unwrap().effective_dimmers, [0.0; 4]);
}

#[test]
fn avionics_feed_and_master_isolate_children_without_stopping_main_bus() {
    for gate in 0..3 {
        let mut e = engine(false);
        command(&mut e, |c| match gate {
            0 => c.electrical.avionics_master = false,
            1 => c.electrical.breakers_closed &= !(1 << 10),
            _ => c.electrical.breakers_closed &= !(1 << 11),
        });
        ticks(&mut e, 1);
        let f = frame(&e);
        let p = f.electrical.circuits.unwrap();
        assert!(f.electrical.main_bus_v > 24.0 && p.turn_coordinator_powered && p.flap_motor_powered);
        assert_eq!(p.powered & (1 << 11), 0);
        if gate < 2 {
            assert_eq!(f.electrical.avionics_bus_v, Some(0.0));
            assert_eq!(p.powered & 0x3c00, 0);
            assert!(!p.autopilot_powered);
        } else {
            assert!(f.electrical.avionics_bus_v.unwrap() > 24.0);
            assert!(p.autopilot_powered && p.powered & (1 << 12) != 0);
        }
    }
}

#[test]
fn lighting_reports_actual_power_and_voltage_scaled_dimmers() {
    let mut e = engine(true);
    battery_on(&mut e);
    command(&mut e, |c| {
        c.lights.switches_on = 31;
        c.lights.dimmers = [1.0, 0.5, 0.75, 0.25];
    });
    ticks(&mut e, 1);
    let f = frame(&e);
    let lights = f.lighting.unwrap();
    assert_eq!(lights.powered_switches, 31);
    for (actual, requested) in lights.effective_dimmers.into_iter().zip([1.0, 0.5, 0.75, 0.25]) {
        assert!((actual - requested * f.electrical.main_bus_v / 24.0).abs() < 1e-12);
    }
    command(&mut e, |c| {
        c.electrical.breakers_closed &= !((1 << 3) | (1 << 6));
    });
    ticks(&mut e, 1);
    let f = frame(&e);
    assert_eq!(f.controls.lights.switches_on, 31);
    assert_eq!(f.lighting.unwrap().powered_switches, 31 & !((1 << 0) | (1 << 4)));
    assert_eq!(f.lighting.unwrap().effective_dimmers, [0.0; 4]);
    command(&mut e, |c| c.electrical.master_battery = false);
    ticks(&mut e, 1);
    let f = frame(&e);
    assert_eq!(f.lighting.unwrap().powered_switches, 0);
}

#[test]
fn every_branch_gates_its_actual_consumer_and_conditions_survive_lamp_power_loss() {
    let mut e = engine(false);
    command(&mut e, |c| {
        c.electrical.pitot_heat = true;
        c.fuel.auxiliary_pump = true;
    });
    ticks(&mut e, 1);
    let on = frame(&e).electrical.circuits.unwrap().powered_loads;
    assert!(on & ((1 << 2) | (1 << 13)) == (1 << 2) | (1 << 13));
    command(&mut e, |c| c.electrical.breakers_closed &= !((1 << 1) | (1 << 2) | (1 << 7) | (1 << 9)));
    let mut s = e.state.clone();
    s.systems.as_mut().unwrap().engine.oil_pressure_pa = 0.0;
    reset(&mut e, s);
    ticks(&mut e, 1);
    let f = frame(&e);
    let p = f.electrical.circuits.unwrap();
    assert!(f.annunciators.low_oil_pressure);
    assert!(!p.annunciators_powered && !p.turn_coordinator_powered);
    assert_eq!(p.powered_loads & ((1 << 2) | (1 << 13)), 0);
    assert!(f.controls.fuel.auxiliary_pump && f.controls.electrical.pitot_heat);
}

#[test]
fn opening_field_breaker_stops_alternator_without_killing_ignition() {
    let mut e = engine(false);
    command(&mut e, |c| c.electrical.breakers_closed &= !1);
    ticks(&mut e, 1);
    let f = frame(&e);
    assert!(!f.electrical.alternator_online);
    assert_eq!(f.electrical.alternator_current_a, 0.0);
    assert!(f.electrical.battery_current_a < 0.0 && f.engine.combusting);
}

#[test]
fn flaps_hold_exact_angle_without_power_and_resume_from_requested_handle() {
    let mut e = engine(false);
    e.controls.flaps = 1.0;
    ticks(&mut e, 30);
    let deployed = e.state.surfaces[3];
    assert!(deployed > 0.0);
    command(&mut e, |c| c.electrical.breakers_closed &= !(1 << 8));
    ticks(&mut e, 120);
    assert_eq!(e.state.surfaces[3].to_bits(), deployed.to_bits());
    assert_eq!(e.controls.flaps, 1.0);
    assert!(!frame(&e).electrical.circuits.unwrap().flap_motor_powered);
    command(&mut e, |c| c.electrical.breakers_closed |= 1 << 8);
    ticks(&mut e, 30);
    assert!(e.state.surfaces[3] > deployed);
    command(&mut e, |c| {
        c.electrical.master_battery = false;
        c.electrical.master_alternator = false;
    });
    let before = e.state.surfaces[3];
    e.controls.flaps = 0.0;
    ticks(&mut e, 30);
    assert_eq!(e.state.surfaces[3].to_bits(), before.to_bits());
    assert_eq!(e.controls.flaps, 0.0);
}

#[test]
fn autopilot_disconnects_before_guidance_on_breaker_master_and_brownout() {
    for gate in 0..4 {
        let mut e = engine(false);
        e.ap.enabled = true;
        e.ap.heading_hold = true;
        e.ap.heading = 90.0;
        ticks(&mut e, 1);
        assert!(e.ap.enabled);
        match gate {
            0 => command(&mut e, |c| c.electrical.breakers_closed &= !(1 << 13)),
            1 => command(&mut e, |c| c.electrical.avionics_master = false),
            2 => command(&mut e, |c| c.electrical.breakers_closed &= !(1 << 10)),
            _ => {
                command(&mut e, |c| c.electrical.master_alternator = false);
                e.aircraft.systems.as_mut().unwrap().electrical.battery.internal_resistance_ohm = 3.0;
            }
        }
        let snap = e.step().unwrap();
        assert!(!snap.autopilot.enabled, "gate{gate}");
        assert_eq!(snap.controls.aileron.to_bits(), e.controls.aileron.to_bits(), "no AP output on loss");
        ticks(&mut e, 1);
        assert!(!e.ap.enabled, "no spontaneous reengagement");
    }
}

#[test]
fn parking_is_exactly_both_pedals_and_releases_without_rewriting_pedals() {
    let mut e = engine(true);
    let mut s = e.state.clone();
    s.wheels = [10.0, 10.0, 10.0];
    let mut parked = e.controls;
    parked.brake_left = 0.2;
    parked.brake_right = 0.0;
    let mut pedals = parked;
    pedals.systems.as_mut().unwrap().parking_brake = false;
    pedals.brake_left = 1.0;
    pedals.brake_right = 1.0;
    let a = advance(&s, &parked, &e.environment, &e.aircraft, PHYSICS_DT).unwrap();
    let b = advance(&s, &pedals, &e.environment, &e.aircraft, PHYSICS_DT).unwrap();
    assert_eq!(pack(&a).map(f64::to_bits), pack(&b).map(f64::to_bits));
    e.set_controls(parked).unwrap();
    command(&mut e, |c| c.parking_brake = false);
    assert_eq!(e.controls.brake_left, 0.2);
    assert_eq!(e.controls.brake_right, 0.0);
    let released = advance(&s, &e.controls, &e.environment, &e.aircraft, PHYSICS_DT).unwrap();
    assert_ne!(released.wheels[1].to_bits(), a.wheels[1].to_bits());
}

#[test]
fn overload_trips_latches_cools_and_requires_a_new_close_edge() {
    let mut e = engine(true);
    let spec = &mut e.aircraft.systems.as_mut().unwrap().electrical.circuits[5];
    spec.breaker_rating_a = 0.1;
    spec.trip_i2t_a2_s = 0.05;
    spec.cooling_time_s = 0.1;
    battery_on(&mut e);
    command(&mut e, |c| c.lights.switches_on = 1 << 3);
    for _ in 0..60 {
        ticks(&mut e, 1);
        if circuit(&e, 5).tripped {
            break;
        }
    }
    assert!(circuit(&e, 5).tripped);
    assert_eq!(frame(&e).lighting.unwrap().powered_switches, 0);
    command(&mut e, |c| {
        c.lights.switches_on = 0;
        c.electrical.breakers_closed &= !(1 << 5);
    });
    ticks(&mut e, 1);
    command(&mut e, |c| c.electrical.breakers_closed |= 1 << 5);
    ticks(&mut e, 1);
    assert!(circuit(&e, 5).tripped, "hot breaker rejects a close edge");
    ticks(&mut e, 120);
    assert!(circuit(&e, 5).tripped && circuit(&e, 5).heat_a2_s < 1e-4);
    // Holding CLOSED, including master cycling, never manufactures a close edge.
    command(&mut e, |c| c.electrical.master_battery = false);
    ticks(&mut e, 1);
    command(&mut e, |c| c.electrical.master_battery = true);
    ticks(&mut e, 1);
    assert!(circuit(&e, 5).tripped);
    command(&mut e, |c| c.electrical.breakers_closed &= !(1 << 5));
    ticks(&mut e, 1);
    command(&mut e, |c| c.electrical.breakers_closed |= 1 << 5);
    ticks(&mut e, 1);
    assert!(!circuit(&e, 5).tripped);
    assert_ne!(frame(&e).electrical.circuits.unwrap().powered & (1 << 5), 0);
}

#[test]
fn short_current_heats_parent_trips_and_cannot_be_reset_while_faulted() {
    let mut e = engine(false);
    let d = e.aircraft.systems.as_mut().unwrap();
    d.electrical.circuits[10].trip_i2t_a2_s = 0.1;
    d.electrical.circuits[11].trip_i2t_a2_s = 1e8;
    let mut s = e.state.clone();
    s.systems.as_mut().unwrap().faults.shorted_circuits = 1 << 11;
    reset(&mut e, s);
    ticks(&mut e, 1);
    assert!(circuit(&e, 10).tripped);
    assert!(circuit(&e, 11).heat_a2_s > 0.0);
    assert_eq!(frame(&e).electrical.avionics_bus_v, Some(0.0));
    // Independent direct faulted branch: cool it then try to close on the persistent short.
    let mut e = engine(true);
    e.aircraft.systems.as_mut().unwrap().electrical.circuits[5].cooling_time_s = 0.01;
    e.aircraft.systems.as_mut().unwrap().electrical.circuits[5].trip_i2t_a2_s = 1.0;
    let mut s = e.state.clone();
    s.systems.as_mut().unwrap().faults.shorted_circuits = 1 << 5;
    reset(&mut e, s);
    battery_on(&mut e);
    ticks(&mut e, 60);
    assert!(circuit(&e, 5).tripped);
    command(&mut e, |c| c.electrical.breakers_closed &= !(1 << 5));
    ticks(&mut e, 120);
    command(&mut e, |c| c.electrical.breakers_closed |= 1 << 5);
    ticks(&mut e, 1);
    assert!(circuit(&e, 5).tripped);
}

#[test]
fn protection_and_charge_memory_do_not_advance_on_reads_pauses_or_failed_ticks() {
    let mut e = engine(false);
    ticks(&mut e, 10);
    e.paused = true;
    let s = e.state.clone();
    for _ in 0..10 {
        e.snapshot().unwrap();
        e.step().unwrap();
    }
    assert_eq!(e.state, s);
    e.paused = false;
    e.controls.systems.as_mut().unwrap().lights.dimmers[0] = f64::NAN;
    assert!(e.step().is_err());
    assert_eq!(e.state, s);
}

#[test]
fn malformed_circuit_topology_commands_and_memory_are_rejected_atomically() {
    let mut e = engine(false);
    for case in 0..11 {
        let mut a = e.aircraft.clone();
        let d = a.systems.as_mut().unwrap();
        match case {
            0 => d.electrical.circuits[0].parent = Some(0),
            1 => {
                d.electrical.circuits[0].parent = Some(1);
                d.electrical.circuits[1].parent = Some(0);
            }
            2 => d.electrical.circuits[1].parent = Some(63),
            3 => d.electrical.circuits[1].slot = 0,
            4 => d.electrical.circuits[0].breaker_rating_a = f64::INFINITY,
            5 => d.electrical.circuits[0].reset_heat_fraction = 1.0,
            6 => d.electrical.loads[1].circuit = Some(63),
            7 => d.electrical.loads[1].bus = ElectricalBus::Avionics,
            8 => {
                d.electrical.loads[5].consumer = ElectricalLoadKind::LightSwitch { slot: 63, power_w: 100.0 }
            }
            9 => d.lighting.as_mut().unwrap().dimmers[0].index = 4,
            _ => d.electrical.circuits[0].parent = Some(10),
        }
        assert!(systems::checked_definition(&a).is_err(), "definition{case}");
    }
    let original = e.state.clone();
    for case in 0..5 {
        let mut s = e.state.clone();
        let sys = s.systems.as_mut().unwrap();
        match case {
            0 => {
                sys.electrical.circuits.pop();
            }
            1 => sys.electrical.circuits[0].slot = 63,
            2 => sys.electrical.circuits[0].heat_a2_s = -1.0,
            3 => sys.electrical.circuits[0].heat_a2_s = f64::NAN,
            _ => sys.faults.shorted_circuits = 1 << 63,
        }
        assert!(e.reset(s, e.controls).is_err(), "memory{case}");
        assert_eq!(e.state, original);
    }
    for case in 0..3 {
        let mut c = e.controls;
        match case {
            0 => c.systems.as_mut().unwrap().electrical.breakers_closed |= 1 << 63,
            1 => c.systems.as_mut().unwrap().lights.switches_on |= 1 << 63,
            _ => c.systems.as_mut().unwrap().lights.dimmers[0] = f64::NAN,
        }
        assert!(e.set_controls(c).is_err());
    }
}

#[test]
fn v3_replays_switches_breaker_heat_flap_hold_and_power_disconnect_exactly() {
    let mut e = engine(false);
    e.aircraft.systems.as_mut().unwrap().electrical.circuits[5].trip_i2t_a2_s = 0.1;
    e.aircraft.systems.as_mut().unwrap().electrical.circuits[5].breaker_rating_a = 0.1;
    let checkpoint = e.state.clone();
    reset(&mut e, checkpoint);
    e.ap.enabled = true;
    e.ap.heading_hold = true;
    e.ap.heading = 90.0;
    for tick in 0..240 {
        match tick {
            0 => {
                e.controls.flaps = 0.2;
                command(&mut e, |c| c.lights.switches_on = 31);
            }
            60 => command(&mut e, |c| c.electrical.breakers_closed &= !(1 << 8)),
            120 => command(&mut e, |c| c.electrical.breakers_closed &= !(1 << 10)),
            180 => command(&mut e, |c| {
                c.electrical.breakers_closed |= (1 << 8) | (1 << 10);
                c.lights.dimmers = [0.5; 4];
            }),
            _ => {}
        }
        e.step().unwrap();
    }
    let recording = e.recording().unwrap();
    assert_eq!(recording.header.version, 3);
    let bytes = recording.to_bytes().unwrap();
    let decoded = Recording::from_bytes(&bytes, &e.aircraft).unwrap();
    assert_eq!(decoded.to_bytes().unwrap(), bytes);
    let mut target = engine(false);
    target.aircraft = e.aircraft.clone();
    let mut replay = target.begin_replay(decoded).unwrap();
    assert!(matches!(replay.advance(&mut target, 240).unwrap(), ReplayProgress::Complete(_)));
    assert_eq!(target.state, e.state);
    assert_eq!(target.ap, e.ap);
    assert_eq!(frame(&target), frame(&e));
}

#[test]
fn powered_auxiliary_pump_is_removed_by_its_breaker_and_feed_starves() {
    let mut e = engine(false);
    let d = e.aircraft.systems.as_mut().unwrap();
    d.fuel.gravity_pressure_pa = 0.0;
    d.fuel.engine_pump_pressure_pa = 0.0;
    command(&mut e, |c| c.fuel.auxiliary_pump = true);
    ticks(&mut e, 120);
    assert!(frame(&e).engine.combusting);
    command(&mut e, |c| c.electrical.breakers_closed &= !(1 << 2));
    ticks(&mut e, 120);
    let f = frame(&e);
    assert!(!f.engine.combusting && f.fuel.starved && f.controls.fuel.auxiliary_pump);
    assert_eq!(f.engine.fuel_flow_kg_s, 0.0);
}

#[test]
fn loaded_sources_and_shorts_still_satisfy_kcl_and_bounded_charge() {
    for case in 0..4 {
        let mut e = engine(false);
        command(&mut e, |c| {
            c.lights.switches_on = 31;
            c.lights.dimmers = [1.0; 4];
            c.electrical.pitot_heat = true;
            c.electrical.master_alternator = case == 0;
            c.fuel.auxiliary_pump = true;
        });
        e.controls.flaps = 0.5;
        let mut s = e.state.clone();
        let sys = s.systems.as_mut().unwrap();
        sys.electrical.battery_charge_c = if case == 2 { 0.0 } else { 63000.0 };
        sys.electrical.alternator_online = case == 0;
        if case == 3 {
            sys.faults.shorted_circuits = 1 << 5;
        }
        reset(&mut e, s);
        ticks(&mut e, 1);
        let f = frame(&e).electrical;
        assert!((f.alternator_current_a - f.load_current_a - f.battery_current_a).abs() < 1e-9);
        assert!((0.0..=126000.0).contains(&f.battery_charge_c));
        assert!((0.0..=60.0).contains(&f.alternator_current_a));
        if case == 2 {
            assert_eq!(f.main_bus_v, 0.0);
        }
    }
}

#[test]
fn an_ap_breaker_tripping_inside_a_tick_disconnects_at_that_boundary_and_replays() {
    let mut e = engine(false);
    let spec = &mut e.aircraft.systems.as_mut().unwrap().electrical.circuits[13];
    spec.breaker_rating_a = 0.01;
    spec.trip_i2t_a2_s = 0.001;
    let checkpoint = e.state.clone();
    reset(&mut e, checkpoint);
    e.ap.enabled = true;
    e.ap.heading_hold = true;
    e.ap.heading = 90.0;
    let snap = e.step().unwrap();
    assert!(circuit(&e, 13).tripped);
    assert!(!snap.autopilot.enabled);
    let recording = e.recording().unwrap();
    let mut target = engine(false);
    target.aircraft = e.aircraft.clone();
    let mut replay = target.begin_replay(recording).unwrap();
    assert!(matches!(replay.advance(&mut target, 1).unwrap(), ReplayProgress::Complete(_)));
    assert_eq!(target.state, e.state);
    assert_eq!(target.ap, e.ap);
}

#[test]
fn deepest_legal_parent_chain_and_bit_63_work_and_remain_fail_closed() {
    let mut e = engine(false);
    let d = e.aircraft.systems.as_mut().unwrap();
    let template = d.electrical.circuits[0].clone();
    d.electrical.circuits = (0..64)
        .map(|slot| CircuitDefinition {
            id: format!("branch{slot}"),
            slot,
            parent: slot.checked_sub(1),
            ..template.clone()
        })
        .collect();
    d.electrical.loads.truncate(3);
    d.electrical.loads.push(ElectricalLoadDefinition {
        id: "deep_consumer".into(),
        slot: 63,
        bus: ElectricalBus::Main,
        circuit: Some(63),
        consumer: ElectricalLoadKind::Constant { power_w: 24.0 },
    });
    d.lighting = None;
    // The stripped load list has no pitot heat for an installed heater to draw.
    d.pitot_static = None;
    d.running_controls.electrical.breakers_closed = u64::MAX;
    d.running_controls.lights.dimmers = [0.0; 4];
    let mut s = e.state.clone();
    let mut c = e.controls;
    systems::initialize(&mut s, &mut c, &e.aircraft, &e.environment, SystemsInitialCondition::Running)
        .unwrap();
    e.reset(s, c).unwrap();
    e.paused = false;
    ticks(&mut e, 1);
    let p = frame(&e).electrical.circuits.unwrap();
    assert_eq!(p.commanded_closed, u64::MAX);
    assert_eq!(p.powered, u64::MAX);
    assert_ne!(p.powered_loads & (1 << 63), 0);
    command(&mut e, |c| c.electrical.breakers_closed &= !1);
    ticks(&mut e, 1);
    let p = frame(&e).electrical.circuits.unwrap();
    assert_eq!(p.powered, 0);
    assert_eq!(p.powered_loads & (1 << 63), 0);
}

#[test]
fn flap_current_tapers_at_the_selected_angle_and_nominal_motion_keeps_the_old_law() {
    let mut e = engine(false);
    e.controls.flaps = 0.5;
    let target = e.controls.flaps * e.aircraft.limits.flaps;
    let mut readings = Vec::new();
    for error in [0.0, 1e-6, target] {
        let mut s = e.state.clone();
        s.surfaces[3] = target - error;
        reset(&mut e, s);
        readings.push(frame(&e).electrical.load_current_a);
        let rates =
            vfs_sim::dynamics::derivatives(&e.state, &e.controls, &e.environment, &e.aircraft).unwrap();
        let mut plain = e.state.clone();
        plain.systems = None;
        let mut c = e.controls;
        c.systems = None;
        let legacy =
            vfs_sim::dynamics::derivatives(&plain, &c, &e.environment, &vfs_sim::aircraft::trainer())
                .unwrap();
        assert_eq!(rates[18].to_bits(), legacy[18].to_bits(), "nominal flap actuator rate");
    }
    assert!(readings[2] > readings[0] + 5.0, "moving motor draws load");
    assert!(
        readings[1] > readings[0] && readings[1] < readings[0] + 0.001,
        "asymptotic residual cannot leave full motor load on: {readings:?}"
    );
}
