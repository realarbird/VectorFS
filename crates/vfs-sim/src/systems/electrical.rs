use super::*;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Demand {
    pub flaps: f64,
    pub autopilot: bool,
}
impl Demand {
    pub fn new(s: &SimulationState, c: &Controls, a: &AircraftDefinition, autopilot: bool) -> Self {
        Self {
            flaps: clamp(
                fdlibm::fabs(c.flaps * a.limits.flaps - s.surfaces[3])
                    / (crate::dynamics::FLAP_TIME_S * crate::dynamics::FLAP_MAX_RATE_RAD_S),
                0.0,
                1.0,
            ),
            autopilot,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Supply {
    pub voltage: f64,
    pub battery_a: f64,
    pub alternator_a: f64,
    pub load_a: f64,
    pub online: bool,
    pub starter: bool,
    pub pump: bool,
    pub avionics_v: Option<f64>,
    pub circuits: Option<CircuitFrame>,
    pub lighting: Option<LightingFrame>,
    pub powered_loads: u64,
    pub circuit_currents: [f64; MAX_CIRCUITS],
}

/// The entire parent path must be closed and untripped. Validation bounds acyclic paths at 64.
fn path_live(s: &SimulationState, c: SystemsControls, d: &SystemsDefinition, slot: u8) -> bool {
    let mut next = Some(slot);
    for _ in 0..MAX_CIRCUITS {
        let Some(slot) = next else { return true };
        let Some(circuit) = d.electrical.circuits.iter().find(|v| v.slot == slot) else { return false };
        let Some(memory) =
            s.systems.as_ref().and_then(|v| v.electrical.circuits.iter().find(|v| v.slot == slot))
        else {
            return false;
        };
        if c.electrical.breakers_closed & (1 << slot) == 0
            || memory.tripped
            || (circuit.bus == ElectricalBus::Avionics && !c.electrical.avionics_master)
        {
            return false;
        }
        next = circuit.parent;
    }
    next.is_none()
}
fn connected(
    s: &SimulationState,
    c: SystemsControls,
    d: &SystemsDefinition,
    l: &ElectricalLoadDefinition,
) -> bool {
    (l.bus == ElectricalBus::Main || c.electrical.avionics_master)
        && l.circuit.is_none_or(|slot| path_live(s, c, d, slot))
}
fn bus_powered(c: SystemsControls, d: &SystemsDefinition, bus: ElectricalBus, voltage: f64) -> bool {
    voltage > 0.0
        && (bus == ElectricalBus::Main
            || (c.electrical.avionics_master && voltage >= d.electrical.avionics_minimum_voltage_v))
}
pub(super) fn has_consumer(d: &SystemsDefinition, matches: impl Fn(ElectricalLoadKind) -> bool) -> bool {
    d.electrical.loads.iter().any(|l| matches(l.consumer))
}
pub(super) fn flap_gain(s: &SimulationState, c: SystemsControls, d: &SystemsDefinition) -> Option<f64> {
    let l = d.electrical.loads.iter().find(|l| matches!(l.consumer, ElectricalLoadKind::FlapMotor { .. }))?;
    let voltage = s.systems.as_ref().expect("validated systems").electrical.main_bus_v;
    Some(if connected(s, c, d, l) && bus_powered(c, d, l.bus, voltage) {
        clamp(voltage / d.electrical.battery.nominal_voltage_v, 0.0, 1.0)
    } else {
        0.0
    })
}

/// A reset is a fresh close edge after cooling and removal of the circuit's short. It never
/// bypasses the upstream path; a remaining downstream fault can trip the parent again.
pub(super) fn reset_edges(s: &mut SimulationState, c: SystemsControls, d: &SystemsDefinition) {
    let sys = s.systems.as_mut().expect("validated systems");
    for (m, spec) in sys.electrical.circuits.iter_mut().zip(&d.electrical.circuits) {
        let closed = c.electrical.breakers_closed & (1 << m.slot) != 0;
        if m.tripped
            && closed
            && !m.previous_command_closed
            && m.heat_a2_s <= spec.trip_i2t_a2_s * spec.reset_heat_fraction
            && sys.faults.shorted_circuits & (1 << m.slot) == 0
        {
            m.tripped = false;
        }
        m.previous_command_closed = closed;
    }
}
pub(super) fn finish_circuits(s: &mut SimulationState, d: &SystemsDefinition, power: Supply, h: f64) {
    let sys = s.systems.as_mut().expect("validated systems");
    for (m, spec) in sys.electrical.circuits.iter_mut().zip(&d.electrical.circuits) {
        let current = power.circuit_currents[usize::from(m.slot)];
        let excess = max(0.0, current * current - spec.breaker_rating_a * spec.breaker_rating_a);
        m.heat_a2_s =
            min(spec.trip_i2t_a2_s, m.heat_a2_s * fdlibm::exp(-h / spec.cooling_time_s) + excess * h);
        if m.heat_a2_s >= spec.trip_i2t_a2_s {
            m.tripped = true;
        }
    }
}

/// A DC motor with winding resistance ratedV/stallA and linear back EMF.
pub(super) fn starter_current(rpm: f64, voltage: f64, st: StarterDefinition) -> f64 {
    max(0.0, voltage - st.rated_voltage_v * max(0.0, rpm) / st.free_rpm)
        / (st.rated_voltage_v / st.stall_current_a)
}
pub(super) fn starter_torque(rpm: f64, voltage: f64, st: StarterDefinition) -> f64 {
    st.stall_torque_nm * (starter_current(rpm, voltage, st) / st.stall_current_a)
}
fn watts(
    kind: ElectricalLoadKind,
    c: SystemsControls,
    demand: Demand,
    field: bool,
    pump: bool,
    a: AlternatorDefinition,
) -> f64 {
    match kind {
        ElectricalLoadKind::AlternatorField if field => a.field_power_w,
        ElectricalLoadKind::AuxiliaryFuelPump { power_w } if pump => power_w,
        ElectricalLoadKind::PitotHeat { power_w } if c.electrical.pitot_heat => power_w,
        ElectricalLoadKind::LightSwitch { slot, power_w } if c.lights.switches_on & (1 << slot) != 0 => {
            power_w
        }
        ElectricalLoadKind::LightDimmer { index, power_w } => power_w * c.lights.dimmers[usize::from(index)],
        ElectricalLoadKind::FlapMotor { power_w } => power_w * demand.flaps,
        ElectricalLoadKind::Autopilot { standby_power_w, active_power_w } => {
            if demand.autopilot {
                active_power_w
            } else {
                standby_power_w
            }
        }
        ElectricalLoadKind::Constant { power_w }
        | ElectricalLoadKind::Annunciators { power_w }
        | ElectricalLoadKind::TurnCoordinator { power_w }
        | ElectricalLoadKind::Avionics { power_w }
        | ElectricalLoadKind::NavCom { power_w }
        | ElectricalLoadKind::Transponder { power_w } => power_w,
        _ => 0.0,
    }
}
fn add_to_path(currents: &mut [f64; MAX_CIRCUITS], d: &SystemsDefinition, mut slot: Option<u8>, amps: f64) {
    for _ in 0..MAX_CIRCUITS {
        let Some(i) = slot else { return };
        currents[usize::from(i)] += amps;
        slot = d.electrical.circuits.iter().find(|v| v.slot == i).and_then(|v| v.parent);
    }
}

/// Bounded monotone KCL solve. Watts are resistive ratings at nominal battery voltage. Avionics
/// loads remain resistive in brownout; the minimum voltage gates device validity, not the solve.
/// A short is an Estimated shunt drawing 10x its breaker rating at nominal voltage. Every child
/// current also heats every parent. Contactors/paths are fixed throughout a solve, avoiding
/// self-powered loads and non-monotone brownout oscillation.
pub(super) fn supply(
    s: &SimulationState,
    c: SystemsControls,
    d: &SystemsDefinition,
    h: f64,
    demand: Demand,
) -> Supply {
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
    let mut live_loads = 0_u64;
    let mut live_circuits = 0_u64;
    for l in &d.electrical.loads {
        if connected(s, c, d, l) {
            live_loads |= 1 << l.slot;
        }
    }
    for spec in &d.electrical.circuits {
        if path_live(s, c, d, spec.slot) {
            live_circuits |= 1 << spec.slot;
        }
    }
    let has_live = |matches: fn(ElectricalLoadKind) -> bool| {
        d.electrical.loads.iter().any(|l| live_loads & (1 << l.slot) != 0 && matches(l.consumer))
    };
    let field = c.electrical.master_alternator
        && !sys.faults.alternator_failed
        && has_live(|k| matches!(k, ElectricalLoadKind::AlternatorField));
    let requested_starter = c.engine.magnetos == MagnetoPosition::Start
        && !sys.faults.starter_failed
        && s.rpm < d.engine.starter.maximum_engage_rpm
        && has_live(|k| matches!(k, ElectricalLoadKind::Starter));
    let pump_requested = c.fuel.auxiliary_pump
        && !sys.faults.auxiliary_fuel_pump_failed
        && has_live(|k| matches!(k, ElectricalLoadKind::AuxiliaryFuelPump { .. }));
    let solve = |starter: bool, online: bool| {
        let load = |v: f64| {
            let mut watts_total = if battery { b.contactor_power_w } else { 0.0 };
            let mut current = 0.0;
            for l in &d.electrical.loads {
                if live_loads & (1 << l.slot) == 0 {
                    continue;
                }
                if matches!(l.consumer, ElectricalLoadKind::Starter) && starter {
                    current += starter_current(s.rpm, v, d.engine.starter);
                } else {
                    watts_total += watts(l.consumer, c, demand, field, pump_requested, a);
                }
            }
            for spec in &d.electrical.circuits {
                if live_circuits & sys.faults.shorted_circuits & (1 << spec.slot) != 0 {
                    current += v * (10.0 * spec.breaker_rating_a / b.nominal_voltage_v);
                }
            }
            current + watts_total * v / (b.nominal_voltage_v * b.nominal_voltage_v)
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
        let mut powered = 0;
        let mut powered_loads = 0;
        let mut flap_motor_powered = false;
        let mut autopilot_powered = false;
        let mut turn_coordinator_powered = false;
        let mut annunciators_powered = false;
        let mut lighting =
            d.lighting.as_ref().map(|_| LightingFrame { powered_switches: 0, effective_dimmers: [0.0; 4] });
        let mut circuit_currents = [0.0; MAX_CIRCUITS];
        for spec in &d.electrical.circuits {
            if live_circuits & (1 << spec.slot) != 0 {
                if bus_powered(c, d, spec.bus, v) {
                    powered |= 1 << spec.slot;
                }
                if sys.faults.shorted_circuits & (1 << spec.slot) != 0 {
                    add_to_path(
                        &mut circuit_currents,
                        d,
                        Some(spec.slot),
                        v * (10.0 * spec.breaker_rating_a / b.nominal_voltage_v),
                    );
                }
            }
        }
        for l in &d.electrical.loads {
            if live_loads & (1 << l.slot) == 0 {
                continue;
            }
            let current = if matches!(l.consumer, ElectricalLoadKind::Starter) && starter {
                starter_current(s.rpm, v, d.engine.starter)
            } else {
                watts(l.consumer, c, demand, field, pump_requested, a) * v
                    / (b.nominal_voltage_v * b.nominal_voltage_v)
            };
            add_to_path(&mut circuit_currents, d, l.circuit, current);
            if !bus_powered(c, d, l.bus, v) {
                continue;
            }
            let requested = match l.consumer {
                ElectricalLoadKind::Starter => starter,
                ElectricalLoadKind::AlternatorField => field,
                ElectricalLoadKind::AuxiliaryFuelPump { .. } => pump_requested,
                ElectricalLoadKind::PitotHeat { .. } => c.electrical.pitot_heat,
                ElectricalLoadKind::LightSwitch { slot, .. } => c.lights.switches_on & (1 << slot) != 0,
                ElectricalLoadKind::LightDimmer { index, .. } => c.lights.dimmers[usize::from(index)] > 0.0,
                _ => true, // Actuator/AP bits report supply availability, even at rest/standby.
            };
            if !requested {
                continue;
            }
            powered_loads |= 1 << l.slot;
            match l.consumer {
                ElectricalLoadKind::FlapMotor { .. } => flap_motor_powered = true,
                ElectricalLoadKind::Autopilot { .. } => autopilot_powered = true,
                ElectricalLoadKind::TurnCoordinator { .. } => turn_coordinator_powered = true,
                ElectricalLoadKind::Annunciators { .. } => annunciators_powered = true,
                ElectricalLoadKind::LightSwitch { slot, .. } => {
                    if let Some(ref mut lights) = lighting {
                        lights.powered_switches |= 1 << slot;
                    }
                }
                ElectricalLoadKind::LightDimmer { index, .. } => {
                    if let Some(ref mut lights) = lighting {
                        lights.effective_dimmers[usize::from(index)] =
                            c.lights.dimmers[usize::from(index)] * clamp(v / b.nominal_voltage_v, 0.0, 1.0);
                    }
                }
                _ => {}
            }
        }
        let battery_a = battery_current(v);
        let load_a = load(v);
        let modeled_avionics = d.electrical.circuits.iter().any(|v| v.bus == ElectricalBus::Avionics)
            || d.electrical.loads.iter().any(|v| v.bus == ElectricalBus::Avionics);
        Supply {
            voltage: v,
            battery_a,
            alternator_a: if online { clamp(load_a + battery_a, 0.0, a.maximum_current_a) } else { 0.0 },
            load_a,
            online,
            starter,
            pump: pump_requested
                && d.electrical.loads.iter().any(|l| {
                    matches!(l.consumer, ElectricalLoadKind::AuxiliaryFuelPump { .. })
                        && bus_powered(c, d, l.bus, v)
                }),
            avionics_v: modeled_avionics.then_some(
                if c.electrical.avionics_master
                    && (d.electrical.circuits.iter().any(|spec| {
                        spec.bus == ElectricalBus::Avionics && live_circuits & (1 << spec.slot) != 0
                    }) || d.electrical.loads.iter().any(|l| {
                        l.bus == ElectricalBus::Avionics
                            && l.circuit.is_none()
                            && live_loads & (1 << l.slot) != 0
                    }))
                {
                    v
                } else {
                    0.0
                },
            ),
            circuits: (!d.electrical.circuits.is_empty()
                || d.lighting.is_some()
                || d.electrical.loads.iter().any(|l| {
                    !matches!(
                        l.consumer,
                        ElectricalLoadKind::Starter
                            | ElectricalLoadKind::AlternatorField
                            | ElectricalLoadKind::AuxiliaryFuelPump { .. }
                            | ElectricalLoadKind::Constant { .. }
                    )
                }))
            .then(|| CircuitFrame {
                commanded_closed: c.electrical.breakers_closed,
                tripped: sys
                    .electrical
                    .circuits
                    .iter()
                    .fold(0, |mask, v| mask | if v.tripped { 1 << v.slot } else { 0 }),
                powered,
                powered_loads,
                flap_motor_powered,
                autopilot_powered,
                turn_coordinator_powered,
                annunciators_powered,
            }),
            lighting,
            powered_loads,
            circuit_currents,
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
