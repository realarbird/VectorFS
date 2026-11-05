//! Aircraft systems contracts: commands, authored parameters, resumable state and panel outputs.
//!
//! All dimensional values are SI except shaft RPM and normalized commands. Definitions and state
//! are plain data; validation, initialization and time integration belong to `vfs-sim`. Collection
//! limits, references, masks and finite numeric bounds must be checked before accepting a definition
//! or replacing live state. No renderer, clock, random source or IO service belongs in these types.

use crate::types::Provenance;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SYSTEMS_SCHEMA_VERSION: u32 = 1;
pub const MAX_FUEL_TANKS: usize = 8;
pub const MAX_FUEL_SELECTORS: usize = 8;
pub const MAX_MIXTURE_POINTS: usize = 16;
pub const MAX_SYSTEM_ID_BYTES: usize = 64;
pub const MAX_CIRCUITS: usize = 64;
pub const MAX_ELECTRICAL_LOADS: usize = 64;
pub const MAX_LIGHT_SWITCHES: usize = 64;
pub const LIGHT_DIMMER_COUNT: usize = 4;

/// The normal spawn keeps today's running aircraft. Cold-and-dark must be requested explicitly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemsInitialCondition {
    #[default]
    Running,
    ColdAndDark,
}

/// The ignition key's authored detent order. START is held; the input layer releases it to BOTH.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MagnetoPosition {
    Off,
    Right,
    Left,
    Both,
    Start,
}

/// Typed system commands. Missing `Controls.systems` resolves to a definition's running commands;
/// the legacy aircraft keeps its original running behavior. This is Copy like flight controls.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemsControls {
    pub engine: EngineControls,
    pub fuel: FuelControls,
    pub electrical: ElectricalControls,
    pub lights: LightingControls,
    pub alternate_static: bool,
    pub parking_brake: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineControls {
    /// 0 is idle cut-off; 1 is full rich.
    pub mixture: f64,
    pub magnetos: MagnetoPosition,
    /// 0..=1; nonzero requires a carbureted definition. The fuel-injected trainer has no knob.
    pub carb_heat: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FuelControls {
    /// A stable selector slot, not the index of a label in a UI menu.
    pub selector: u8,
    /// True CLOSES the fuel valve, matching `fuel.shutoff`.
    pub shutoff: bool,
    pub auxiliary_pump: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElectricalControls {
    pub master_battery: bool,
    pub master_alternator: bool,
    pub avionics_master: bool,
    pub pitot_heat: bool,
    /// A set bit means commanded CLOSED/pushed in. A tripped breaker may still be commanded closed.
    /// Bits are `CircuitDefinition.slot`, never collection iteration order.
    pub breakers_closed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LightingControls {
    /// Set bits request lights on; a dead circuit still leaves them dark.
    pub switches_on: u64,
    /// Normalized panel, glareshield, radio and pedestal settings, in that order.
    pub dimmers: [f64; LIGHT_DIMMER_COUNT],
}

/// One supported fixed-pitch piston installation. The aircraft's existing power, engine-loss and
/// propeller parameters remain the nominal propulsion reference. Changing any parameter or feature
/// changes the aircraft digest. Absent later systems are unavailable, not fabricated healthy values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemsDefinition {
    pub schema_version: u32,
    pub model_id: String,
    /// Author's parameter revision; distinct from the serialized schema version.
    pub revision: u32,
    pub engine: PistonDefinition,
    pub fuel: FuelSystemDefinition,
    pub electrical: ElectricalSystemDefinition,
    pub lighting: Option<LightingDefinition>,
    pub vacuum: Option<VacuumDefinition>,
    pub pitot_static: Option<PitotStaticDefinition>,
    pub running_controls: SystemsControls,
    pub provenance: BTreeMap<String, Provenance>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InductionKind {
    FuelInjected,
    Carbureted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PistonDefinition {
    pub induction: InductionKind,
    pub mixture: MixtureDefinition,
    pub ignition: IgnitionDefinition,
    pub starter: StarterDefinition,
    pub manifold: ManifoldDefinition,
    pub thermal: EngineThermalDefinition,
    pub oil: OilPressureDefinition,
    pub warnings: EngineWarningDefinition,
    pub idle_rpm: f64,
    /// Systems idling parameter; must not refit the legacy nominal propulsion expressions.
    pub idle_torque_nm: f64,
    /// Carbureted installations only: full-heat power factor and induction-temperature rise.
    pub carb_heat_power_factor: f64,
    pub carb_heat_delta_k: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MixtureDefinition {
    pub cutoff: f64,
    /// The nominal reference command has unity power and fuel factors.
    pub reference: f64,
    /// Finite, strictly increasing commands in 0..=1, including reference and cut-off.
    pub points: Vec<MixturePoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MixturePoint {
    pub command: f64,
    pub power_factor: f64,
    pub fuel_factor: f64,
    /// EGT change from the nominal combustion temperature, in kelvin.
    pub egt_delta_k: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IgnitionDefinition {
    pub left_power_factor: f64,
    pub right_power_factor: f64,
    /// Left, Right or Both; Off and Start are not valid starting-magneto configurations.
    pub starting_magnetos: MagnetoPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StarterDefinition {
    pub rated_voltage_v: f64,
    pub stall_current_a: f64,
    pub stall_torque_nm: f64,
    pub free_rpm: f64,
    pub minimum_voltage_v: f64,
    pub maximum_engage_rpm: f64,
    pub catch_rpm: f64,
    pub sustain_rpm: f64,
    pub catch_time_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ManifoldDefinition {
    pub idle_pressure_ratio: f64,
    pub open_pressure_ratio: f64,
    pub response_time_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemperatureDefinition {
    pub idle_delta_k: f64,
    pub rated_delta_k: f64,
    pub heat_time_s: f64,
    pub cool_time_s: f64,
    pub airspeed_cooling_per_mps: f64,
    /// Initial running temperature, K. Cold-and-dark uses ambient instead.
    pub warm_k: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineThermalDefinition {
    pub egt: TemperatureDefinition,
    pub cht: TemperatureDefinition,
    pub oil: TemperatureDefinition,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OilPressureDefinition {
    pub rated_rpm: f64,
    pub rated_temperature_k: f64,
    pub rated_pressure_pa: f64,
    pub relief_pressure_pa: f64,
    pub temperature_factor_per_k: f64,
    pub response_time_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineWarningDefinition {
    pub low_oil_pressure_pa: f64,
    pub high_oil_temperature_k: f64,
    pub high_cht_k: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FuelSystemDefinition {
    /// Tank bit/index order is stable and part of the digest; at most MAX_FUEL_TANKS.
    pub tanks: Vec<FuelTankDefinition>,
    pub selectors: Vec<FuelSelectorDefinition>,
    pub gravity_pressure_pa: f64,
    pub engine_pump_pressure_pa: f64,
    pub engine_pump_full_rpm: f64,
    pub auxiliary_pump_pressure_pa: f64,
    pub minimum_feed_pressure_pa: f64,
    pub line_response_time_s: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FuelTankDefinition {
    pub id: String,
    pub capacity_kg: f64,
    /// Share of the supplied initial fuel, not share of capacity; fractions sum to one.
    pub initial_fraction: f64,
    pub low_quantity_kg: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FuelSelectorDefinition {
    pub id: String,
    pub slot: u8,
    /// A set bit selects the corresponding tank index; zero means OFF where installed.
    pub tank_mask: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElectricalSystemDefinition {
    pub battery: BatteryDefinition,
    pub alternator: AlternatorDefinition,
    /// Stable slot order, unique IDs/slots; validate parent references and reject cycles.
    pub circuits: Vec<CircuitDefinition>,
    /// At most MAX_ELECTRICAL_LOADS with distinct slots. Starter and field currents come from
    /// their physical definitions, not a duplicate constant-watt load.
    pub loads: Vec<ElectricalLoadDefinition>,
    pub avionics_minimum_voltage_v: f64,
    pub low_voltage_v: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BatteryDefinition {
    pub nominal_voltage_v: f64,
    pub discharged_voltage_v: f64,
    pub capacity_c: f64,
    pub internal_resistance_ohm: f64,
    pub maximum_charge_current_a: f64,
    pub charge_efficiency: f64,
    pub contactor_power_w: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AlternatorDefinition {
    pub regulated_voltage_v: f64,
    pub maximum_current_a: f64,
    pub cut_in_rpm: f64,
    pub cut_out_rpm: f64,
    pub minimum_field_voltage_v: f64,
    pub field_power_w: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ElectricalBus {
    Main,
    Avionics,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CircuitDefinition {
    pub id: String,
    pub slot: u8,
    pub bus: ElectricalBus,
    pub parent: Option<u8>,
    pub breaker_rating_a: f64,
    /// Integral of excess current squared needed to trip, A^2 s.
    pub trip_i2t_a2_s: f64,
    pub cooling_time_s: f64,
    /// Normalized heat below which a new close edge may reset a cleared fault.
    pub reset_heat_fraction: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElectricalLoadDefinition {
    pub id: String,
    pub slot: u8,
    pub bus: ElectricalBus,
    /// None is an unbreakered consumer, still subject to its source/contactor and bus.
    pub circuit: Option<u8>,
    pub consumer: ElectricalLoadKind,
}

/// The demand source is typed; IDs and circuit assignments remain aircraft data. Starter demand
/// uses StarterDefinition, alternator-field demand uses AlternatorDefinition: count each once.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ElectricalLoadKind {
    Starter,
    AlternatorField,
    AuxiliaryFuelPump { power_w: f64 },
    PitotHeat { power_w: f64 },
    LightSwitch { slot: u8, power_w: f64 },
    LightDimmer { index: u8, power_w: f64 },
    FlapMotor { power_w: f64 },
    TurnCoordinator { power_w: f64 },
    Annunciators { power_w: f64 },
    Avionics { power_w: f64 },
    NavCom { power_w: f64 },
    Transponder { power_w: f64 },
    Autopilot { standby_power_w: f64, active_power_w: f64 },
    Constant { power_w: f64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LightingDefinition {
    pub switches: Vec<LightSwitchDefinition>,
    pub dimmers: Vec<LightDimmerDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LightSwitchDefinition {
    /// For example beacon or landing; binds to the interaction map without a fixed bit index.
    pub id: String,
    pub slot: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LightDimmerDefinition {
    pub id: String,
    /// Panel=0, glareshield=1, radio=2, pedestal=3, matching LightingControls.dimmers.
    pub index: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VacuumDefinition {
    pub full_rpm: f64,
    pub rated_suction_pa: f64,
    pub maximum_suction_pa: f64,
    pub rise_time_s: f64,
    pub decay_time_s: f64,
    pub gyro_minimum_suction_pa: f64,
    pub low_warning_pa: f64,
    pub high_warning_pa: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PitotStaticDefinition {
    pub line_response_time_s: f64,
    pub alternate_static_offset_pa: f64,
    pub heater_rise_time_s: f64,
    pub heater_cooling_time_s: f64,
    pub heater_delta_k: f64,
}

/// Complete resumable memory. Runtime validation requires state for every installed modeled
/// group and rejects state for an absent definition. Snapshot reads never advance these fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemsState {
    pub engine: EngineSystemState,
    pub fuel: FuelSystemState,
    pub electrical: ElectricalSystemState,
    pub vacuum: Option<VacuumState>,
    pub pitot_static: Option<PitotStaticState>,
    pub faults: SystemsFaults,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineSystemState {
    pub combusting: bool,
    pub starter_engaged: bool,
    pub crank_time_s: f64,
    pub manifold_pressure_pa: f64,
    pub egt_k: f64,
    pub cht_k: f64,
    pub oil_temperature_k: f64,
    pub oil_pressure_pa: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FuelSystemState {
    /// Masses of the first N-1 tanks, in definition order; the final tank is the existing
    /// SimulationState.fuel minus their sum. RPM and total fuel are never integrated twice.
    pub tank_masses_kg: Vec<f64>,
    pub feed_pressure_pa: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElectricalSystemState {
    pub battery_charge_c: f64,
    pub main_bus_v: f64,
    pub alternator_online: bool,
    /// One entry per installed circuit, sorted by slot. Empty only with no installed circuits.
    pub circuits: Vec<CircuitState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CircuitState {
    pub slot: u8,
    pub heat_a2_s: f64,
    pub tripped: bool,
    pub previous_command_closed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VacuumState {
    /// Suction is a positive pressure differential, not absolute pressure.
    pub suction_pa: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PitotStaticState {
    /// Absolute line pressures, including any pressure trapped by a blockage.
    pub pitot_pressure_pa: f64,
    pub static_pressure_pa: f64,
    pub previous_static_pressure_pa: f64,
    pub heater_temperature_k: f64,
}

/// Explicit deterministic failures. Flight-time changes must be tick-recorded by the sim; no
/// render-time random failures or inferred cloud icing enter through this plain payload.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemsFaults {
    pub battery_failed: bool,
    pub alternator_failed: bool,
    pub starter_failed: bool,
    pub left_magneto_failed: bool,
    pub right_magneto_failed: bool,
    pub engine_fuel_pump_failed: bool,
    pub auxiliary_fuel_pump_failed: bool,
    pub vacuum_failed: bool,
    pub pitot_inlet_blocked: bool,
    pub pitot_drain_blocked: bool,
    pub static_port_blocked: bool,
    /// A short at each set circuit slot, rather than a request to bypass its breaker.
    pub shorted_circuits: u64,
}

/// Authoritative physical readings for the panel. Avionics may apply display lag and unit
/// conversion, but must not recalculate combustion, fuel, electrical supply or line pressure.
/// Optional groups distinguish unavailable systems from a modeled system reading zero.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemsFrame {
    pub controls: SystemsControls,
    pub engine: EngineFrame,
    pub fuel: FuelFrame,
    pub electrical: ElectricalFrame,
    pub lighting: Option<LightingFrame>,
    pub vacuum: Option<VacuumFrame>,
    pub pitot_static: Option<PitotStaticFrame>,
    pub annunciators: AnnunciatorConditions,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineFrame {
    /// Copied from SimulationState.rpm, not a second shaft state.
    pub rpm: f64,
    pub manifold_pressure_pa: f64,
    pub egt_k: f64,
    pub cht_k: f64,
    pub oil_temperature_k: f64,
    pub oil_pressure_pa: f64,
    pub fuel_flow_kg_s: f64,
    pub combusting: bool,
    pub starter_engaged: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FuelFrame {
    pub tanks: Vec<FuelTankFrame>,
    /// Copied from SimulationState.fuel, not independently accumulated.
    pub total_kg: f64,
    pub feed_pressure_pa: f64,
    pub starved: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FuelTankFrame {
    pub id: String,
    pub quantity_kg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElectricalFrame {
    pub main_bus_v: f64,
    pub avionics_bus_v: Option<f64>,
    pub battery_charge_c: f64,
    /// Positive CHARGING; negative means the battery supplies the load.
    pub battery_current_a: f64,
    pub alternator_current_a: f64,
    pub load_current_a: f64,
    pub alternator_online: bool,
    pub circuits: Option<CircuitFrame>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CircuitFrame {
    pub commanded_closed: u64,
    pub tripped: u64,
    pub powered: u64,
    /// Slots of powered ElectricalLoadDefinition entries, not circuit slots.
    pub powered_loads: u64,
    pub flap_motor_powered: bool,
    pub autopilot_powered: bool,
    pub turn_coordinator_powered: bool,
    pub annunciators_powered: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LightingFrame {
    pub powered_switches: u64,
    pub effective_dimmers: [f64; LIGHT_DIMMER_COUNT],
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VacuumFrame {
    pub suction_pa: f64,
    pub gyro_supply_valid: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PitotStaticFrame {
    pub pitot_pressure_pa: f64,
    pub static_pressure_pa: f64,
    pub indicated_airspeed_mps: f64,
    pub pressure_altitude_m: f64,
    pub vertical_speed_mps: f64,
    pub airspeed_valid: bool,
    pub altitude_valid: bool,
    pub vertical_speed_valid: bool,
    pub heater_powered: bool,
}

/// Physical conditions, independent of warning-lamp power and the panel's bright/dim/test mode.
/// Optional vacuum conditions are unknown when that system is unavailable, not implicitly clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnnunciatorConditions {
    /// Tank-index bits, not selector slots.
    pub low_fuel_tanks: u8,
    pub low_oil_pressure: bool,
    pub high_oil_temperature: bool,
    pub high_cht: bool,
    pub low_voltage: bool,
    pub alternator_offline: bool,
    pub fuel_starvation: bool,
    pub starter_active: bool,
    pub stall: bool,
    pub low_vacuum: Option<bool>,
    pub high_vacuum: Option<bool>,
}
