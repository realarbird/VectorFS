use serde::{Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;
use vfs_core::{flight_model::*, types::*};

const AIRCRAFT: &[u8] = include_bytes!("fixtures/m3-legacy/aircraft.json");
const STATE: &[u8] = include_bytes!("fixtures/m3-legacy/state.json");
const SNAPSHOT: &[u8] = include_bytes!("fixtures/m3-legacy/snapshot.json");

fn legacy<T: Serialize + DeserializeOwned>(bytes: &[u8]) -> T {
    let value: T = serde_json::from_slice(bytes).unwrap();
    let expected = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    assert_eq!(serde_json::to_vec(&value).unwrap(), expected);
    let mut json = serde_json::to_value(&value).unwrap();
    assert!(json.get("flightModel").is_none());
    json["flightModel"] = serde_json::Value::Null;
    let explicit_none: T = serde_json::from_value(json).unwrap();
    assert_eq!(serde_json::to_vec(&explicit_none).unwrap(), expected);
    value
}

fn roundtrip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T) {
    let bytes = serde_json::to_vec(value).unwrap();
    let decoded: T = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(&decoded, value);
    assert_eq!(serde_json::to_vec(&decoded).unwrap(), bytes);
}

fn definition() -> FlightModelDefinition {
    FlightModelDefinition {
        schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
        model_id: "vectorfs-native-m7-ground-v1".into(),
        revision: 1,
        ground: Some(GroundHandlingDefinition {
            surfaces: [
                GroundMaterial::Asphalt,
                GroundMaterial::Concrete,
                GroundMaterial::Grass,
                GroundMaterial::Dirt,
                GroundMaterial::Water,
            ]
            .into_iter()
            .map(|material| GroundSurfaceDefinition {
                material,
                static_friction_override: None,
                kinetic_friction_ratio: 0.85,
                rolling_resistance_coefficient: 0.018,
                roughness: Some(SurfaceRoughnessDefinition {
                    height_rms_m: 0.001,
                    minimum_wavelength_m: 0.35,
                    maximum_wavelength_m: 2.0,
                    maximum_height_sigmas: 3.0,
                    maximum_gradient: 0.04,
                }),
            })
            .collect(),
            brake_static_multiplier: 1.4,
            tire_recapture_speed_mps: 0.02,
            brake_recapture_speed_rad_s: 0.05,
            slip_ratio_reference_speed_mps: 1.0,
            rolling_reference_speed_mps: 0.2,
            steering: Some(NoseSteeringDefinition {
                gear_id: "nose".into(),
                linkage_limit_rad: 0.17,
                linkage_rate_rad_s: 1.0,
                caster_limit_rad: 0.52,
                trail_m: 0.08,
                inertia_kg_m2: 0.2,
                linkage_stiffness_nm_per_rad: 100.0,
                linkage_torque_limit_nm: 35.0,
                damping_nm_s_per_rad: 4.0,
            }),
        }),
        wind: None,
        strips: None,
        provenance: BTreeMap::from([(
            "ground".into(),
            Provenance {
                source: "Authored test installation".into(),
                method: "Finite estimated values exercise the data contract, not a calibrated aircraft"
                    .into(),
                status: ProvenanceStatus::Estimated,
            },
        )]),
    }
}

fn memory() -> FlightModelState {
    FlightModelState {
        ground: Some(GroundHandlingState {
            wheels: ["nose", "left-main", "right-main"]
                .map(|gear_id| WheelGroundState {
                    gear_id: gear_id.into(),
                    tire_sticking: true,
                    brake_holding: gear_id != "nose",
                })
                .to_vec(),
            steering: Some(NoseSteeringState {
                gear_id: "nose".into(),
                linkage_angle_rad: 0.1,
                caster_angle_rad: 0.2,
                caster_rate_rad_s: 0.3,
            }),
            roughness_chart: None,
        }),
        wind: None,
        strips: None,
    }
}

fn frame() -> FlightModelFrame {
    FlightModelFrame {
        model_id: "vectorfs-native-m7-ground-v1".into(),
        ground: Some(GroundHandlingFrame {
            wheels: ["nose", "left-main", "right-main"]
                .map(|gear_id| WheelContactFrame {
                    gear_id: gear_id.into(),
                    contact: true,
                    material: Some(GroundMaterial::Asphalt),
                    material_inferred: true,
                    normal_load_n: 1000.0,
                    longitudinal_slip_ratio: -0.1,
                    lateral_slip_speed_mps: 0.2,
                    brake_mode: BrakeMode::Holding,
                    steering_angle_rad: 0.0,
                })
                .to_vec(),
        }),
        wind: None,
    }
}

fn wind_definition() -> WindDisturbanceDefinition {
    WindDisturbanceDefinition {
        dryden: DrydenTurbulenceDefinition {
            wing_span_m: 11.0,
            min_convection_speed_mps: 5.0,
            severe_w20_mps: 23.15,
            gust_spread_to_w20_ratio: 1.73,
            low_altitude_floor_m: 3.048,
            low_altitude_ceiling_m: 304.8,
            high_altitude_floor_m: 609.6,
            high_altitude_scale_length_m: 533.4,
            high_altitude_exceedance: vec![
                HighAltitudeExceedanceRow {
                    altitude_m: 152.4,
                    light_sigma_mps: 2.01168,
                    moderate_sigma_mps: 2.62128,
                    severe_sigma_mps: 4.75488,
                },
                HighAltitudeExceedanceRow {
                    altitude_m: 1143.0,
                    light_sigma_mps: 2.25552,
                    moderate_sigma_mps: 3.23088,
                    severe_sigma_mps: 7.0104,
                },
            ],
        },
        pitot_position_body_m: [0.12, -2.65, -0.75],
        ridge: Some(RidgeLiftDefinition {
            min_wind_fade_start_mps: 0.25,
            min_wind_fade_end_mps: 0.5,
            stencil_baselines_m: [125.0, 250.0, 500.0],
            max_effective_slope: 0.5,
            height_scale_m: 300.0,
            max_vertical_speed_mps: 6.0,
        }),
        thermals: Some(ThermalFieldDefinition {
            cell_size_m: 2500.0,
            lifetime_s: 1200.0,
            fade_duration_s: 180.0,
            min_sun_elevation_rad: 10.0 * vfs_core::math::DEG,
            full_sun_elevation_rad: 50.0 * vfs_core::math::DEG,
            overcast_factor: 0.3,
            max_core_speed_mps: 4.0,
            clear_sky_base_depth_m: 1500.0,
            min_mixing_depth_m: 500.0,
            max_mixing_depth_m: 3000.0,
        }),
    }
}

fn wind_memory() -> WindDisturbanceState {
    WindDisturbanceState {
        u_state: 0.5,
        v_state: [-0.2, 0.3],
        w_state: [0.1, -0.4],
        p_state: 0.02,
        q_state: -0.01,
        r_state: 0.015,
        noise_counter: 42,
        thermal_anchor: Some([0.75, -1.93]),
        thermal_air_offset_m: [120.5, -45.25],
    }
}

fn wind_frame() -> WindDisturbanceFrame {
    WindDisturbanceFrame {
        linear_gust_body_mps: [0.5, 0.3, -0.4],
        rotary_gust_body_rad_s: [0.02, -0.01, 0.015],
        ridge_updraft_mps: 1.25,
        thermal_updraft_mps: 0.75,
        noise_counter: 42,
    }
}

#[test]
fn absent_flight_models_keep_all_legacy_json_bytes() {
    let a: AircraftDefinition = legacy(AIRCRAFT);
    let s: SimulationState = legacy(STATE);
    let f: SimulationSnapshot = legacy(SNAPSHOT);
    assert!(a.flight_model.is_none() && s.flight_model.is_none() && f.flight_model.is_none());
    assert!(f.state.flight_model.is_none());
}

#[test]
fn installed_definition_complete_memory_and_derived_frame_roundtrip() {
    let mut a: AircraftDefinition = serde_json::from_slice(AIRCRAFT).unwrap();
    let mut s: SimulationState = serde_json::from_slice(STATE).unwrap();
    let mut f: SimulationSnapshot = serde_json::from_slice(SNAPSHOT).unwrap();
    a.flight_model = Some(definition());
    s.flight_model = Some(memory());
    f.state = s.clone();
    f.flight_model = Some(frame());
    roundtrip(&a);
    roundtrip(&s);
    roundtrip(&f);
    let json = serde_json::to_value(&f).unwrap();
    assert!(json.get("flight_model").is_none());
    assert!(json["flightModel"].get("wind").is_none());
    assert!(json["state"]["flightModel"].get("wind").is_none());
    assert_eq!(json["flightModel"]["ground"]["wheels"][0]["brakeMode"], "holding");
    assert_eq!(json["state"]["flightModel"]["ground"]["steering"]["casterRateRadS"], 0.3);
}

#[test]
fn wind_definition_memory_and_frame_roundtrip_and_refuse_unknown_fields() {
    let mut def = definition();
    def.wind = Some(wind_definition());
    let mut mem = memory();
    mem.wind = Some(wind_memory());
    let mut frm = frame();
    frm.wind = Some(wind_frame());
    roundtrip(&def);
    roundtrip(&mem);
    roundtrip(&frm);

    let json = serde_json::to_value(&mem).unwrap();
    assert_eq!(json["wind"]["noiseCounter"], 42);
    assert_eq!(json["wind"]["uState"], 0.5);
    assert_eq!(json["wind"]["vState"][1], 0.3);

    let mut bad_def = serde_json::to_value(&def).unwrap();
    bad_def["wind"]["dryden"]["unexpectedField"] = 1.0.into();
    assert!(serde_json::from_value::<FlightModelDefinition>(bad_def).is_err());

    let mut bad_mem = serde_json::to_value(&mem).unwrap();
    bad_mem["wind"]["hiddenRng"] = 99.into();
    assert!(serde_json::from_value::<FlightModelState>(bad_mem).is_err());

    let mut bad_frm = serde_json::to_value(&frm).unwrap();
    bad_frm["wind"]["extra"] = true.into();
    assert!(serde_json::from_value::<FlightModelFrame>(bad_frm).is_err());

    let zero = WindDisturbanceState::default();
    let zero_json = serde_json::to_value(zero).unwrap();
    assert!(zero_json.get("thermalAnchor").is_none());
    roundtrip(&zero);
}

#[test]
fn extension_payloads_refuse_unknown_fields_and_variants() {
    let mut value = serde_json::to_value(definition()).unwrap();
    value["futureGroup"] = true.into();
    assert!(serde_json::from_value::<FlightModelDefinition>(value).is_err());
    let mut value = serde_json::to_value(memory()).unwrap();
    value["ground"]["hiddenImpulse"] = 1.0.into();
    assert!(serde_json::from_value::<FlightModelState>(value).is_err());
    assert!(serde_json::from_str::<GroundMaterial>("\"unknown\"").is_err());
    assert!(serde_json::from_str::<BrakeMode>("\"unknown\"").is_err());
    for (material, name) in [
        (GroundMaterial::Asphalt, "asphalt"),
        (GroundMaterial::Concrete, "concrete"),
        (GroundMaterial::Grass, "grass"),
        (GroundMaterial::Dirt, "dirt"),
        (GroundMaterial::Water, "water"),
    ] {
        assert_eq!(serde_json::to_value(material).unwrap(), name);
    }
}

#[derive(Debug)]
struct LegacySampler;
impl TerrainSampler for LegacySampler {
    fn sample(&self, _: f64, _: f64) -> TerrainSample {
        panic!("query not requested")
    }
    fn geoid(&self, _: f64, _: f64) -> f64 {
        0.0
    }
    fn ready(&self, _: f64, _: f64) -> bool {
        true
    }
}

#[test]
fn material_query_is_optional_for_existing_samplers() {
    assert_eq!(LegacySampler.contact_material(0.0, 0.0), None);
    assert_eq!(LegacySampler.replay_identity(0.0, 0.0), None);
    roundtrip(&ContactMaterialSample {
        material: GroundMaterial::Concrete,
        inferred: false,
        content_identity: "ab".repeat(32),
    });
}
