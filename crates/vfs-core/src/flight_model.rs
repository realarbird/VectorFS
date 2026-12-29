//! Optional flight-model installations and complete resumable memory.
//!
//! No equations live in this crate. Definitions select an explicit evaluator identity; absent
//! root payloads retain the legacy encoding. Optional group fields (`ground`, `wind`,
//! `strips`) omit themselves when `None` so existing payloads keep their exact bytes.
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind: Option<WindDisturbanceDefinition>,
    /// Slice 2's strip aerodynamics. Refused by every admission until its evaluator lands
    /// (docs/design/m7-strip-step1.md). Provenance goes in `provenance` under keys starting
    /// `strips.`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strips: Option<StripAerodynamicsDefinition>,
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

/// Slice 2's strip aerodynamics (docs/design/m7-strip-aerodynamics.md, m7-strip-profile.md and
/// m7-strip-step1.md). The authored order fixes every accumulation. Angles are radians, lengths
/// meters, and positions body FRD from the datum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StripAerodynamicsDefinition {
    /// The trainer's: left wing, right wing, left half-tail, right half-tail, fin.
    pub surfaces: Vec<LiftingSurfaceDefinition>,
    /// Section polars, each referred to by its id from a panel.
    pub polars: Vec<SectionPolarDefinition>,
    pub body: BodyElementDefinition,
    pub interference: WingBodyInterferenceDefinition,
    pub stall_warning: StallWarningDefinition,
    /// The propeller's slipstream on the strips (m7-strip-step3.md, item 2).
    pub propwash: PropwashDefinition,
    /// The tail's downwash and the fin's sidewash lags (m7-strip-step3.md, item 3).
    pub lag: LagDefinition,
    /// The propeller of the aircraft these strips were fitted on (m7-strip-step7.md, item 2).
    pub propeller: PropellerFactorsDefinition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LiftingSurfaceKind {
    Wing,
    HorizontalTail,
    Fin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LiftingSurfaceDefinition {
    pub id: String,
    pub kind: LiftingSurfaceKind,
    /// The surface this one mirrors across the body xz-plane: equal in every field but its id,
    /// this field, its negated y coordinates and the ailerons' negated deflection and angle.
    /// None for the fin and for the first of each pair.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror_of: Option<String>,
    /// Root to tip, contiguous: each panel's root edge is the previous panel's tip edge.
    pub panels: Vec<PanelDefinition>,
    /// Equal in span across the surface; every panel break falls on a strip edge.
    pub strips: u32,
    pub controls: Vec<ControlSpanDefinition>,
    /// The surface's root on a reflection plane: the fin's image fin.
    pub reflected_at_root: bool,
}

/// A panel's span is its leading edges' spanwise step, hypot(dy, dz), in the surface's plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PanelDefinition {
    pub root_leading_edge_m: [f64; 3],
    pub tip_leading_edge_m: [f64; 3],
    pub root_chord_m: f64,
    pub tip_chord_m: f64,
    /// The section's incidence to the body x-axis, linear from root to tip.
    pub root_incidence_rad: f64,
    pub tip_incidence_rad: f64,
    /// A [`SectionPolarDefinition`] id.
    pub polar: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StripControl {
    Flaps,
    Aileron,
    Elevator,
    Rudder,
    Trim,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlSpanDefinition {
    pub control: StripControl,
    /// Distances from the surface's root along its panels' spans.
    pub span_start_m: f64,
    pub span_end_m: f64,
    /// Zero for Trim, which turns the whole section.
    pub chord_fraction: f64,
    /// The deflection per unit of the control's command: the legacy's limit, signed so that a
    /// positive deflection raises the section's cl (trailing edge down on the wing and
    /// half-tails). The legacy's signs: the ailerons' halves opposite, and the elevator and
    /// trim negative, since a positive command lowers the half-tails' cl.
    pub deflection_per_command_rad: f64,
    /// The section angle's change per unit of command, before the large-deflection factor:
    /// Glauert's tau for the chord fraction times the deflection, tau 1 for Trim.
    pub angle_per_command_rad: f64,
    /// The large-deflection factor against the signed deflection: (rad, factor) points,
    /// strictly increasing, through (0, 1) and reaching the control's range. Empty for Trim.
    pub large_deflection: Vec<[f64; 2]>,
    /// The section's cl_max increment against deflection: (rad, increment) points from (0, 0).
    /// Flaps only; empty for every other control.
    pub cl_max_increment: Vec<[f64; 2]>,
    /// The other controls' change of the section's greatest lift against the deflection's size
    /// (docs/design/m7-strip-profile-revision-2.md, change 4): (rad, with the lift, against it)
    /// points from (0, 0, 0), the last column never positive. Left out, there's none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lift_limit_change: Vec<[f64; 3]>,
}

/// A full-circle section polar at one Reynolds number, linear between its points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SectionPolarDefinition {
    pub id: String,
    pub reynolds_number: f64,
    /// Strictly increasing from exactly -pi to exactly pi; the values at the two ends equal.
    pub alpha_rad: Vec<f64>,
    pub cl: Vec<f64>,
    pub cd: Vec<f64>,
    pub cm_quarter_chord: Vec<f64>,
}

/// What the strips don't carry (m7-strip-aerodynamics.md, "an explicit body element").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BodyElementDefinition {
    /// Fuselage, gear and everything else the sections' profile drag doesn't count, acting at
    /// `drag_point_m` along the air-relative velocity.
    pub drag_area_m2: f64,
    pub drag_point_m: [f64; 3],
    /// DATCOM's wing-height increment: Cl = K u v / |V|^2.
    pub wing_height_roll_per_rad: f64,
    /// The body's side force in a sideslip, −½ρ S |V| v c at `side_force_point_m`, and its yaw,
    /// ½ρ S b u v n (docs/design/m7-strip-profile-revision-2.md, changes 1 and 2): (angle, c) and
    /// (angle, n) points, the angle asin(w / |V|), rad, linear between them and held at the ends.
    /// Left out, there's neither.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub side_force_per_rad: Vec<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side_force_point_m: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub yaw_per_rad: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WingBodyInterferenceDefinition {
    /// The wing's trailing legs are weighted out of the fin's sidewash by the share of their
    /// strip inside |y| < this.
    pub fuselage_half_width_m: f64,
    /// DATCOM's wing-body sidewash factor on the fin's sideslip.
    pub fin_sideslip_factor: f64,
    /// What multiplies that factor, against the body tables' angle (docs/design/
    /// m7-strip-profile-revision-2.md, change 3): (rad, multiplier) points. Left out, it's 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fin_sideslip_fade: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StallWarningDefinition {
    /// A Wing's id.
    pub surface: String,
    /// The distance from the surface's root along its panels' spans.
    pub span_station_m: f64,
    /// The warning rises by smoothstep from (the stall angle - margin) to the stall angle,
    /// against the strip's effective angle, where the stall angle is that of the polar's
    /// greatest cl.
    pub margin_rad: f64,
}

/// The propeller disk's slipstream. Its axis is the body x-axis and its radius the aircraft's
/// `prop_diameter / 2`; momentum theory on the thrust gives the velocity at the disk, and the
/// axial field on a semi-infinite vortex cylinder's axis carries it aft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropwashDefinition {
    /// The disk's center.
    pub hub_m: [f64; 3],
    /// The width of the band over which a point's weight falls from 1 inside the slipstream
    /// to 0 outside it, by smoothstep, centered on the slipstream's radius.
    pub edge_band_m: f64,
}

/// The lags of the tail's downwash and the fin's sidewash: τ = d / max(U, this speed), d a
/// strip's distance aft of the wing's mean quarter chord and U its onset's aft-going speed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LagDefinition {
    pub minimum_airspeed_mps: f64,
}

/// Slice 4's factors on the propeller's thrust and on the torque it takes (m7-calibration-fit.md,
/// A6 and A7), after the coefficients' clamps, and on its thrust standing still, which fades out by
/// climbing speed (m7-low-speed-thrust.md, G4): 1 is the propeller of every aircraft without strips.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropellerFactorsDefinition {
    pub thrust_factor: f64,
    pub power_factor: f64,
    /// Left out at 1, so that what was written before it reads and encodes as it did.
    #[serde(default = "unchanged", skip_serializing_if = "is_unchanged")]
    pub standing_thrust_factor: f64,
}

fn unchanged() -> f64 {
    1.0
}

fn is_unchanged(factor: &f64) -> bool {
    factor.to_bits() == 1.0f64.to_bits()
}

impl PropellerFactorsDefinition {
    /// The propeller as it is: a finite number times 1 keeps its bits.
    pub const UNCHANGED: Self = Self { thrust_factor: 1.0, power_factor: 1.0, standing_thrust_factor: 1.0 };
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FlightModelState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<GroundHandlingState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind: Option<WindDisturbanceState>,
    /// Slice 2's lag memory, refused by every admission until its evaluator lands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strips: Option<StripAerodynamicsState>,
}

/// The strips' lag states, nothing else: 24 for the trainer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StripAerodynamicsState {
    /// The lagged downwash at each horizontal-tail strip, m/s along the body z-axis, in surface
    /// and strip order.
    pub tail_downwash_mps: Vec<f64>,
    /// The lagged sidewash at each fin strip, m/s along the body y-axis.
    pub fin_sidewash_mps: Vec<f64>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind: Option<WindDisturbanceFrame>,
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

/// M7 slice 3 atmospheric disturbances installation (docs/design/m7-atmospheric-disturbances.md).
/// Dryden continuous turbulence is required; ridge lift and thermals are optional sub-groups.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WindDisturbanceDefinition {
    pub dryden: DrydenTurbulenceDefinition,
    /// Pitot probe position in aircraft body coordinates (same origin as `AeroSurface.position`), m.
    #[serde(default)]
    pub pitot_position_body_m: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ridge: Option<RidgeLiftDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermals: Option<ThermalFieldDefinition>,
}

/// MIL-F-8785C continuous Dryden turbulence parameters and high-altitude exceedance table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DrydenTurbulenceDefinition {
    /// Reference wingspan `b`, m, used by the rotary gust span filters (`H_p`, `H_q`, `H_r`).
    pub wing_span_m: f64,
    /// Convection speed lower bound `V_min`, m/s, preventing frozen-turbulence time scales
    /// from diverging at low or zero airspeed.
    pub min_convection_speed_mps: f64,
    /// 20 ft reference wind `W20` at `turbulence = 1.0` (severe), m/s (45 kt in MIL-F-8785C).
    pub severe_w20_mps: f64,
    /// Multiplier mapping reported METAR gust spread `max(0, gust - wind_speed)` into `W20`.
    pub gust_spread_to_w20_ratio: f64,
    /// Minimum height above terrain used for low-altitude scale lengths and intensities, m (10 ft).
    pub low_altitude_floor_m: f64,
    /// Top of the low-altitude MIL-F-8785C regime, m (1,000 ft).
    pub low_altitude_ceiling_m: f64,
    /// Bottom of the medium/high-altitude isotropic regime, m (2,000 ft).
    pub high_altitude_floor_m: f64,
    /// Isotropic scale length `L_u = L_v = L_w` in the medium/high-altitude regime, m (1,750 ft).
    pub high_altitude_scale_length_m: f64,
    /// Strictly increasing altitude rows from MIL-F-8785C Figure 7 probability-of-exceedance curves.
    pub high_altitude_exceedance: Vec<HighAltitudeExceedanceRow>,
}

/// One altitude row of the MIL-F-8785C Figure 7 high-altitude turbulence intensity chart.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HighAltitudeExceedanceRow {
    pub altitude_m: f64,
    /// Light turbulence (`P = 10^-2`, curve 3), m/s.
    pub light_sigma_mps: f64,
    /// Moderate turbulence (`P = 10^-3`, curve 4), m/s.
    pub moderate_sigma_mps: f64,
    /// Severe turbulence (`P = 10^-5`, curve 6), m/s.
    pub severe_sigma_mps: f64,
}

/// Deterministic terrain-slope ridge lift parameters (docs/design/m7-atmospheric-disturbances.md).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RidgeLiftDefinition {
    /// Horizontal mean wind speed below which ridge lift is identically zero, m/s.
    pub min_wind_fade_start_mps: f64,
    /// Horizontal mean wind speed at which the calm-wind smoothstep reaches 1, m/s.
    pub min_wind_fade_end_mps: f64,
    /// Centered-difference baselines along the downwind direction, m.
    pub stencil_baselines_m: [f64; 3],
    /// Smooth slope saturation scale `s_max` in `S(s) = s_max tanh(s / s_max)`.
    pub max_effective_slope: f64,
    /// Exponential vertical decay scale `H`, m; tapered to 0 across `[3 H, 4 H]`.
    pub height_scale_m: f64,
    /// Symmetric vertical speed cap, m/s.
    pub max_vertical_speed_mps: f64,
}

/// Authored convective thermal lattice parameters (docs/design/m7-atmospheric-disturbances.md).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThermalFieldDefinition {
    pub cell_size_m: f64,
    pub lifetime_s: f64,
    pub fade_duration_s: f64,
    pub min_sun_elevation_rad: f64,
    pub full_sun_elevation_rad: f64,
    pub overcast_factor: f64,
    pub max_core_speed_mps: f64,
    pub clear_sky_base_depth_m: f64,
    pub min_mixing_depth_m: f64,
    pub max_mixing_depth_m: f64,
}

/// Complete accepted-state memory for the wind disturbance group: eight Dryden filter states
/// in output units (`m/s` for linear gusts, `rad/s` for rotary gusts), the stateless noise
/// counter (incremented once per accepted tick), and the optional session thermal lattice anchor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WindDisturbanceState {
    pub u_state: f64,
    pub v_state: [f64; 2],
    pub w_state: [f64; 2],
    pub p_state: f64,
    pub q_state: f64,
    pub r_state: f64,
    pub noise_counter: u64,
    /// Session-anchored thermal lattice origin (geodetic latitude and longitude, radians).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal_anchor: Option<[f64; 2]>,
    /// Integrated air-mass displacement `[east_m, north_m]` for the thermal lattice, advanced once
    /// per accepted tick by tick-start mean wind times `dt` so wind changes never jump the lattice.
    #[serde(default)]
    pub thermal_air_offset_m: [f64; 2],
}

/// Derived wind observation for diagnostics and replay inspection. No field here advances physics.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WindDisturbanceFrame {
    /// Body-axis linear gust velocity `[u_g, v_g, w_g]`, m/s.
    pub linear_gust_body_mps: [f64; 3],
    /// Body-axis rotary gust gradient rates `[p_g, q_g, r_g]`, rad/s.
    pub rotary_gust_body_rad_s: [f64; 3],
    /// Local ridge updraft speed (positive upward), m/s.
    pub ridge_updraft_mps: f64,
    /// Local thermal updraft speed (positive upward), m/s.
    pub thermal_updraft_mps: f64,
    /// Noise counter used to draw this tick's disturbance field.
    pub noise_counter: u64,
}
