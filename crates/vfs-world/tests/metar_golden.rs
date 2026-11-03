//! New fixtures from the unchanged TS METAR parser, including all original weather-decoding tests.
use serde_json::Value;
use vfs_core::types::Weather;
use vfs_world::metar::parse_metar;

fn assert_source_value(id: &str, actual: &Value, expected: &Value, bits: &Value, path: &str) {
    if let Some(fields) = expected.as_object() {
        for (key, value) in fields {
            let child = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
            assert_source_value(id, &actual[key], value, bits, &child);
        }
    } else if expected.is_number() {
        let wanted = u64::from_str_radix(bits[path].as_str().expect("recorded IEEE bits"), 16).unwrap();
        let actual = actual.as_f64().expect("numeric native field").to_bits();
        assert_eq!(actual, wanted, "{id} {path}: got {actual:016x}, want {wanted:016x}");
    } else {
        assert_eq!(actual, expected, "{id} {path}");
    }
}

#[test]
fn every_parser_numeric_field_matches_original_typescript_exactly() {
    let fixture: Value = serde_json::from_slice(include_bytes!("fixtures/metar.json")).unwrap();
    assert_eq!(fixture["source"], "src/world/metar.ts");
    assert_eq!(fixture["sourceSha256"].as_str().unwrap().len(), 64);
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() >= 25);
    for case in cases {
        let id = case["name"].as_str().unwrap();
        let base: Weather = serde_json::from_value(case["base"].clone()).unwrap();
        let parsed = parse_metar(
            case["raw"].as_str().unwrap(),
            base,
            case["nowMs"].as_i64().unwrap(),
            case["stationElevationMsl"].as_f64().unwrap(),
        );
        if case["expectedError"] == true {
            assert!(parsed.is_err(), "{id}: expected source rejection");
            continue;
        }
        let observation = parsed.unwrap_or_else(|error| panic!("{id}: {error}"));
        let actual = serde_json::to_value(observation).unwrap();
        assert_source_value(id, &actual, &case["expected"], &case["numericBits"], "");
    }
}

#[test]
fn individual_cloud_layers_and_dewpoint_remain_observation_metadata() {
    let observation = parse_metar(
        "KBOS 011455Z 27012G20KT 10SM FEW020 BKN060 18/10 A2992",
        Weather::default(),
        1_793_545_200_000,
        0.0,
    )
    .unwrap();
    assert_eq!(observation.cloud_layers.len(), 2);
    assert_eq!(observation.cloud_layers[0].amount, "FEW");
    assert_eq!(observation.cloud_layers[0].base_agl.to_bits(), (2000.0_f64 * 0.3048).to_bits());
    assert_eq!(observation.cloud_layers[1].amount, "BKN");
    assert_eq!(observation.cloud_layers[1].base_agl.to_bits(), (6000.0_f64 * 0.3048).to_bits());
    assert_eq!(observation.dewpoint, Some(10.0));
    assert_eq!(observation.weather.cloud_coverage, 0.75);
    assert!(parse_metar("invalid", Weather::default(), 0, 0.0).is_err());
    assert!(parse_metar("KBOS 011455Z", Weather::default(), 0, f64::NAN).is_err());
}
