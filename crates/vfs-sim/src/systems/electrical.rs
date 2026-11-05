use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) struct Supply {
    pub voltage: f64,
    pub battery_a: f64,
    pub alternator_a: f64,
    pub load_a: f64,
    pub online: bool,
    pub starter: bool,
    pub pump: bool,
}

/// A DC motor with winding resistance ratedV/stallA and linear back EMF.
pub(super) fn starter_current(rpm: f64, voltage: f64, st: StarterDefinition) -> f64 {
    max(0.0, voltage - st.rated_voltage_v * max(0.0, rpm) / st.free_rpm)
        / (st.rated_voltage_v / st.stall_current_a)
}
pub(super) fn starter_torque(rpm: f64, voltage: f64, st: StarterDefinition) -> f64 {
    st.stall_torque_nm * (starter_current(rpm, voltage, st) / st.stall_current_a)
}

/// Bounded monotone KCL solve. Watt ratings denote resistive loads at nominal battery voltage,
/// not unstable constant-power sources. A load never manufactures its own supply voltage.
/// Charge/discharge limits use the accepted substep duration, including the last fraction of SOC.
pub(super) fn supply(s: &SimulationState, c: SystemsControls, d: &SystemsDefinition, h: f64) -> Supply {
    let sys = s.systems.as_ref().expect("validated systems state");
    let b = d.electrical.battery;
    let a = d.electrical.alternator;
    let battery = c.electrical.master_battery && !sys.faults.battery_failed;
    let open_v =
        lerp(b.discharged_voltage_v, b.nominal_voltage_v, sys.electrical.battery_charge_c / b.capacity_c);
    let discharge_limit = if battery { sys.electrical.battery_charge_c / h } else { 0.0 };
    let charge_limit = if battery {
        min(
            b.maximum_charge_current_a,
            (b.capacity_c - sys.electrical.battery_charge_c)
                / max(h * b.charge_efficiency, f64::MIN_POSITIVE),
        )
    } else {
        0.0
    };
    let battery_current = |v: f64| {
        if battery {
            clamp((v - open_v) / b.internal_resistance_ohm, -discharge_limit, charge_limit)
        } else {
            0.0
        }
    };
    let has_field =
        d.electrical.loads.iter().any(|l| matches!(l.consumer, ElectricalLoadKind::AlternatorField));
    let field = c.electrical.master_alternator && !sys.faults.alternator_failed && has_field;
    let requested_starter = c.engine.magnetos == MagnetoPosition::Start
        && !sys.faults.starter_failed
        && s.rpm < d.engine.starter.maximum_engage_rpm;
    let pump_requested = c.fuel.auxiliary_pump && !sys.faults.auxiliary_fuel_pump_failed;
    let solve = |starter: bool, online: bool| {
        let load = |v: f64| {
            let mut watts = if battery { b.contactor_power_w } else { 0.0 };
            let mut current = 0.0;
            for l in &d.electrical.loads {
                match l.consumer {
                    ElectricalLoadKind::Starter if starter => {
                        current += starter_current(s.rpm, v, d.engine.starter)
                    }
                    ElectricalLoadKind::AlternatorField if field => watts += a.field_power_w,
                    ElectricalLoadKind::AuxiliaryFuelPump { power_w } if pump_requested => watts += power_w,
                    ElectricalLoadKind::Constant { power_w } => watts += power_w,
                    _ => {}
                }
            }
            current + watts * v / (b.nominal_voltage_v * b.nominal_voltage_v)
        };
        let hi = if online {
            a.regulated_voltage_v
        } else if discharge_limit > 0.0 {
            open_v
        } else {
            0.0
        };
        let mut lo = 0.0;
        let mut upper = hi;
        if !(online && load(hi) + battery_current(hi) <= a.maximum_current_a) {
            for _ in 0..64 {
                let mid = (lo + upper) / 2.0;
                if load(mid) + battery_current(mid) > if online { a.maximum_current_a } else { 0.0 } {
                    upper = mid;
                } else {
                    lo = mid;
                }
            }
        } else {
            lo = hi;
        }
        let v = (lo + upper) / 2.0;
        let battery_a = battery_current(v);
        let load_a = load(v);
        Supply {
            voltage: v,
            battery_a,
            alternator_a: if online { clamp(load_a + battery_a, 0.0, a.maximum_current_a) } else { 0.0 },
            load_a,
            online,
            starter,
            pump: pump_requested
                && v > 0.0
                && d.electrical
                    .loads
                    .iter()
                    .any(|l| matches!(l.consumer, ElectricalLoadKind::AuxiliaryFuelPump { .. })),
        }
    };
    let with_starter_limit = |online: bool| {
        let loaded = solve(requested_starter, online);
        if requested_starter && loaded.voltage < d.engine.starter.minimum_voltage_v {
            solve(false, online)
        } else {
            loaded
        }
    };
    let battery_only = with_starter_limit(false);
    // Evaluate excitation on an actually energized field path under load. An online alternator
    // can keep its own field after battery disconnect, but cannot bootstrap a cold dead bus.
    let excited = battery_only.voltage >= a.minimum_field_voltage_v
        || (sys.electrical.alternator_online && sys.electrical.main_bus_v >= a.minimum_field_voltage_v);
    let online = field
        && excited
        && s.rpm >= if sys.electrical.alternator_online { a.cut_out_rpm } else { a.cut_in_rpm };
    if !online {
        return battery_only;
    }
    let running = with_starter_limit(true);
    if running.voltage < a.minimum_field_voltage_v { battery_only } else { running }
}
