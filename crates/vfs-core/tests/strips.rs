//! M7 slice 2 step 1's gate 2 (docs/design/m7-strip-step1.md): the strip group's encoding. A
//! stated test group, wrapped in a flight model definition, and strip memory of 24 distinct
//! values round-trip through JSON to the bit; an unknown key at each new struct's level, and a
//! missing required field in each, are refused; and without the group, a definition and a state
//! encode as before. The profile commit repeats the round trip with the trainer's group.
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use vfs_core::flight_model::*;

/// Numbers whose bits a lossy round trip would change.
const AWKWARD: [f64; 6] = [-0.0, 5e-324, 0.1 + 0.2, std::f64::consts::PI, 1e300, -1.0 / 3.0];

fn control(control: StripControl, sign: f64) -> ControlSpanDefinition {
    let trim = control == StripControl::Trim;
    ControlSpanDefinition {
        control,
        span_start_m: if trim { 0.0 } else { 0.1 + 0.2 },
        span_end_m: 1.72,
        chord_fraction: if trim { 0.0 } else { 0.38 },
        deflection_per_command_rad: sign * 0.4363323129985824,
        angle_per_command_rad: sign * (0.1 + 0.2),
        large_deflection: if trim { vec![] } else { vec![[-0.5, 0.9], [0.0, 1.0], [0.5, 1.0 / 3.0]] },
        cl_max_increment: if control == StripControl::Flaps { vec![[0.0, 0.0], [0.5, 0.4]] } else { vec![] },
        lift_limit_change: vec![[0.0, 0.0, -0.0], [0.5, 0.1 + 0.2, -1.0 / 3.0]],
    }
}

fn panel(root_y: f64, tip_y: f64, polar: &str) -> PanelDefinition {
    PanelDefinition {
        root_leading_edge_m: [0.5176, root_y, -0.6819],
        tip_leading_edge_m: [0.3973, tip_y, -0.7539],
        root_chord_m: 1.62 * (16.17 / 16.4725),
        tip_chord_m: 1.13 * (16.17 / 16.4725),
        root_incidence_rad: 2.0f64.to_radians(),
        tip_incidence_rad: AWKWARD[0],
        polar: polar.into(),
    }
}

fn surface(
    id: &str,
    kind: LiftingSurfaceKind,
    mirror_of: Option<&str>,
    side: f64,
    controls: Vec<ControlSpanDefinition>,
) -> LiftingSurfaceDefinition {
    LiftingSurfaceDefinition {
        id: id.into(),
        kind,
        mirror_of: mirror_of.map(Into::into),
        panels: vec![
            panel(side * 0.0, side * 2.75, "naca-2412"),
            panel(side * 2.75, side * 5.5, "naca-2412"),
        ],
        strips: 16,
        controls,
        reflected_at_root: kind == LiftingSurfaceKind::Fin,
    }
}

/// The stated test group: two wing halves, the half-tails and a fin, one polar, and every field.
fn group() -> StripAerodynamicsDefinition {
    use LiftingSurfaceKind::*;
    use StripControl::*;
    let wing = |sign| vec![control(Flaps, 1.0), control(Aileron, sign)];
    let tail = || vec![control(Elevator, -1.0), control(Trim, -1.0)];
    let alpha: Vec<f64> = [-std::f64::consts::PI, -0.1, 0.0, 0.1, std::f64::consts::PI].into();
    StripAerodynamicsDefinition {
        surfaces: vec![
            surface("left-wing", Wing, None, -1.0, wing(1.0)),
            surface("right-wing", Wing, Some("left-wing"), 1.0, wing(-1.0)),
            surface("left-tail", HorizontalTail, None, -1.0, tail()),
            surface("right-tail", HorizontalTail, Some("left-tail"), 1.0, tail()),
            surface("fin", Fin, None, 0.0, vec![control(Rudder, 1.0)]),
        ],
        polars: vec![SectionPolarDefinition {
            id: "naca-2412".into(),
            reynolds_number: 3.1e6,
            cl: vec![0.0, AWKWARD[2], 0.25, AWKWARD[5], 0.0],
            cd: vec![0.0, AWKWARD[1], 0.006, 0.0063, AWKWARD[4]],
            cm_quarter_chord: alpha.iter().map(|a| -0.053 * a).collect(),
            alpha_rad: alpha,
        }],
        body: BodyElementDefinition {
            drag_area_m2: 0.19,
            drag_point_m: [AWKWARD[0], AWKWARD[1], AWKWARD[3]],
            wing_height_roll_per_rad: -0.0304,
            side_force_per_rad: vec![[AWKWARD[0], 0.27], [0.1, AWKWARD[2]]],
            side_force_point_m: Some([AWKWARD[2], AWKWARD[0], AWKWARD[1]]),
            yaw_per_rad: vec![[AWKWARD[5], -0.03], [0.1, AWKWARD[0]]],
        },
        interference: WingBodyInterferenceDefinition {
            fuselage_half_width_m: 0.5,
            fin_sideslip_factor: 0.8607,
            fin_sideslip_fade: vec![[0.0, 1.0], [0.1, AWKWARD[2]]],
        },
        stall_warning: StallWarningDefinition {
            surface: "left-wing".into(),
            span_station_m: 1.5,
            margin_rad: 5.75f64.to_radians(),
        },
        propwash: PropwashDefinition { hub_m: [1.865, AWKWARD[2], -0.02], edge_band_m: 0.2 },
        lag: LagDefinition { minimum_airspeed_mps: 5.0 },
        propeller: PropellerFactorsDefinition {
            thrust_factor: 0.9,
            power_factor: 1.1,
            standing_thrust_factor: 1.4,
        },
    }
}

fn definition(strips: Option<StripAerodynamicsDefinition>) -> FlightModelDefinition {
    FlightModelDefinition {
        schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
        model_id: "vectorfs-native-m7-ground-v1".into(),
        revision: 1,
        ground: None,
        wind: None,
        strips,
        provenance: BTreeMap::new(),
    }
}

/// 16 half-tail strips and 8 fin strips, every value distinct.
fn memory() -> StripAerodynamicsState {
    let tail = (0..16).map(|i| if i == 0 { AWKWARD[0] } else { f64::from(i) * (0.1 + 0.2) - 2.0 }).collect();
    let fin = (0..8).map(|i| if i == 0 { AWKWARD[1] } else { -f64::from(i) / 3.0 }).collect();
    StripAerodynamicsState { tail_downwash_mps: tail, fin_sidewash_mps: fin }
}

/// Encoded, decoded and encoded again: the same bytes, and every number's bits the same (Debug
/// prints the shortest representation that round-trips, so it tells -0.0 from 0.0).
fn roundtrip<T: Serialize + DeserializeOwned + std::fmt::Debug>(value: &T) {
    let bytes = serde_json::to_vec(value).unwrap();
    let decoded: T = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(format!("{decoded:?}"), format!("{value:?}"));
    assert_eq!(serde_json::to_vec(&decoded).unwrap(), bytes);
}

#[test]
fn gate_2_the_group_and_its_memory_round_trip_to_the_bit() {
    let wrapped = definition(Some(group()));
    roundtrip(&wrapped);
    let state = FlightModelState { ground: None, wind: None, strips: Some(memory()) };
    let values: Vec<u64> =
        memory().tail_downwash_mps.iter().chain(&memory().fin_sidewash_mps).map(|v| v.to_bits()).collect();
    assert_eq!(values.len(), 24);
    assert!(values.iter().enumerate().all(|(i, v)| !values[..i].contains(v)), "24 distinct values");
    roundtrip(&state);
    // The awkward numbers are in the encoded group, as written.
    let text = serde_json::to_string(&wrapped).unwrap();
    for needle in ["-0.0", "5e-324", "0.30000000000000004", "3.141592653589793", "1e+300"] {
        assert!(text.contains(needle), "{needle} in {text}");
    }
}

/// Every new struct's object in the encoded definition and state, by path.
fn objects() -> Vec<(&'static str, Value, Vec<&'static str>)> {
    let d = serde_json::to_value(definition(Some(group()))).unwrap();
    let s =
        serde_json::to_value(FlightModelState { ground: None, wind: None, strips: Some(memory()) }).unwrap();
    vec![
        ("StripAerodynamicsDefinition", d.clone(), vec!["strips"]),
        ("LiftingSurfaceDefinition", d.clone(), vec!["strips", "surfaces", "1"]),
        ("PanelDefinition", d.clone(), vec!["strips", "surfaces", "0", "panels", "0"]),
        ("ControlSpanDefinition", d.clone(), vec!["strips", "surfaces", "0", "controls", "0"]),
        ("SectionPolarDefinition", d.clone(), vec!["strips", "polars", "0"]),
        ("BodyElementDefinition", d.clone(), vec!["strips", "body"]),
        ("WingBodyInterferenceDefinition", d.clone(), vec!["strips", "interference"]),
        ("StallWarningDefinition", d.clone(), vec!["strips", "stallWarning"]),
        ("PropwashDefinition", d.clone(), vec!["strips", "propwash"]),
        ("LagDefinition", d.clone(), vec!["strips", "lag"]),
        ("PropellerFactorsDefinition", d, vec!["strips", "propeller"]),
        ("StripAerodynamicsState", s, vec!["strips"]),
    ]
}

fn at<'a>(value: &'a mut Value, path: &[&str]) -> &'a mut serde_json::Map<String, Value> {
    let mut v = value;
    for key in path {
        v = match key.parse::<usize>() {
            Ok(i) => &mut v[i],
            Err(_) => &mut v[*key],
        };
    }
    v.as_object_mut().unwrap()
}

fn decodes(name: &str, value: Value) -> bool {
    if name == "StripAerodynamicsState" {
        serde_json::from_value::<FlightModelState>(value).is_ok()
    } else {
        serde_json::from_value::<FlightModelDefinition>(value).is_ok()
    }
}

#[test]
fn gate_2_an_unknown_key_at_each_new_structs_level_is_refused() {
    for (name, value, path) in objects() {
        assert!(decodes(name, value.clone()), "{name}: the group itself");
        let mut edited = value;
        at(&mut edited, &path).insert("unexpected".into(), json!(1));
        assert!(!decodes(name, edited), "{name}: an unknown key");
    }
    for kind in ["\"wing\"", "\"horizontalTail\"", "\"fin\""] {
        assert!(serde_json::from_str::<LiftingSurfaceKind>(kind).is_ok());
    }
    for control in ["\"flaps\"", "\"aileron\"", "\"elevator\"", "\"rudder\"", "\"trim\""] {
        assert!(serde_json::from_str::<StripControl>(control).is_ok());
    }
    assert!(serde_json::from_str::<LiftingSurfaceKind>("\"canard\"").is_err());
    assert!(serde_json::from_str::<StripControl>("\"spoiler\"").is_err());
}

#[test]
fn gate_2_a_missing_required_field_in_each_is_refused() {
    let mut checked = 0;
    for (name, value, path) in objects() {
        let mut copy = value.clone();
        let keys: Vec<String> = at(&mut copy, &path).keys().cloned().collect();
        for key in keys {
            let mut edited = value.clone();
            at(&mut edited, &path).remove(&key);
            // A surface's mirror is optional: without it the surface is the first of a pair. So are
            // the second profile revision's fields: without one, there's no such table. And so is the
            // standing thrust's factor, 1 without it.
            let optional = (name == "LiftingSurfaceDefinition" && key == "mirrorOf")
                || key == "standingThrustFactor"
                || REVISION_2.iter().any(|(_, _, k)| *k == key);
            assert_eq!(decodes(name, edited), optional, "{name} without {key}");
            checked += 1;
        }
    }
    // Every field of the twelve structs: the group's two step 3 fields, the propwash's two and
    // the lag's one (m7-strip-step3.md) joined step 1's nine, then the group's propeller and its two
    // factors (m7-strip-step7.md), then the second profile revision's five, then the propeller's
    // third factor (m7-low-speed-thrust.md).
    assert_eq!(checked, (5 + 2 + 1) + 7 + 7 + (8 + 1) + 6 + (3 + 3) + (2 + 1) + 3 + 2 + 1 + (2 + 1) + 2);
}

/// Gate LT1 (docs/design/m7-low-speed-thrust.md): at 1 the standing thrust's factor isn't written, so a
/// group's bytes are what they were before it, and a group without it has it at 1.
#[test]
fn the_standing_thrust_s_factor_is_left_out_at_1() {
    let unchanged = PropellerFactorsDefinition::UNCHANGED;
    let text = r#"{"thrustFactor":1.0,"powerFactor":1.0}"#;
    assert_eq!(serde_json::to_string(&unchanged).unwrap(), text);
    assert_eq!(serde_json::from_str::<PropellerFactorsDefinition>(text).unwrap(), unchanged);
    let next = PropellerFactorsDefinition { standing_thrust_factor: 1.0f64.next_up(), ..unchanged };
    let text = serde_json::to_string(&next).unwrap();
    assert!(text.contains("standingThrustFactor"), "{text}");
    assert_eq!(serde_json::from_str::<PropellerFactorsDefinition>(&text).unwrap(), next);
}

/// The second profile revision's fields (docs/design/m7-strip-profile-revision-2.md): the struct,
/// its path and the key.
const REVISION_2: [(&str, &[&str], &str); 5] = [
    ("ControlSpanDefinition", &["strips", "surfaces", "0", "controls", "0"], "liftLimitChange"),
    ("BodyElementDefinition", &["strips", "body"], "sideForcePerRad"),
    ("BodyElementDefinition", &["strips", "body"], "sideForcePointM"),
    ("BodyElementDefinition", &["strips", "body"], "yawPerRad"),
    ("WingBodyInterferenceDefinition", &["strips", "interference"], "finSideslipFade"),
];

/// Gate R8's first half: a field that's left out isn't written, and reads back as none.
#[test]
fn revision_2_a_field_left_out_is_not_written() {
    let mut group = group();
    for surface in &mut group.surfaces {
        surface.controls.iter_mut().for_each(|c| c.lift_limit_change.clear());
    }
    group.body.side_force_per_rad.clear();
    group.body.side_force_point_m = None;
    group.body.yaw_per_rad.clear();
    group.interference.fin_sideslip_fade.clear();
    let without = definition(Some(group));
    let text = serde_json::to_string(&without).unwrap();
    for (_, _, key) in REVISION_2 {
        assert!(!text.contains(key), "{key} is written");
    }
    assert_eq!(serde_json::from_str::<FlightModelDefinition>(&text).unwrap(), without);
}

#[test]
fn gate_2_without_the_group_a_definition_and_a_state_encode_as_before() {
    // Absent, the key isn't written; an explicit null decodes to None and encodes the same bytes.
    let bytes = serde_json::to_vec(&definition(None)).unwrap();
    let mut explicit = serde_json::to_value(definition(None)).unwrap();
    assert!(explicit.get("strips").is_none());
    explicit["strips"] = Value::Null;
    let decoded: FlightModelDefinition = serde_json::from_value(explicit).unwrap();
    assert_eq!(decoded.strips, None);
    assert_eq!(serde_json::to_vec(&decoded).unwrap(), bytes);
    let bytes = serde_json::to_vec(&FlightModelState::default()).unwrap();
    assert_eq!(bytes, b"{}");
    let decoded: FlightModelState = serde_json::from_slice(br#"{"strips":null}"#).unwrap();
    assert_eq!(decoded.strips, None);
    assert_eq!(serde_json::to_vec(&decoded).unwrap(), bytes);
}
