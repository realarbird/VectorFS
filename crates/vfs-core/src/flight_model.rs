//! Optional flight-model installations and complete resumable memory.
//!
//! The first installation is ground handling. No equations live in this crate. Definitions
//! select an explicit evaluator identity; absent root payloads retain the legacy encoding.
use crate::types::Provenance;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FLIGHT_MODEL_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FlightModelDefinition {
    pub schema_version: u32,
    /// Identifies the equations, independently of aircraft parameter revision.
    pub model_id: String,
    pub revision: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<GroundHandlingDefinition>,
    pub provenance: BTreeMap<String, Provenance>,
}

/// Physical dry-surface class. Water is an explicit legacy fallback, not a float-plane model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroundMaterial {
    Asphalt,
    Concrete,
    Grass,
    Dirt,
    Water,
}

/// Additional immutable material detail for an opted-in contact query. `None` at the sampler
/// means the evaluator derives the class from the canonical TerrainSample instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContactMaterialSample {
    pub material: GroundMaterial,
    pub inferred: bool,
    /// SHA-256 covering the published material selection and its source/configuration.
    /// An explicit material without a complete identity cannot support exact replay.
    pub content_identity: String,
}

/// The nearest change of contact material from a queried point, for the opt-in ground model's
/// roughness blend across it (docs/design/m7-adapter-step2.md, step 2b). A sampler answers only
/// where the change is within 8 m, half the blend's width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContactMaterialEdge {
    /// The material beyond the change.
    pub beyond: GroundMaterial,
    /// The signed distance to the change, m: zero on it, negative on the queried point's side.
    pub distance_m: f64,
    /// The distance's gradient: a unit ECEF vector pointing across the change, toward `beyond`.
    pub gradient_ecef: [f64; 3],
    /// SHA-256 covering the edge's source, as [`ContactMaterialSample::content_identity`].
    pub content_identity: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GroundHandlingDefinition {
    /// Exactly one entry for each supported material, in authored stable order. Evaluators
    /// validate count, uniqueness and all numeric bounds before use.
    pub surfaces: Vec<GroundSurfaceDefinition>,
    /// Multiplies GearDefinition.brake_torque only while the brake can hold its rotor.
    /// The existing gear torque remains the sole dynamic brake-torque rating.
    pub brake_static_multiplier: f64,
    /// Tyre relative contact speed below which a feasible static constraint may be recaptured.
    pub tire_recapture_speed_mps: f64,
    /// Wheel speed below which a feasible brake hold may be recaptured.
    pub brake_recapture_speed_rad_s: f64,
    /// Positive reference speed for the dimensionless published slip-ratio denominator.
    pub slip_ratio_reference_speed_mps: f64,
    /// Positive speed smoothing the dissipative rolling-resistance transition near rest.
    pub rolling_reference_speed_mps: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steering: Option<NoseSteeringDefinition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GroundSurfaceDefinition {
    pub material: GroundMaterial,
    /// None uses TerrainSample.friction, preserving the canonical pavement/grass coefficient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub static_friction_override: Option<f64>,
    pub kinetic_friction_ratio: f64,
    pub rolling_resistance_coefficient: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness: Option<SurfaceRoughnessDefinition>,
}

/// Continuous positional sub-grid roughness; no time-driven vibration while parked.
/// The existing recorded environment seed supplies spatial phase, not hidden RNG state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SurfaceRoughnessDefinition {
    pub height_rms_m: f64,
    pub minimum_wavelength_m: f64,
    pub maximum_wavelength_m: f64,
    pub maximum_height_sigmas: f64,
    pub maximum_gradient: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoseSteeringDefinition {
    /// A GearDefinition.id, never a positional assumption such as wheel zero.
    pub gear_id: String,
    /// Magnitudes; angles are radians and positive steering turns the wheel right.
    pub linkage_limit_rad: f64,
    pub linkage_rate_rad_s: f64,
    pub caster_limit_rad: f64,
    pub trail_m: f64,
    /// Total wheel and fork inertia about the steering axis, including wheel offset.
    pub inertia_kg_m2: f64,
    pub linkage_stiffness_nm_per_rad: f64,
    pub linkage_torque_limit_nm: f64,
    pub damping_nm_s_per_rad: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FlightModelState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<GroundHandlingState>,
}

/// Only accepted-state memory. Wheel spin remains solely in SimulationState.wheels;
/// solver work buffers and cached frame values are not authoritative state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GroundHandlingState {
    /// Same length and stable order as AircraftDefinition.gear (three in the current evaluator).
    pub wheels: Vec<WheelGroundState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steering: Option<NoseSteeringState>,
    /// The roughness chart's node, geodetic latitude and longitude in radians: chosen when
    /// contact mode begins, held through it and absent outside it, so a resume uses the same
    /// chart (docs/design/m7-adapter-step2.md).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness_chart: Option<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WheelGroundState {
    pub gear_id: String,
    /// The tyre patch holds without slip, including ordinary rolling.
    pub tire_sticking: bool,
    /// The commanded brake holds its rotor; tyre and brake slip are distinct.
    pub brake_holding: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoseSteeringState {
    pub gear_id: String,
    pub linkage_angle_rad: f64,
    pub caster_angle_rad: f64,
    pub caster_rate_rad_s: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FlightModelFrame {
    pub model_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<GroundHandlingFrame>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GroundHandlingFrame {
    /// Same stable ID/order binding as the definition and accepted ground memory.
    pub wheels: Vec<WheelContactFrame>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrakeMode {
    Released,
    Holding,
    Sliding,
}

/// Derived observation for sound, rendering and diagnostics. No field here advances physics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WheelContactFrame {
    pub gear_id: String,
    pub contact: bool,
    /// None if no material was queried (for example well above the contact band).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<GroundMaterial>,
    pub material_inferred: bool,
    pub normal_load_n: f64,
    /// Signed, dimensionless tread-to-ground longitudinal velocity divided by a bounded
    /// reference speed. Positive is wheel overspeed; opposing wheel/ground motion may reach 2.
    pub longitudinal_slip_ratio: f64,
    /// Signed lateral contact velocity; positive towards the wheel's right.
    pub lateral_slip_speed_mps: f64,
    pub brake_mode: BrakeMode,
    /// Actual wheel steering, positive right; zero for a non-steering wheel.
    pub steering_angle_rad: f64,
}
