//! Authored Stage A/B/C engineering estimates, not manufacturer calibration data.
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
    // Slots bind by ID, not TOML iteration order. Child avionics branches share the bus feed.
    let circuits = [
        ("alt_field", 5.0),
        ("warn_annun", 5.0),
        ("fuel_pump", 5.0),
        ("beacon_strobe", 10.0),
        ("ldg_light", 15.0),
        ("nav_lights", 5.0),
        ("inst_lights", 5.0),
        ("pitot_heat", 15.0),
        ("flaps", 15.0),
        ("turn_coord", 5.0),
        ("avionics", 15.0),
        ("nav_com1", 10.0),
        ("xpdr", 5.0),
        ("autopilot", 5.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(slot, (id, rating))| CircuitDefinition {
        id: id.into(),
        slot: slot as u8,
        bus: if slot >= 10 { ElectricalBus::Avionics } else { ElectricalBus::Main },
        parent: (slot > 10).then_some(10),
        breaker_rating_a: rating,
        trip_i2t_a2_s: rating * rating * 2.0,
        cooling_time_s: 10.0,
        reset_heat_fraction: 0.25,
    })
    .collect();
    let loads = [
        ("starter", None, ElectricalLoadKind::Starter),
        ("alt_field", Some(0), ElectricalLoadKind::AlternatorField),
        ("fuel_pump", Some(2), ElectricalLoadKind::AuxiliaryFuelPump { power_w: 60.0 }),
        ("warn_annun", Some(1), ElectricalLoadKind::Annunciators { power_w: 12.0 }),
        ("beacon", Some(3), ElectricalLoadKind::LightSwitch { slot: 0, power_w: 12.0 }),
        ("landing", Some(4), ElectricalLoadKind::LightSwitch { slot: 1, power_w: 100.0 }),
        ("taxi", Some(4), ElectricalLoadKind::LightSwitch { slot: 2, power_w: 50.0 }),
        ("nav", Some(5), ElectricalLoadKind::LightSwitch { slot: 3, power_w: 30.0 }),
        ("strobe", Some(3), ElectricalLoadKind::LightSwitch { slot: 4, power_w: 36.0 }),
        ("panel", Some(6), ElectricalLoadKind::LightDimmer { index: 0, power_w: 15.0 }),
        ("glareshield", Some(6), ElectricalLoadKind::LightDimmer { index: 1, power_w: 10.0 }),
        ("radio", Some(6), ElectricalLoadKind::LightDimmer { index: 2, power_w: 10.0 }),
        ("pedestal", Some(6), ElectricalLoadKind::LightDimmer { index: 3, power_w: 5.0 }),
        ("pitot_heat", Some(7), ElectricalLoadKind::PitotHeat { power_w: 120.0 }),
        ("flaps", Some(8), ElectricalLoadKind::FlapMotor { power_w: 180.0 }),
        ("turn_coord", Some(9), ElectricalLoadKind::TurnCoordinator { power_w: 12.0 }),
        ("avionics", Some(10), ElectricalLoadKind::Avionics { power_w: 24.0 }),
        ("nav_com1", Some(11), ElectricalLoadKind::NavCom { power_w: 48.0 }),
        ("xpdr", Some(12), ElectricalLoadKind::Transponder { power_w: 24.0 }),
        (
            "autopilot",
            Some(13),
            ElectricalLoadKind::Autopilot { standby_power_w: 18.0, active_power_w: 72.0 },
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(slot, (id, circuit, consumer))| ElectricalLoadDefinition {
        id: id.into(),
        slot: slot as u8,
        bus: if circuit.is_some_and(|slot| slot >= 10) {
            ElectricalBus::Avionics
        } else {
            ElectricalBus::Main
        },
        circuit,
        consumer,
    })
    .collect();
    SystemsDefinition {
        schema_version: SYSTEMS_SCHEMA_VERSION,
        model_id: MODEL_ID.to_owned(),
        revision: 3,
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
                // About 800 °F at a closed-throttle idle and 1300 °F at full power, full rich. The
                // probe sits in the exhaust stack, so airspeed does not cool it.
                egt: TemperatureDefinition {
                    airspeed_cooling_per_mps: 0.0,
                    ..temperature(420.0, 700.0, 2.0, 8.0, 950.0)
                },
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
            circuits,
            loads,
            avionics_minimum_voltage_v: 20.0,
            low_voltage_v: 25.0,
        },
        lighting: Some(LightingDefinition {
            switches: ["beacon", "landing", "taxi", "nav", "strobe"]
                .into_iter()
                .enumerate()
                .map(|(slot, id)| LightSwitchDefinition { id: id.into(), slot: slot as u8 })
                .collect(),
            dimmers: ["panel", "glareshield", "radio", "pedestal"]
                .into_iter()
                .enumerate()
                .map(|(index, id)| LightDimmerDefinition { id: id.into(), index: index as u8 })
                .collect(),
        }),
        vacuum: Some(VacuumDefinition {
            full_rpm: 1700.0,
            rated_suction_pa: 5.0 * 3386.389,
            maximum_suction_pa: 6.5 * 3386.389,
            rise_time_s: 1.0,
            decay_time_s: 5.0,
            gyro_minimum_suction_pa: 2.5 * 3386.389,
            low_warning_pa: 3.8 * 3386.389,
            high_warning_pa: 6.0 * 3386.389,
        }),
        pitot_static: Some(PitotStaticDefinition {
            line_response_time_s: 0.3,
            alternate_static_offset_pa: -50.0,
            heater_rise_time_s: 20.0,
            heater_cooling_time_s: 60.0,
            heater_delta_k: 180.0,
        }),
        running_controls: SystemsControls {
            engine: EngineControls { mixture: 1.0, magnetos: MagnetoPosition::Both, carb_heat: 0.0 },
            fuel: FuelControls { selector: 0, shutoff: false, auxiliary_pump: false },
            electrical: ElectricalControls {
                master_battery: true,
                master_alternator: true,
                avionics_master: true,
                pitot_heat: false,
                breakers_closed: (1 << 14) - 1,
            },
            lights: LightingControls { switches_on: 0, dimmers: [0.0, 0.0, 0.75, 0.0] },
            alternate_static: false,
            parking_brake: false,
        },
        provenance: BTreeMap::from([
            (
                "stage-c".into(),
                Provenance {
                    source: "Original VectorFS Stage C engineering model".into(),
                    method: concat!(
                        "Estimated regulated 5 inHg vacuum at 1700 RPM, supply lag and validity thresholds; ",
                        "0.3 s pressure lines, -50 Pa alternate static offset and resistive pitot heater ",
                        "thermal lag. Explicit faults only; no cloud icing or inferred fault clearing. ",
                        "Compressible ideal pitot pressure and ISA pressure altitude. VSI is the pressure ",
                        "line ODE altitude derivative. No manufacturer instrument calibration."
                    )
                    .into(),
                    status: ProvenanceStatus::Estimated,
                },
            ),
            (
                "stage-a".into(),
                Provenance {
                    source: "Original VectorFS Stage A engineering model".into(),
                    method: concat!(
                        "Estimated mixture, ignition, starter, thermal, fuel and electrical parameters. The ",
                        "idle floor balances the original static prop and friction load near 650 RPM. Oil ",
                        "pump pressure saturates by 1000 RPM. Nominal cruise torque/fuel expressions retain ",
                        "the legacy fit; no manufacturer start/temperature calibration.",
                    )
                    .into(),
                    status: ProvenanceStatus::Estimated,
                },
            ),
            (
                "stage-b".into(),
                Provenance {
                    source: "Original VectorFS Stage B engineering model".into(),
                    method: concat!(
                        "Estimated cockpit circuit ratings, parent bus, resistive watt ratings, ",
                        "thermal breaker integral/cooling, voltage-scaled flap motor and lighting. Shorts ",
                        "draw ten times the circuit rating at nominal voltage. No manufacturer electrical ",
                        "calibration. Pitot heat is a resistive electrical load."
                    )
                    .into(),
                    status: ProvenanceStatus::Estimated,
                },
            ),
        ]),
    }
}
