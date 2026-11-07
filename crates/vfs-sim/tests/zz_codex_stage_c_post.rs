//! Observable Stage C behaviour: vacuum, pitot-static lines, the pitot heater, indicated guidance
//! and faults recorded on the tick they take effect.
use std::sync::Arc;
use vfs_core::{math::DEG, systems::*, types::*};
use vfs_sim::{
    aircraft::trainer_with_systems,
    engine::{ReplayProgress, SimulationEngine},
    recording::Recording,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state_with_systems},
};

const INHG: f64 = 3386.389;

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
    let condition =
        if cold { SystemsInitialCondition::ColdAndDark } else { SystemsInitialCondition::Running };
    let (s, mut c) = create_state_with_systems(&a, &env, &initial, 0.04, condition).unwrap();
    c.throttle = if cold { 0.0 } else { 0.6 };
    c.brake_left = 1.0;
    c.brake_right = 1.0;
    let mut e = SimulationEngine::from_state(env, s, c, a).unwrap();
    e.paused = false;
    e
}
fn command(e: &mut SimulationEngine, f: impl FnOnce(&mut Controls, &mut SystemsControls)) {
    let mut c = e.controls;
    let mut s = c.systems.unwrap();
    f(&mut c, &mut s);
    c.systems = Some(s);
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
fn faults(e: &SimulationEngine) -> SystemsFaults {
    e.state.systems.as_ref().unwrap().faults
}
fn queue(e: &mut SimulationEngine, f: impl FnOnce(&mut SystemsFaults)) {
    let mut next = faults(e);
    f(&mut next);
    e.queue_faults(next).unwrap();
}
fn hold_altitude(e: &mut SimulationEngine) {
    e.ap.enabled = true;
    e.ap.heading_hold = true;
    e.ap.heading = e.snapshot().unwrap().sensors.heading;
    e.ap.vertical_mode = VerticalMode::Altitude;
    e.ap.altitude = e.snapshot().unwrap().sensors.altitude_indicated;
}

#[test]
fn installed_lines_and_vacuum_read_the_air_the_aircraft_flies_in() {
    let mut e = engine(false);
    ticks(&mut e, 360);
    let snap = e.snapshot().unwrap();
    let f = snap.systems.unwrap();
    let v = f.vacuum.unwrap();
    let d = e.aircraft.systems.as_ref().unwrap().vacuum.unwrap();
    let expected = (d.rated_suction_pa * (snap.sensors.rpm / d.full_rpm).min(1.0)).min(d.maximum_suction_pa);
    assert!(
        v.gyro_supply_valid && (v.suction_pa - expected).abs() < 0.01 * expected,
        "{v:?} at {} rpm",
        snap.sensors.rpm
    );
    assert_eq!((f.annunciators.low_vacuum, f.annunciators.high_vacuum), (Some(false), Some(false)));
    let p = f.pitot_static.unwrap();
    assert!(p.airspeed_valid && p.altitude_valid && p.vertical_speed_valid);
    let s = snap.sensors;
    // The 0.3 s lines trail a steady flight by little.
    assert!((p.indicated_airspeed_mps - s.ias).abs() < 0.5, "{} vs {}", p.indicated_airspeed_mps, s.ias);
    assert!(
        (p.pressure_altitude_m - s.pressure_altitude).abs() < 3.0,
        "{} vs {}",
        p.pressure_altitude_m,
        s.pressure_altitude
    );
    assert!(
        (p.vertical_speed_mps - s.vertical_speed).abs() < 0.5,
        "{} vs {}",
        p.vertical_speed_mps,
        s.vertical_speed
    );
    assert!(!p.heater_powered);
}

#[test]
fn cold_vacuum_is_empty_and_spins_up_with_the_engine() {
    let mut e = engine(true);
    let f = frame(&e);
    let v = f.vacuum.unwrap();
    assert!(v.suction_pa == 0.0 && !v.gyro_supply_valid && f.annunciators.low_vacuum == Some(true));
    let p = f.pitot_static.unwrap();
    let ias = e.snapshot().unwrap().sensors.ias;
    assert!((p.indicated_airspeed_mps - ias).abs() < 0.01, "parked, the line reads the wind: {p:?} vs {ias}");
    command(&mut e, |c, s| {
        c.throttle = 0.15;
        s.engine.mixture = 1.0;
        s.engine.magnetos = MagnetoPosition::Start;
        s.fuel.shutoff = false;
        s.electrical.master_battery = true;
        s.electrical.master_alternator = true;
    });
    ticks(&mut e, 600);
    command(&mut e, |c, s| {
        c.throttle = 0.6;
        s.engine.magnetos = MagnetoPosition::Both;
    });
    ticks(&mut e, 1200);
    let rpm = e.snapshot().unwrap().sensors.rpm;
    let v = frame(&e).vacuum.unwrap();
    assert!(rpm > 1700.0, "{rpm} rpm");
    assert!(v.gyro_supply_valid && (v.suction_pa - 5.0 * INHG).abs() < 0.05 * INHG, "{v:?}");
    assert_eq!(frame(&e).annunciators.low_vacuum, Some(false));
}

#[test]
fn a_vacuum_failure_decays_suction_lights_the_lamp_and_drops_the_autopilot() {
    let mut e = engine(false);
    ticks(&mut e, 120);
    hold_altitude(&mut e);
    ticks(&mut e, 60);
    let before = frame(&e).vacuum.unwrap().suction_pa;
    queue(&mut e, |f| f.vacuum_failed = true);
    assert!(!faults(&e).vacuum_failed, "a queued fault waits for the next accepted tick");
    ticks(&mut e, 1);
    assert!(faults(&e).vacuum_failed && e.ap.enabled, "suction is still high");
    let mut lamp = None;
    let mut dropped = None;
    for tick in 1..1200 {
        ticks(&mut e, 1);
        let f = frame(&e);
        lamp = lamp.or((f.annunciators.low_vacuum == Some(true)).then_some(tick));
        dropped = dropped.or((!e.ap.enabled).then_some(tick));
        if dropped.is_some() {
            assert!(!f.vacuum.unwrap().gyro_supply_valid);
            break;
        }
    }
    // Exponential decay with the 5 s time constant from the starting suction.
    let at = |threshold: f64| 5.0 * (before / threshold).ln() * 120.0;
    let (lamp, dropped) = (f64::from(lamp.unwrap()), f64::from(dropped.unwrap()));
    assert!((lamp - at(3.8 * INHG)).abs() < 3.0, "lamp at tick {lamp}");
    assert!((dropped - at(2.5 * INHG)).abs() < 3.0, "autopilot dropped at tick {dropped}");
}

#[test]
fn a_blocked_pitot_reads_zero_with_its_drain_open_and_holds_trapped_pressure_with_it_shut() {
    let mut e = engine(false);
    ticks(&mut e, 120);
    queue(&mut e, |f| f.pitot_inlet_blocked = true);
    ticks(&mut e, 360);
    let p = frame(&e).pitot_static.unwrap();
    assert!(!p.airspeed_valid && p.indicated_airspeed_mps < 1.0, "the drain vents the line: {p:?}");

    let mut e = engine(false);
    ticks(&mut e, 120);
    queue(&mut e, |f| {
        f.pitot_inlet_blocked = true;
        f.pitot_drain_blocked = true;
    });
    ticks(&mut e, 1);
    let at_block = frame(&e).pitot_static.unwrap();
    ticks(&mut e, 600);
    let p = frame(&e).pitot_static.unwrap();
    assert_eq!(p.pitot_pressure_pa.to_bits(), at_block.pitot_pressure_pa.to_bits(), "trapped exactly");
    // The line now reads like an altimeter: more airspeed as the static pressure falls in a
    // climb, less as it rises in a descent, whatever the airspeed does.
    let static_change = p.static_pressure_pa - at_block.static_pressure_pa;
    assert!(static_change.abs() > 10.0, "the aircraft moved: {static_change} Pa");
    assert_eq!(static_change < 0.0, p.indicated_airspeed_mps > at_block.indicated_airspeed_mps);
}

#[test]
fn a_blocked_static_port_freezes_the_altimeter_until_the_alternate_source_opens() {
    let mut e = engine(false);
    ticks(&mut e, 120);
    queue(&mut e, |f| f.static_port_blocked = true);
    ticks(&mut e, 1);
    let held = frame(&e).pitot_static.unwrap();
    ticks(&mut e, 240);
    let p = frame(&e).pitot_static.unwrap();
    assert_eq!(p.static_pressure_pa.to_bits(), held.static_pressure_pa.to_bits());
    assert!(!p.altitude_valid && p.vertical_speed_mps == 0.0);
    hold_altitude(&mut e);
    ticks(&mut e, 1);
    assert!(!e.ap.enabled, "altitude hold cannot fly on a blocked static line");

    command(&mut e, |_, s| s.alternate_static = true);
    ticks(&mut e, 600);
    let p = frame(&e).pitot_static.unwrap();
    let s = e.snapshot().unwrap().sensors;
    assert!(p.altitude_valid && p.airspeed_valid);
    // The cabin source reads 50 Pa low, so the altimeter reads a few metres high.
    let reads_high = p.pressure_altitude_m - s.pressure_altitude;
    assert!((2.0..8.0).contains(&reads_high), "{reads_high} m");
}

#[test]
fn the_pitot_heater_warms_only_while_its_circuit_has_power() {
    let mut e = engine(false);
    let ambient = e.state.systems.as_ref().unwrap().pitot_static.unwrap().heater_temperature_k;
    command(&mut e, |_, s| s.electrical.pitot_heat = true);
    ticks(&mut e, 2400);
    let heater =
        |e: &SimulationEngine| e.state.systems.as_ref().unwrap().pitot_static.unwrap().heater_temperature_k;
    let warm = heater(&e);
    assert!(frame(&e).pitot_static.unwrap().heater_powered);
    // Twenty seconds is one rise time towards 180 K at nominal voltage, more at the alternator's.
    assert!(
        warm - ambient > 0.55 * 180.0 && warm - ambient < 180.0 * (28.1f64 / 24.0).powi(2),
        "{}",
        warm - ambient
    );
    command(&mut e, |_, s| s.electrical.breakers_closed &= !(1 << 7));
    ticks(&mut e, 120);
    assert!(!frame(&e).pitot_static.unwrap().heater_powered);
    assert!(heater(&e) < warm, "cools once its breaker is pulled");
}

#[test]
fn faults_take_effect_on_their_recorded_tick_and_replay_exactly() {
    let mut e = engine(false);
    ticks(&mut e, 1);
    let start = e.state.clone();
    e.reset(start, e.controls).unwrap();
    e.paused = false;
    hold_altitude(&mut e);
    for tick in 0..480 {
        match tick {
            60 => queue(&mut e, |f| f.static_port_blocked = true),
            120 => {
                queue(&mut e, |f| f.pitot_inlet_blocked = true);
                // The latest request before a tick wins.
                queue(&mut e, |f| f.vacuum_failed = true);
            }
            200 => {
                // Asking for what is already in effect cancels nothing and records nothing.
                let now = faults(&e);
                e.queue_faults(now).unwrap();
            }
            300 => {
                queue(&mut e, |f| *f = SystemsFaults::default());
                command(&mut e, |_, s| s.alternate_static = true);
            }
            _ => {}
        }
        e.step().unwrap();
    }
    let recording = e.recording().unwrap();
    let marked: Vec<u32> =
        recording.body.events.iter().filter(|v| v.systems_faults.is_some()).map(|v| v.tick).collect();
    assert_eq!(marked, [60, 120, 300]);
    let pitot = recording.body.events.iter().find(|v| v.tick == 120).unwrap().systems_faults.unwrap();
    assert!(pitot.vacuum_failed && !pitot.pitot_inlet_blocked && pitot.static_port_blocked);
    let bytes = recording.to_bytes().unwrap();
    let decoded = Recording::from_bytes(&bytes, &e.aircraft).unwrap();
    assert_eq!(decoded.to_bytes().unwrap(), bytes);
    let mut target = engine(false);
    let mut replay = target.begin_replay(decoded).unwrap();
    assert!(matches!(replay.advance(&mut target, 480).unwrap(), ReplayProgress::Complete(_)));
    assert_eq!(target.state, e.state);
    assert_eq!(target.ap, e.ap);
    assert_eq!(frame(&target), frame(&e));
}

#[test]
fn pending_faults_wait_out_a_pause_and_direct_fault_edits_are_refused() {
    let mut e = engine(false);
    queue(&mut e, |f| f.vacuum_failed = true);
    e.paused = true;
    ticks(&mut e, 10);
    assert!(!faults(&e).vacuum_failed, "a pause consumes nothing");
    e.paused = false;
    ticks(&mut e, 1);
    assert!(faults(&e).vacuum_failed);

    e.state.systems.as_mut().unwrap().faults.static_port_blocked = true;
    assert!(e.step().is_err(), "faults change only through queue_faults or a reset");
    assert!(e.queue_faults(SystemsFaults::default()).is_err());
}

#[test]
fn faults_and_instruments_an_aircraft_lacks_are_refused() {
    let mut a = trainer_with_systems();
    let d = a.systems.as_mut().unwrap();
    d.vacuum = None;
    d.pitot_static = None;
    let env = EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: standard_weather(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    };
    let initial = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 1000.0,
        airspeed: 50.0,
        ..Default::default()
    };
    let mut e = SimulationEngine::new(env, &initial, a.clone()).unwrap();
    let f = frame(&e);
    assert!(f.vacuum.is_none() && f.pitot_static.is_none() && f.annunciators.low_vacuum.is_none());
    for fault in 0..3 {
        let mut next = faults(&e);
        match fault {
            0 => next.vacuum_failed = true,
            1 => next.pitot_drain_blocked = true,
            _ => next.static_port_blocked = true,
        }
        assert!(e.queue_faults(next).is_err());
    }
    let mut c = e.controls;
    c.systems.as_mut().unwrap().alternate_static = true;
    assert!(e.set_controls(c).is_err(), "no alternate static without the lines");

    for case in 0..3 {
        let mut bad = trainer_with_systems();
        let d = bad.systems.as_mut().unwrap();
        match case {
            0 => d.vacuum.as_mut().unwrap().gyro_minimum_suction_pa = 4.0 * INHG,
            1 => d.vacuum.as_mut().unwrap().high_warning_pa = 9.0 * INHG,
            _ => d.pitot_static.as_mut().unwrap().line_response_time_s = 0.0,
        }
        assert!(vfs_sim::systems::checked_definition(&bad).is_err(), "case {case}");
    }

    // A fault event needs an accepted tick after it, and a model to act on.
    let mut e = engine(false);
    ticks(&mut e, 10);
    queue(&mut e, |f| f.static_port_blocked = true);
    ticks(&mut e, 10);
    let mut recording = e.recording().unwrap();
    let ticks_flown = recording.header.ticks;
    let event = recording.body.events.iter_mut().find(|v| v.systems_faults.is_some()).unwrap();
    event.tick = ticks_flown;
    let bytes = recording.to_bytes();
    assert!(bytes.is_err() || Recording::from_bytes(&bytes.unwrap(), &e.aircraft).is_err());
}


#[test]
fn post_review_pending_faults_survive_rejected_ticks_and_cancel_cleanly() {
    let mut e = engine(false);
    let next = SystemsFaults { static_port_blocked: true, ..faults(&e) };
    e.queue_faults(next).unwrap();
    let before = e.state.clone();
    assert!(e.step_with_dt(0.01).is_err());
    let throttle = e.controls.throttle;
    e.controls.throttle = f64::NAN;
    assert!(e.step().is_err());
    e.controls.throttle = throttle;
    assert_eq!(e.state, before);
    assert_eq!(e.ticks(), 0);
    ticks(&mut e, 1);
    assert_eq!(faults(&e), next);
    let recorded = e.recording().unwrap();
    assert_eq!(recorded.body.events[0].systems_faults, Some(next));
    let mut target = engine(false);
    let mut replay = target.begin_replay(recorded).unwrap();
    replay.advance(&mut target, 1).unwrap();
    assert_eq!(target.state, e.state, "tick-zero fault replays exactly");

    let old = faults(&e);
    e.queue_faults(SystemsFaults::default()).unwrap();
    e.queue_faults(old).unwrap();
    ticks(&mut e, 1);
    assert_eq!(faults(&e), old);
    assert_eq!(e.recording().unwrap().body.events.iter().filter(|v| v.systems_faults.is_some()).count(), 1);
    e.queue_faults(SystemsFaults::default()).unwrap();
    e.reset(e.state.clone(), e.controls).unwrap();
    ticks(&mut e, 1);
    assert_eq!(faults(&e), old, "reset discards the pending replacement");
}

#[derive(Debug)]
struct Readiness {
    source: AnalyticTerrain,
    ready: std::sync::atomic::AtomicBool,
}
impl TerrainSampler for Readiness {
    fn ready(&self, _: f64, _: f64) -> bool {
        self.ready.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn geoid(&self, lat: f64, lon: f64) -> f64 { self.source.geoid(lat, lon) }
    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> { self.source.replay_identity(lat, lon) }
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let mut s = self.source.sample(lat, lon);
        if !self.ready(lat, lon) { s.quality = TerrainQuality::Stale; }
        s
    }
}

#[test]
fn post_review_faults_wait_for_resident_terrain_and_frames_do_not_advance_memory() {
    let mut e = engine(true);
    let source = Arc::new(Readiness {
        source: AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0),
        ready: std::sync::atomic::AtomicBool::new(false),
    });
    e.publish_terrain_snapshot(source.clone());
    let next = SystemsFaults { vacuum_failed: true, ..faults(&e) };
    e.queue_faults(next).unwrap();
    let before = e.state.clone();
    e.step().unwrap();
    assert!(e.paused);
    assert_eq!(e.ticks(), 0);
    for _ in 0..10 { e.snapshot().unwrap(); }
    assert_eq!(e.state, before);
    source.ready.store(true, std::sync::atomic::Ordering::SeqCst);
    e.paused = false;
    ticks(&mut e, 1);
    assert_eq!(faults(&e), next);
}

#[test]
fn post_review_pressure_ode_vsi_matches_inverse_isa_in_every_layer() {
    for altitude in [-500.0, 5000.0, 15000.0, 25000.0, 40000.0, 50000.0, 65000.0, 80000.0] {
        let mut e = engine(false);
        e.state.position = vfs_core::geodesy::to_ecef(40.0 * DEG, -75.0 * DEG, altitude);
        let g = vfs_core::geodesy::from_ecef(e.state.position);
        let target = vfs_sim::atmosphere::isa_with_qnh(g.altitude, 0.0, 1013.25).pressure;
        let pressure = target * 1.00001;
        let rate = (target-pressure) / e.aircraft.systems.as_ref().unwrap().pitot_static.unwrap().line_response_time_s;
        let m = e.state.systems.as_mut().unwrap().pitot_static.as_mut().unwrap();
        m.static_pressure_pa = pressure;
        m.pitot_pressure_pa = pressure;
        m.previous_static_pressure_pa = pressure * 1.01;
        let p = frame(&e).pitot_static.unwrap();
        let eps = pressure * 0.000001;
        let derivative = (vfs_sim::atmosphere::altitude_from_pressure(pressure+eps)
            -vfs_sim::atmosphere::altitude_from_pressure(pressure-eps)) / (2.0*eps);
        assert!((p.vertical_speed_mps-derivative*rate).abs() < 1e-5, "at {altitude}: {p:?} vs {}", derivative*rate);
        let state = e.state.clone();
        for _ in 0..5 { e.snapshot().unwrap(); }
        assert_eq!(e.state, state);
        e.state.systems.as_mut().unwrap().pitot_static.as_mut().unwrap().previous_static_pressure_pa = pressure * 0.99;
        assert_eq!(frame(&e).pitot_static.unwrap().vertical_speed_mps.to_bits(), p.vertical_speed_mps.to_bits());
    }
}

#[test]
fn post_review_heater_never_clears_explicit_faults_and_raw_sensors_remain_healthy() {
    let mut e = engine(false);
    command(&mut e, |_, c| c.electrical.pitot_heat = true);
    queue(&mut e, |f| { f.pitot_inlet_blocked = true; f.pitot_drain_blocked = true; });
    ticks(&mut e, 1200);
    let snap = e.snapshot().unwrap();
    assert!(snap.sensors.valid && snap.sensors.ias > 26.0);
    assert!(!snap.systems.unwrap().pitot_static.unwrap().airspeed_valid);
    assert!(faults(&e).pitot_inlet_blocked && faults(&e).pitot_drain_blocked);
    let m = e.state.systems.as_ref().unwrap().pitot_static.unwrap();
    let resumed = SimulationEngine::from_state(e.environment.clone(), e.state.clone(), e.controls, e.aircraft.clone()).unwrap();
    assert_eq!(frame(&resumed).pitot_static, frame(&e).pitot_static);
    assert_eq!(resumed.state.systems.as_ref().unwrap().pitot_static.unwrap(), m);
}
