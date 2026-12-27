//! Plain simulation contracts. Snapshot payloads never contain IO services.
use crate::flight_model::{
    ContactMaterialEdge, ContactMaterialSample, FlightModelDefinition, FlightModelFrame, FlightModelState,
};
use crate::systems::{SystemsControls, SystemsDefinition, SystemsFrame, SystemsState};
use crate::{
    geodesy::Geodetic,
    math::{Mat3, Quat, Vec3},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Copy, Default)]
#[serde(rename_all = "camelCase")]
pub struct Controls {
    pub elevator: f64,
    pub aileron: f64,
    pub rudder: f64,
    pub throttle: f64,
    pub trim: f64,
    pub flaps: f64,
    pub brake_left: f64,
    pub brake_right: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub systems: Option<SystemsControls>,
}
pub fn neutral_controls() -> Controls {
    Controls::default()
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SurfaceKind {
    Wing,
    Tail,
    Fin,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AeroSurface {
    pub id: String,
    pub position: Vec3,
    pub area: f64,
    pub span: f64,
    pub chord: f64,
    pub incidence: f64,
    pub lift_slope: f64,
    pub zero_lift: f64,
    pub cl_max: f64,
    pub cd0: f64,
    pub efficiency: f64,
    pub kind: SurfaceKind,
    pub side: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GearDefinition {
    pub id: String,
    pub position: Vec3,
    pub radius: f64,
    pub stiffness: f64,
    pub damping: f64,
    pub max_travel: f64,
    pub steering: bool,
    pub wheel_inertia: f64,
    pub brake_torque: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Copy)]
#[serde(rename_all = "camelCase")]
pub struct EngineLoss {
    pub induction_exponent: f64,
    pub pumping_fraction: f64,
    pub rpm_efficiency_loss: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Copy)]
#[serde(rename_all = "camelCase")]
pub struct VSpeeds {
    pub stall_clean: f64,
    pub stall_landing: f64,
    pub rotate: f64,
    pub best_climb: f64,
    pub approach: f64,
    pub never_exceed: f64,
    pub flaps_max: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Copy)]
#[serde(rename_all = "camelCase")]
pub struct ControlLimits {
    pub elevator: f64,
    pub aileron: f64,
    pub rudder: f64,
    pub trim: f64,
    pub flaps: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProvenanceStatus {
    Published,
    Estimated,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub source: String,
    pub method: String,
    pub status: ProvenanceStatus,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AircraftDefinition {
    pub id: String,
    pub name: String,
    pub version: u32,
    pub empty_mass: f64,
    pub payload_mass: f64,
    pub fuel_capacity: f64,
    pub fuel_position: Vec3,
    pub empty_inertia: Mat3,
    pub wing_area: f64,
    pub wing_span: f64,
    pub chord: f64,
    pub power: f64,
    pub engine_loss: EngineLoss,
    pub prop_diameter: f64,
    pub prop_inertia: f64,
    pub surfaces: Vec<AeroSurface>,
    pub gear: Vec<GearDefinition>,
    pub v_speeds: VSpeeds,
    pub limits: ControlLimits,
    pub provenance: BTreeMap<String, Provenance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub systems: Option<SystemsDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flight_model: Option<FlightModelDefinition>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulationState {
    pub time: f64,
    pub position: Vec3,
    pub velocity: Vec3,
    pub attitude: Quat,
    pub omega: Vec3,
    pub fuel: f64,
    pub rpm: f64,
    pub surfaces: [f64; 4],
    pub wheels: Vec3,
    pub friction: Vec3,
    pub contact_mode: bool,
    pub rng: u32,
    pub crashed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub systems: Option<SystemsState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flight_model: Option<FlightModelState>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TerrainSurface {
    Asphalt,
    Grass,
    Water,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TerrainQuality {
    Patched,
    Dem,
    Parent,
    Stale,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerrainSample {
    pub height_ellipsoid: f64,
    pub height_msl: f64,
    pub normal: Vec3,
    pub friction: f64,
    pub surface: TerrainSurface,
    pub quality: TerrainQuality,
    pub tile_key: String,
    pub patch_hash: String,
}
/// Reads of a published surface must never perform IO or wait for tile decode.
pub trait TerrainSampler: std::fmt::Debug + Send + Sync {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample;
    fn geoid(&self, lat: f64, lon: f64) -> f64;
    fn ready(&self, lat: f64, lon: f64) -> bool;
    /// The ground's ellipsoid height, `sample`'s `height_ellipsoid` bit for bit, where that is
    /// finite and its quality isn't `Stale`; None otherwise. For drawing, which lays a great many
    /// points and needs only their heights: a sampler may skip the normal and the rest of
    /// `sample` here, and the default doesn't.
    fn ellipsoid_height(&self, lat: f64, lon: f64) -> Option<f64> {
        let sample = self.sample(lat, lon);
        (sample.quality != TerrainQuality::Stale && sample.height_ellipsoid.is_finite())
            .then_some(sample.height_ellipsoid)
    }
    /// `sample`'s `height_ellipsoid` and `quality`, bit for bit. For placing things on the
    /// ground, which reads a great many points and needs only those two: a sampler may skip the
    /// normal and the rest of `sample` here, and the default doesn't
    /// (docs/design/m8-kit-placement.md).
    fn height_and_quality(&self, lat: f64, lon: f64) -> (f64, TerrainQuality) {
        let sample = self.sample(lat, lon);
        (sample.height_ellipsoid, sample.quality)
    }
    /// Optional: one value for everything a sample anywhere in the box `[south, west, north,
    /// east]` (radians), its normal included, can read. Two surfaces with equal values sample
    /// alike throughout the box, so a drawing laid on one needn't be laid again on the other.
    /// None, the default, promises nothing.
    fn content_over(&self, _bounds: [f64; 4]) -> Option<u64> {
        None
    }
    /// Optional immutable material detail for the opt-in ground model. Existing callers and
    /// samplers retain their canonical TerrainSample and legacy replay identity unchanged.
    /// Explicit material selection requires its own complete replay identity.
    fn contact_material(&self, _lat: f64, _lon: f64) -> Option<ContactMaterialSample> {
        None
    }
    /// Optional: the nearest change of contact material within 8 m, for the opt-in ground
    /// model's roughness blend. None, the default, where there's none or the sampler doesn't
    /// know: the roughness then steps where the material does.
    fn contact_material_edge(&self, _lat: f64, _lon: f64) -> Option<ContactMaterialEdge> {
        None
    }
    /// Stable SHA-256 hex identity covering every datum that can influence this sample.
    /// Implementations must be immutable for a complete simulation tick. None means
    /// exact replay cannot be promised for this point or its interpolation neighbours.
    fn replay_identity(&self, _lat: f64, _lon: f64) -> Option<String> {
        None
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    pub wind_direction: f64,
    pub wind_speed: f64,
    pub gust: f64,
    pub turbulence: f64,
    pub temperature_delta: f64,
    pub qnh: f64,
    pub visibility: f64,
    pub cloud_base: f64,
    pub cloud_coverage: f64,
}
impl Default for Weather {
    fn default() -> Self {
        Self {
            wind_direction: 270.0,
            wind_speed: 0.0,
            gust: 0.0,
            turbulence: 0.0,
            temperature_delta: 0.0,
            qnh: 1013.25,
            visibility: 50000.0,
            cloud_base: 1800.0,
            cloud_coverage: 0.18,
        }
    }
}
pub fn standard_weather() -> Weather {
    Weather::default()
}
#[derive(Debug, Clone)]
pub struct EnvironmentSnapshot {
    pub terrain: Arc<dyn TerrainSampler>,
    pub weather: Weather,
    pub utc: f64,
    pub turbulence_seed: u32,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Atmosphere {
    pub pressure: f64,
    pub temperature: f64,
    pub density: f64,
    pub sound_speed: f64,
    pub viscosity: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForceResult {
    pub force: Vec3,
    pub moment: Vec3,
    pub mass: f64,
    pub cg: Vec3,
    pub inertia: Mat3,
    pub tas: f64,
    pub alpha: f64,
    pub beta: f64,
    pub dynamic_pressure: f64,
    pub stall: f64,
    pub thrust: f64,
    pub fuel_flow: f64,
    pub rpm_derivative: f64,
    pub gear_loads: Vec3,
    pub wheel_derivatives: Vec3,
    pub friction_derivatives: Vec3,
    pub friction_rates: Vec3,
    pub friction_targets: Vec3,
    pub agl: f64,
    pub atmosphere: Atmosphere,
    pub wind: Vec3,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SensorFrame {
    pub time: f64,
    pub utc: f64,
    pub location: Geodetic,
    pub msl: f64,
    pub agl: f64,
    pub ias: f64,
    pub tas: f64,
    pub mach: f64,
    pub ground_speed: f64,
    pub altitude_indicated: f64,
    pub pressure_altitude: f64,
    pub vertical_speed: f64,
    pub roll: f64,
    pub pitch: f64,
    pub heading: f64,
    pub track: f64,
    pub roll_rate: f64,
    pub pitch_rate: f64,
    pub yaw_rate: f64,
    pub alpha: f64,
    pub beta: f64,
    /// The side force's angle from the aircraft's up, radians: positive where the airframe is
    /// pushed to the right, as right rudder in level flight pushes it. The slip ball, a loose mass,
    /// goes the other way.
    pub slip: f64,
    pub load_factor: f64,
    pub rpm: f64,
    pub fuel: f64,
    pub fuel_flow: f64,
    pub throttle: f64,
    pub flaps: f64,
    pub trim: f64,
    pub stall: f64,
    pub weight_on_wheels: bool,
    pub gear_loads: Vec3,
    pub valid: bool,
    pub crashed: bool,
    pub terrain_quality: TerrainQuality,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VerticalMode {
    Off,
    Altitude,
    VerticalSpeed,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Copy)]
#[serde(rename_all = "camelCase")]
pub struct AutopilotCommand {
    pub enabled: bool,
    pub heading_hold: bool,
    pub vertical_mode: VerticalMode,
    pub throttle_hold: bool,
    pub heading: f64,
    pub altitude: f64,
    pub vertical_speed: f64,
    pub airspeed: f64,
    /// The line it follows in place of the heading and, with a slope, of the vertical mode. Absent
    /// from the encoding without one, so that recordings from before there were any keep their bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<Guide>,
}
/// A line over the ground for the autopilot to follow (docs/design/m8-autopilot-nav-approach.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Copy)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Guide {
    /// A point on it, radians.
    pub latitude: f64,
    pub longitude: f64,
    /// The true course along it there, degrees.
    pub course: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slope: Option<Slope>,
}
/// A guide's way down.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Copy)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Slope {
    /// Where it meets the ground, metres along the line from the guide's point.
    pub along: f64,
    /// Its height over the sea there, metres.
    pub elevation: f64,
    /// Degrees.
    pub angle: f64,
}
impl Default for AutopilotCommand {
    fn default() -> Self {
        Self {
            enabled: false,
            heading_hold: false,
            vertical_mode: VerticalMode::Off,
            throttle_hold: false,
            heading: 0.0,
            altitude: 1000.0,
            vertical_speed: 0.0,
            airspeed: 51.4444,
            guide: None,
        }
    }
}
pub fn autopilot_off() -> AutopilotCommand {
    AutopilotCommand::default()
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightContext {
    pub airport: String,
    pub runway: String,
    pub weather: Weather,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulationSnapshot {
    pub state: SimulationState,
    pub sensors: SensorFrame,
    pub controls: Controls,
    pub autopilot: AutopilotCommand,
    pub paused: bool,
    pub sequence: u64,
    pub step_cost: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<FlightContext>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub systems: Option<SystemsFrame>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flight_model: Option<FlightModelFrame>,
}
