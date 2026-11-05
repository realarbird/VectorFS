//! Authored Stage A engineering estimates, not manufacturer calibration data.
use super::*;
use std::collections::BTreeMap;
use vfs_core::types::{Provenance, ProvenanceStatus};

pub fn trainer_definition() -> SystemsDefinition {
    let temperature = |idle_delta_k, rated_delta_k, heat_time_s, cool_time_s, warm_k| TemperatureDefinition {
        idle_delta_k,
        rated_delta_k,
        heat_time_s,
        cool_time_s,
        airspeed_cooling_per_mps: 0.003,
        warm_k,
    };
    SystemsDefinition {
        schema_version: SYSTEMS_SCHEMA_VERSION,
        model_id: MODEL_ID.to_owned(),
        revision: 1,
        engine: PistonDefinition {
            induction: InductionKind::FuelInjected,
            mixture: MixtureDefinition {
                cutoff: 0.05,
                reference: 1.0,
                points: vec![
                    MixturePoint { command: 0.0, power_factor: 0.0, fuel_factor: 0.0, egt_delta_k: -600.0 },
                    MixturePoint { command: 0.05, power_factor: 0.0, fuel_factor: 0.0, egt_delta_k: -600.0 },
                    MixturePoint { command: 0.55, power_factor: 0.75, fuel_factor: 0.65, egt_delta_k: -50.0 },
                    MixturePoint { command: 0.75, power_factor: 1.02, fuel_factor: 0.85, egt_delta_k: 60.0 },
                    MixturePoint { command: 1.0, power_factor: 1.0, fuel_factor: 1.0, egt_delta_k: 0.0 },
                ],
            },
            ignition: IgnitionDefinition {
                left_power_factor: 0.96,
                right_power_factor: 0.97,
                starting_magnetos: MagnetoPosition::Left,
            },
            starter: StarterDefinition {
                rated_voltage_v: 24.0,
                stall_current_a: 150.0,
                stall_torque_nm: 50.0,
                free_rpm: 500.0,
                minimum_voltage_v: 16.0,
                maximum_engage_rpm: 500.0,
                catch_rpm: 180.0,
                sustain_rpm: 300.0,
                catch_time_s: 0.2,
            },
            manifold: ManifoldDefinition {
                idle_pressure_ratio: 0.3,
                open_pressure_ratio: 0.95,
                response_time_s: 0.2,
            },
            thermal: EngineThermalDefinition {
                egt: temperature(500.0, 800.0, 2.0, 8.0, 1050.0),
                cht: temperature(100.0, 250.0, 60.0, 120.0, 450.0),
                oil: temperature(50.0, 100.0, 180.0, 240.0, 360.0),
            },
            oil: OilPressureDefinition {
                rated_rpm: 1000.0,
                rated_temperature_k: 360.0,
                rated_pressure_pa: 400000.0,
                relief_pressure_pa: 600000.0,
                temperature_factor_per_k: 0.005,
                response_time_s: 0.5,
            },
            warnings: EngineWarningDefinition {
                low_oil_pressure_pa: 150000.0,
                high_oil_temperature_k: 390.0,
                high_cht_k: 550.0,
            },
            // At 650 RPM and ISA sea-level density, static prop load plus friction is 38.76 N m.
            // This estimated floor acts only below idle_rpm; nominal cruise is unchanged.
            idle_rpm: 650.0,
            idle_torque_nm: 39.0,
            carb_heat_power_factor: 1.0,
            carb_heat_delta_k: 0.0,
        },
        fuel: FuelSystemDefinition {
            tanks: vec![
                FuelTankDefinition {
                    id: "left".into(),
                    capacity_kg: 72.0,
                    initial_fraction: 0.5,
                    low_quantity_kg: 10.0,
                },
                FuelTankDefinition {
                    id: "right".into(),
                    capacity_kg: 72.0,
                    initial_fraction: 0.5,
                    low_quantity_kg: 10.0,
                },
            ],
            selectors: vec![
                FuelSelectorDefinition { id: "both".into(), slot: 0, tank_mask: 3 },
                FuelSelectorDefinition { id: "left".into(), slot: 1, tank_mask: 1 },
                FuelSelectorDefinition { id: "right".into(), slot: 2, tank_mask: 2 },
                FuelSelectorDefinition { id: "off".into(), slot: 3, tank_mask: 0 },
            ],
            gravity_pressure_pa: 5000.0,
            engine_pump_pressure_pa: 30000.0,
            engine_pump_full_rpm: 800.0,
            auxiliary_pump_pressure_pa: 30000.0,
            minimum_feed_pressure_pa: 2000.0,
            line_response_time_s: 0.2,
        },
        electrical: ElectricalSystemDefinition {
            battery: BatteryDefinition {
                nominal_voltage_v: 24.0,
                discharged_voltage_v: 21.0,
                capacity_c: 126000.0,
                internal_resistance_ohm: 0.03,
                maximum_charge_current_a: 15.0,
                charge_efficiency: 0.9,
                contactor_power_w: 5.0,
            },
            alternator: AlternatorDefinition {
                regulated_voltage_v: 28.1,
                maximum_current_a: 60.0,
                cut_in_rpm: 850.0,
                cut_out_rpm: 750.0,
                minimum_field_voltage_v: 16.0,
                field_power_w: 25.0,
            },
            circuits: vec![],
            loads: vec![
                ElectricalLoadDefinition {
                    id: "starter".into(),
                    slot: 0,
                    bus: ElectricalBus::Main,
                    circuit: None,
                    consumer: ElectricalLoadKind::Starter,
                },
                ElectricalLoadDefinition {
                    id: "alt_field".into(),
                    slot: 1,
                    bus: ElectricalBus::Main,
                    circuit: None,
                    consumer: ElectricalLoadKind::AlternatorField,
                },
                ElectricalLoadDefinition {
                    id: "fuel_pump".into(),
                    slot: 2,
                    bus: ElectricalBus::Main,
                    circuit: None,
                    consumer: ElectricalLoadKind::AuxiliaryFuelPump { power_w: 60.0 },
                },
            ],
            avionics_minimum_voltage_v: 20.0,
            low_voltage_v: 25.0,
        },
        lighting: None,
        vacuum: None,
        pitot_static: None,
        running_controls: SystemsControls {
            engine: EngineControls { mixture: 1.0, magnetos: MagnetoPosition::Both, carb_heat: 0.0 },
            fuel: FuelControls { selector: 0, shutoff: false, auxiliary_pump: false },
            electrical: ElectricalControls {
                master_battery: true,
                master_alternator: true,
                avionics_master: false,
                pitot_heat: false,
                breakers_closed: 0,
            },
            lights: LightingControls { switches_on: 0, dimmers: [0.0; 4] },
            alternate_static: false,
            parking_brake: false,
        },
        provenance: BTreeMap::from([(
            "stage-a".into(),
            Provenance {
                source: "Original VectorFS Stage A engineering model".into(),
                method: concat!(
                    "Estimated mixture, ignition, starter, thermal, fuel and electrical parameters. The ",
                    "idle floor balances the original static prop and friction load near 650 RPM. Oil ",
                    "pump pressure saturates by 1000 RPM. Nominal cruise torque/fuel expressions retain ",
                    "the legacy fit; no manufacturer start/temperature calibration. Breakers, avionics ",
                    "supply, lighting and instruments await later stages.",
                )
                .into(),
                status: ProvenanceStatus::Estimated,
            },
        )]),
    }
}
