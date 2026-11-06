//! Cues read from real simulation snapshots, cold and dark and running.

use std::sync::Arc;

use vfs_audio::cue::toggle;
use vfs_audio::{Cue, Listener};
use vfs_core::math::DEG;
use vfs_core::systems::{MagnetoPosition, SystemsInitialCondition};
use vfs_core::types::{EnvironmentSnapshot, standard_weather};
use vfs_sim::aircraft::{trainer, trainer_with_systems};
use vfs_sim::engine::SimulationEngine;
use vfs_sim::terrain::AnalyticTerrain;
use vfs_sim::trim::InitialCondition;

fn environment() -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: standard_weather(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    }
}

fn parked() -> InitialCondition {
    InitialCondition { lat: 40.0 * DEG, lon: -75.0 * DEG, altitude_msl: 1.35, ..Default::default() }
}

fn flying() -> InitialCondition {
    InitialCondition { altitude_msl: 1_000.0, airspeed: 50.0, ..parked() }
}

fn cue(e: &SimulationEngine) -> Cue {
    let snapshot = e.snapshot().expect("snapshot");
    Cue::from_snapshot(&snapshot, &e.aircraft, Listener::Cabin, true)
}

fn cold() -> SimulationEngine {
    let mut e = SimulationEngine::new_with_systems(
        environment(),
        &parked(),
        trainer_with_systems(),
        SystemsInitialCondition::ColdAndDark,
    )
    .expect("engine");
    e.paused = false;
    e
}

#[test]
fn cold_and_dark_reads_as_nothing_running() {
    let mut e = cold();
    for _ in 0..240 {
        e.step().expect("step");
    }
    let c = cue(&e);
    assert!(!c.combusting);
    assert_eq!(c.rpm, 0.0);
    assert_eq!(c.starter, 0.0);
    assert!(!c.gyro_powered && !c.avionics_powered && !c.fuel_pump_running);
    assert_eq!(c.toggles & toggle::MASTER_BATTERY, 0);
    assert_ne!(c.toggles & toggle::FUEL_SHUTOFF, 0, "the fuel valve starts closed");
    assert_eq!(c.key, MagnetoPosition::Off as u8);
    assert!(c.gear_loads.iter().all(|load| *load > 50.0), "{:?}", c.gear_loads);
}

#[test]
fn master_on_powers_the_gyro_and_start_engages_the_starter() {
    let mut e = cold();
    let mut controls = e.controls;
    let mut systems = controls.systems.expect("systems");
    systems.electrical.master_battery = true;
    controls.systems = Some(systems);
    e.set_controls(controls).expect("controls");
    for _ in 0..12 {
        e.step().expect("step");
    }
    let c = cue(&e);
    assert!(c.gyro_powered);
    assert_ne!(c.toggles & toggle::MASTER_BATTERY, 0);
    systems.engine.magnetos = MagnetoPosition::Start;
    systems.engine.mixture = 1.0;
    systems.fuel.shutoff = false;
    controls.systems = Some(systems);
    e.set_controls(controls).expect("controls");
    for _ in 0..24 {
        e.step().expect("step");
    }
    let c = cue(&e);
    assert!(c.starter > 0.3, "starter {}", c.starter);
    assert_eq!(c.key, MagnetoPosition::Start as u8);
    assert!(c.rpm > 0.0);
}

#[test]
fn a_running_aircraft_is_combusting_under_load() {
    let mut e = SimulationEngine::new_with_systems(
        environment(),
        &flying(),
        trainer_with_systems(),
        SystemsInitialCondition::Running,
    )
    .expect("engine");
    e.paused = false;
    e.controls.throttle = 0.8;
    for _ in 0..120 {
        e.step().expect("step");
    }
    let c = cue(&e);
    assert!(c.combusting);
    assert!(c.load > 0.4 && c.load <= 1.0, "load {}", c.load);
    assert!(c.tip_mach > 0.5 && c.tip_mach < 1.0, "tip {}", c.tip_mach);
    assert!((c.airspeed - 50.0).abs() < 10.0, "airspeed {}", c.airspeed);
    assert!(c.gear_loads.iter().all(|load| *load < 50.0));
}

#[test]
fn the_legacy_aircraft_runs_on_throttle_alone() {
    let mut e = SimulationEngine::new(environment(), &flying(), trainer()).expect("engine");
    e.paused = false;
    e.controls.throttle = 0.6;
    for _ in 0..60 {
        e.step().expect("step");
    }
    let c = cue(&e);
    assert!(c.combusting);
    assert!((c.load - 0.6).abs() < 1e-6);
    assert_eq!(c.toggles, 0);
}

#[test]
fn the_aux_pump_is_heard_only_while_its_circuit_feeds_it_and_it_works() {
    let mut e = cold();
    let definition = e.aircraft.systems.clone().expect("systems");
    let breaker = definition
        .electrical
        .loads
        .iter()
        .find(|load| matches!(load.consumer, vfs_core::systems::ElectricalLoadKind::AuxiliaryFuelPump { .. }))
        .and_then(|load| load.circuit)
        .expect("aux pump circuit");
    let mut controls = e.controls;
    let mut systems = controls.systems.expect("systems");
    systems.electrical.master_battery = true;
    systems.fuel.auxiliary_pump = true;
    controls.systems = Some(systems);
    e.set_controls(controls).expect("controls");
    for _ in 0..12 {
        e.step().expect("step");
    }
    assert!(cue(&e).fuel_pump_running, "commanded on with a live circuit");

    systems.electrical.breakers_closed &= !(1 << breaker);
    controls.systems = Some(systems);
    e.set_controls(controls).expect("controls");
    for _ in 0..12 {
        e.step().expect("step");
    }
    assert!(!cue(&e).fuel_pump_running, "breaker pulled");

    systems.electrical.breakers_closed |= 1 << breaker;
    controls.systems = Some(systems);
    e.set_controls(controls).expect("controls");
    let mut faults = e.state.systems.as_ref().expect("state").faults;
    faults.auxiliary_fuel_pump_failed = true;
    e.queue_faults(faults).expect("faults");
    for _ in 0..12 {
        e.step().expect("step");
    }
    assert!(!cue(&e).fuel_pump_running, "pump failed");
}
