//! Compatibility captured on main 3d90055 before adding the optional shared systems payloads.
use serde_json::Value;
use vfs_core::systems::*;
use vfs_sim::{SimError, aircraft::trainer, recording::*};

const LEGACY_AIRCRAFT: &[u8] = include_bytes!("../../vfs-core/tests/fixtures/m3-legacy/aircraft.json");
const LEGACY_RECORDING_HEX: &str = include_str!("fixtures/m3-legacy/recording.hex");
const LEGACY_IDENTITY: &str = include_str!("fixtures/m3-legacy/identity.json");

fn original_bytes() -> Vec<u8> {
    let hex: String = LEGACY_RECORDING_HEX.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    assert_eq!(hex.len() % 2, 0);
    hex.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../vfs-core/tests/fixtures/m3-systems/complete.json")).unwrap()
}

#[test]
fn legacy_trainer_factory_bytes_and_recording_hashes_are_unchanged() {
    let aircraft = trainer();
    let identity: Value = serde_json::from_str(LEGACY_IDENTITY).unwrap();
    assert!(aircraft.systems.is_none());
    assert_eq!(serde_json::to_vec(&aircraft).unwrap(), LEGACY_AIRCRAFT.strip_suffix(b"\n").unwrap());
    assert_eq!(definition_hash(&aircraft).unwrap(), identity["aircraftDigest"].as_str().unwrap());
    let decoded_aircraft: vfs_core::types::AircraftDefinition =
        serde_json::from_slice(LEGACY_AIRCRAFT).unwrap();
    assert_eq!(
        definition_hash(&decoded_aircraft).unwrap(),
        identity["aircraftDigest"].as_str().unwrap(),
        "an aircraft read from JSON has the factory digest"
    );
    assert_eq!(decoded_aircraft, aircraft);
    let bytes = original_bytes();
    assert_eq!(bytes.len() as u64, identity["recordingBytes"].as_u64().unwrap());
    let record = Recording::from_bytes(&bytes, &aircraft).unwrap();
    assert_eq!(record.header.version, 2);
    assert_eq!(record.header.physics_model, PHYSICS_MODEL_ID);
    assert_eq!(record.header.body_digest, identity["bodyDigest"].as_str().unwrap());
    assert_eq!(record.header.terrain_set_digest, identity["terrainSetDigest"].as_str().unwrap());
    assert_eq!(record.header.physics_dt_bits, identity["physicsDtBits"].as_str().unwrap());
    assert_eq!(record.to_bytes().unwrap(), bytes, "old exact-bit body re-encodes unchanged");
    let rebuilt = Recording::new(
        &aircraft,
        from_bits(&record.header.utc_bits).unwrap(),
        record.header.seed,
        record.header.ticks,
        record.body.clone(),
    )
    .unwrap();
    assert_eq!(rebuilt.to_bytes().unwrap(), bytes, "new capture with absent systems keeps v2 bytes");
}

#[test]
fn systems_parameters_and_revision_are_part_of_the_aircraft_identity() {
    let mut aircraft = trainer();
    let legacy = definition_hash(&aircraft).unwrap();
    let definition: SystemsDefinition = serde_json::from_value(fixture()["definition"].clone()).unwrap();
    aircraft.systems = Some(definition);
    let first = definition_hash(&aircraft).unwrap();
    assert_ne!(first, legacy);
    aircraft.systems.as_mut().unwrap().revision += 1;
    assert_ne!(definition_hash(&aircraft).unwrap(), first);
    aircraft.systems.as_mut().unwrap().revision -= 1;
    aircraft.systems.as_mut().unwrap().engine.starter.minimum_voltage_v += 1.0;
    assert_ne!(definition_hash(&aircraft).unwrap(), first);
}

#[test]
fn v2_cannot_accept_systems_through_any_new_payload() {
    let aircraft = trainer();
    let record = Recording::from_bytes(&original_bytes(), &aircraft).unwrap();
    let data = fixture();
    let commands: SystemsControls = serde_json::from_value(data["controls"].clone()).unwrap();
    let state: SystemsState = serde_json::from_value(data["state"].clone()).unwrap();
    let definition: SystemsDefinition = serde_json::from_value(data["definition"].clone()).unwrap();
    for which in 0..4 {
        let mut aircraft = aircraft.clone();
        let mut body = record.body.clone();
        match which {
            0 => aircraft.systems = Some(definition.clone()),
            1 => body.initial.systems = Some(state.clone()),
            2 => body.initial_controls.systems = Some(commands),
            3 => body.events[0].controls.systems = Some(commands),
            _ => unreachable!(),
        }
        let result = Recording::new(
            &aircraft,
            from_bits(&record.header.utc_bits).unwrap(),
            record.header.seed,
            record.header.ticks,
            body,
        );
        assert!(matches!(result, Err(SimError::InvalidRecording("systems payloads require recording v3"))));
    }
}
