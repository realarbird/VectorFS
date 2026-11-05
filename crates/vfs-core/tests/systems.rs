use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use vfs_core::{systems::*, types::*};

const CONTROLS: &[u8] = include_bytes!("fixtures/m3-legacy/controls.json");
const STATE: &[u8] = include_bytes!("fixtures/m3-legacy/state.json");
const AIRCRAFT: &[u8] = include_bytes!("fixtures/m3-legacy/aircraft.json");
const AIRCRAFT_ROUNDTRIP: &[u8] = include_bytes!("fixtures/m3-legacy/aircraft.roundtrip.json");
const SNAPSHOT: &[u8] = include_bytes!("fixtures/m3-legacy/snapshot.json");

fn bytes_without_newline(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(b"\n").unwrap_or(bytes)
}

fn legacy_roundtrip<T: Serialize + DeserializeOwned>(before: &[u8], expected: &[u8]) -> T {
    let value: T = serde_json::from_slice(before).unwrap();
    let after = serde_json::to_vec(&value).unwrap();
    assert_eq!(after, bytes_without_newline(expected), "pre-change JSON round-trip output");
    assert!(serde_json::to_value(&value).unwrap().get("systems").is_none());
    value
}

fn complete() -> Value {
    serde_json::from_str(include_str!("fixtures/m3-systems/complete.json")).unwrap()
}

fn roundtrip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T) {
    let serialized = serde_json::to_vec(value).unwrap();
    let restored: T = serde_json::from_slice(&serialized).unwrap();
    assert_eq!(restored, *value);
    assert_eq!(serde_json::to_vec(&restored).unwrap(), serialized);
}

#[test]
fn absent_systems_preserve_the_old_json_bytes_and_decoding_behavior() {
    let controls = legacy_roundtrip::<Controls>(CONTROLS, CONTROLS);
    let state = legacy_roundtrip::<SimulationState>(STATE, STATE);
    // This distinct output was captured on unmodified 3d90055. Preserve the existing decimal
    // parsing behavior as well as the original factory bytes; do not change parser features.
    let aircraft = legacy_roundtrip::<AircraftDefinition>(AIRCRAFT, AIRCRAFT_ROUNDTRIP);
    let snapshot = legacy_roundtrip::<SimulationSnapshot>(SNAPSHOT, SNAPSHOT);
    assert!(controls.systems.is_none() && state.systems.is_none());
    assert!(aircraft.systems.is_none() && snapshot.systems.is_none());
    assert!(snapshot.controls.systems.is_none() && snapshot.state.systems.is_none());
    assert!(neutral_controls().systems.is_none());
    assert_eq!(SystemsInitialCondition::default(), SystemsInitialCondition::Running);
}

#[test]
fn all_four_optional_payloads_roundtrip_with_systems_present() {
    let data = complete();
    let commands: SystemsControls = serde_json::from_value(data["controls"].clone()).unwrap();
    let systems_state: SystemsState = serde_json::from_value(data["state"].clone()).unwrap();
    let definition: SystemsDefinition = serde_json::from_value(data["definition"].clone()).unwrap();
    let frame: SystemsFrame = serde_json::from_value(data["frame"].clone()).unwrap();
    let mut controls: Controls = serde_json::from_slice(CONTROLS).unwrap();
    controls.systems = Some(commands);
    let mut state: SimulationState = serde_json::from_slice(STATE).unwrap();
    state.fuel = frame.fuel.total_kg;
    state.rpm = frame.engine.rpm;
    state.systems = Some(systems_state);
    let mut aircraft: AircraftDefinition = serde_json::from_slice(AIRCRAFT_ROUNDTRIP).unwrap();
    aircraft.systems = Some(definition);
    let mut snapshot: SimulationSnapshot = serde_json::from_slice(SNAPSHOT).unwrap();
    snapshot.controls = controls;
    snapshot.sensors.fuel = state.fuel;
    snapshot.sensors.rpm = state.rpm;
    snapshot.sensors.fuel_flow = frame.engine.fuel_flow_kg_s;
    snapshot.state = state.clone();
    snapshot.systems = Some(frame);
    roundtrip(&controls);
    roundtrip(&state);
    roundtrip(&aircraft);
    roundtrip(&snapshot);
    assert_eq!(commands.electrical.breakers_closed, (1_u64 << 63) | 7);
    assert_eq!(commands.lights.switches_on, (1_u64 << 63) | 1);
    let serialized = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(serialized["systems"]["electrical"]["batteryCurrentA"], 3.5);
    assert!(serialized["systems"]["electrical"]["circuits"]["powered"].as_u64().unwrap() >> 63 == 1);
}

#[test]
fn electrical_load_variants_have_typed_camel_case_payloads() {
    let data = complete();
    let definition: SystemsDefinition = serde_json::from_value(data["definition"].clone()).unwrap();
    assert_eq!(definition.electrical.loads.len(), 15, "every load kind is exercised");
    for load in &definition.electrical.loads {
        roundtrip(&load.consumer);
        let json = serde_json::to_value(load.consumer).unwrap();
        assert!(!json.as_object().unwrap().keys().any(|name| name.contains('_')));
    }
    let autopilot = definition
        .electrical
        .loads
        .iter()
        .find(|load| matches!(load.consumer, ElectricalLoadKind::Autopilot { .. }))
        .unwrap();
    assert_eq!(serde_json::to_value(autopilot.consumer).unwrap()["standbyPowerW"], 5.0);
    let light = definition.electrical.loads.last().unwrap();
    assert!(matches!(light.consumer, ElectricalLoadKind::LightSwitch { slot: 63, .. }));
}

#[test]
fn magneto_detents_initial_modes_and_command_polarities_are_explicit() {
    for (position, wire) in [
        (MagnetoPosition::Off, "off"),
        (MagnetoPosition::Right, "right"),
        (MagnetoPosition::Left, "left"),
        (MagnetoPosition::Both, "both"),
        (MagnetoPosition::Start, "start"),
    ] {
        assert_eq!(serde_json::to_value(position).unwrap(), wire);
        roundtrip(&position);
    }
    assert_eq!(serde_json::to_value(SystemsInitialCondition::ColdAndDark).unwrap(), "coldAndDark");
    let mut commands: SystemsControls = serde_json::from_value(complete()["controls"].clone()).unwrap();
    commands.fuel.shutoff = true;
    commands.electrical.breakers_closed = 1_u64 << 63;
    let json = serde_json::to_value(commands).unwrap();
    assert_eq!(json["fuel"]["shutoff"], true, "true closes the fuel valve");
    assert_eq!(json["electrical"]["breakersClosed"].as_u64(), Some(1_u64 << 63));
    roundtrip(&commands);
}

#[test]
fn unavailable_later_groups_are_distinct_from_healthy_or_zero_readings() {
    let data = complete();
    let mut frame: SystemsFrame = serde_json::from_value(data["frame"].clone()).unwrap();
    frame.lighting = None;
    frame.vacuum = None;
    frame.pitot_static = None;
    frame.electrical.avionics_bus_v = None;
    frame.electrical.circuits = None;
    frame.annunciators.low_vacuum = None;
    frame.annunciators.high_vacuum = None;
    roundtrip(&frame);
    let json = serde_json::to_value(frame).unwrap();
    assert!(json["vacuum"].is_null() && json["pitotStatic"].is_null());
    assert!(json["electrical"]["avionicsBusV"].is_null());
    assert!(json["annunciators"]["lowVacuum"].is_null());
    let mut state: SystemsState = serde_json::from_value(data["state"].clone()).unwrap();
    state.vacuum = None;
    state.pitot_static = None;
    roundtrip(&state);
    let mut definition: SystemsDefinition = serde_json::from_value(data["definition"].clone()).unwrap();
    definition.lighting = None;
    definition.vacuum = None;
    definition.pitot_static = None;
    roundtrip(&definition);
}

#[test]
fn new_contracts_reject_misspelled_fields_and_unknown_discrete_commands() {
    let mut controls = complete()["controls"].clone();
    controls["electrical"]["masterBattey"] = Value::Bool(true);
    assert!(serde_json::from_value::<SystemsControls>(controls).is_err());
    assert!(serde_json::from_value::<MagnetoPosition>(Value::String("righ".to_owned())).is_err());
    let unknown = serde_json::json!({"kind":"lightSwitch", "slot":0, "powerW":10.0, "power_w":20.0});
    assert!(serde_json::from_value::<ElectricalLoadKind>(unknown).is_err());
}

#[test]
fn system_payloads_remain_plain_thread_safe_and_controls_remain_copy() {
    fn plain<T: Send + Sync + Clone>() {}
    fn copied<T: Copy>() {}
    plain::<SystemsDefinition>();
    plain::<SystemsState>();
    plain::<SystemsFrame>();
    copied::<Controls>();
    copied::<SystemsControls>();
    assert_eq!(SystemsFaults::default().shorted_circuits, 0);
    assert_eq!(MAX_FUEL_TANKS, 8);
    assert_eq!(MAX_FUEL_SELECTORS, 8);
    assert_eq!(MAX_CIRCUITS, 64);
    assert_eq!(LIGHT_DIMMER_COUNT, 4);
}
