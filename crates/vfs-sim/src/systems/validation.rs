use super::*;
use std::collections::BTreeSet;

fn require(test: bool, field: &'static str) -> Result<(), SimError> {
    if test { Ok(()) } else { Err(SimError::InvalidInput(field)) }
}
fn range(value: f64, lo: f64, hi: f64) -> bool {
    value.is_finite() && value >= lo && value <= hi
}
fn positive(value: f64) -> bool {
    range(value, 1e-6, 1e12)
}
fn id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_SYSTEM_ID_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

/// Validate the implemented model, including bounded collections and unsupported stage groups.
pub fn checked_definition(a: &AircraftDefinition) -> Result<(), SimError> {
    let Some(d) = &a.systems else { return Ok(()) };
    require(
        d.schema_version == SYSTEMS_SCHEMA_VERSION && d.model_id == MODEL_ID && d.revision > 0,
        "systems model/schema/revision",
    )?;
    require(
        d.lighting.is_none()
            && d.vacuum.is_none()
            && d.pitot_static.is_none()
            && d.electrical.circuits.is_empty(),
        "systems group requires a later stage",
    )?;
    require(
        d.provenance.len() <= 64
            && d.provenance.iter().all(|(k, v)| {
                id(k)
                    && !v.source.is_empty()
                    && v.source.len() <= 2048
                    && !v.method.is_empty()
                    && v.method.len() <= 4096
            }),
        "systems provenance",
    )?;
    let e = &d.engine;
    let m = &e.mixture;
    require(
        range(m.cutoff, 0.0, 1.0)
            && range(m.reference, m.cutoff, 1.0)
            && m.reference > m.cutoff
            && (2..=MAX_MIXTURE_POINTS).contains(&m.points.len()),
        "mixture curve",
    )?;
    let mut previous = -1.0;
    let mut reference = false;
    let mut cutoff = false;
    for p in &m.points {
        require(
            range(p.command, 0.0, 1.0)
                && p.command > previous
                && range(p.power_factor, 0.0, 2.0)
                && range(p.fuel_factor, 0.0, 2.0)
                && (p.power_factor == 0.0 || p.fuel_factor > 0.0)
                && range(p.egt_delta_k, -2000.0, 2000.0),
            "mixture point",
        )?;
        if p.command == m.reference {
            require(
                p.power_factor == 1.0 && p.fuel_factor == 1.0 && p.egt_delta_k == 0.0,
                "mixture reference must be unity",
            )?;
            reference = true;
        }
        if p.command == m.cutoff {
            require(p.power_factor == 0.0 && p.fuel_factor == 0.0, "mixture cutoff must stop combustion")?;
            cutoff = true;
        }
        previous = p.command;
    }
    require(reference && cutoff && m.points[0].command == 0.0 && previous == 1.0, "mixture endpoints")?;
    let i = e.ignition;
    require(
        range(i.left_power_factor, 0.0, 1.0)
            && range(i.right_power_factor, 0.0, 1.0)
            && matches!(
                i.starting_magnetos,
                MagnetoPosition::Left | MagnetoPosition::Right | MagnetoPosition::Both
            ),
        "ignition",
    )?;
    let st = e.starter;
    require(
        [
            st.rated_voltage_v,
            st.stall_current_a,
            st.stall_torque_nm,
            st.free_rpm,
            st.minimum_voltage_v,
            st.maximum_engage_rpm,
            st.catch_rpm,
            st.sustain_rpm,
            st.catch_time_s,
        ]
        .into_iter()
        .all(positive)
            && st.minimum_voltage_v < st.rated_voltage_v
            && st.catch_rpm < st.sustain_rpm
            && st.sustain_rpm < st.maximum_engage_rpm
            && st.maximum_engage_rpm <= st.free_rpm
            && st.free_rpm <= 10000.0,
        "starter",
    )?;
    let mp = e.manifold;
    require(
        range(mp.idle_pressure_ratio, 0.0, 1.0)
            && range(mp.open_pressure_ratio, mp.idle_pressure_ratio, 1.0)
            && positive(mp.response_time_s),
        "manifold",
    )?;
    for t in [e.thermal.egt, e.thermal.cht, e.thermal.oil] {
        require(
            range(t.idle_delta_k, 0.0, 2000.0)
                && range(t.rated_delta_k, t.idle_delta_k, 3000.0)
                && positive(t.heat_time_s)
                && positive(t.cool_time_s)
                && range(t.airspeed_cooling_per_mps, 0.0, 10.0)
                && range(t.warm_k, 100.0, 4000.0),
            "engine thermal",
        )?;
    }
    let o = e.oil;
    require(
        [o.rated_rpm, o.rated_temperature_k, o.rated_pressure_pa, o.relief_pressure_pa, o.response_time_s]
            .into_iter()
            .all(positive)
            && o.rated_pressure_pa <= o.relief_pressure_pa
            && range(o.temperature_factor_per_k, 0.0, 1.0),
        "oil",
    )?;
    require(
        [e.warnings.low_oil_pressure_pa, e.warnings.high_oil_temperature_k, e.warnings.high_cht_k]
            .into_iter()
            .all(positive)
            && range(e.idle_rpm, st.sustain_rpm, 10000.0)
            && range(e.idle_torque_nm, 0.0, 10000.0)
            && range(e.carb_heat_power_factor, 0.0, 1.0)
            && range(e.carb_heat_delta_k, 0.0, 500.0),
        "engine limits",
    )?;
    require(
        e.induction != InductionKind::FuelInjected
            || (e.carb_heat_power_factor == 1.0 && e.carb_heat_delta_k == 0.0),
        "injected engine has no carb heat",
    )?;
    let f = &d.fuel;
    require(
        (1..=MAX_FUEL_TANKS).contains(&f.tanks.len())
            && (1..=MAX_FUEL_SELECTORS).contains(&f.selectors.len()),
        "fuel collection size",
    )?;
    let mut ids = BTreeSet::new();
    for t in &f.tanks {
        require(
            id(&t.id)
                && ids.insert(&t.id)
                && positive(t.capacity_kg)
                && range(t.initial_fraction, 0.0, 1.0)
                && range(t.low_quantity_kg, 0.0, t.capacity_kg)
                && t.initial_fraction * a.fuel_capacity <= t.capacity_kg,
            "fuel tank",
        )?;
    }
    require(
        (f.tanks.iter().map(|t| t.capacity_kg).sum::<f64>() - a.fuel_capacity).abs() <= 1e-9
            && (f.tanks.iter().map(|t| t.initial_fraction).sum::<f64>() - 1.0).abs() <= 1e-12,
        "fuel capacity/fractions",
    )?;
    let mut slots = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let tank_mask = ((1_u16 << f.tanks.len()) - 1) as u8;
    for s in &f.selectors {
        require(
            id(&s.id)
                && ids.insert(&s.id)
                && usize::from(s.slot) < MAX_FUEL_SELECTORS
                && slots.insert(s.slot)
                && s.tank_mask & !tank_mask == 0,
            "fuel selector",
        )?;
    }
    require(
        [f.gravity_pressure_pa, f.engine_pump_pressure_pa, f.auxiliary_pump_pressure_pa]
            .into_iter()
            .all(|v| range(v, 0.0, 1e7))
            && positive(f.engine_pump_full_rpm)
            && positive(f.minimum_feed_pressure_pa)
            && positive(f.line_response_time_s),
        "fuel pressure",
    )?;
    let b = d.electrical.battery;
    let alt = d.electrical.alternator;
    require(
        [
            b.nominal_voltage_v,
            b.discharged_voltage_v,
            b.capacity_c,
            b.internal_resistance_ohm,
            b.maximum_charge_current_a,
        ]
        .into_iter()
        .all(positive)
            && b.discharged_voltage_v < b.nominal_voltage_v
            && range(b.charge_efficiency, 1e-6, 1.0)
            && range(b.contactor_power_w, 0.0, 1e6),
        "battery",
    )?;
    require(
        [
            alt.regulated_voltage_v,
            alt.maximum_current_a,
            alt.cut_in_rpm,
            alt.cut_out_rpm,
            alt.minimum_field_voltage_v,
            alt.field_power_w,
        ]
        .into_iter()
        .all(positive)
            && alt.cut_out_rpm < alt.cut_in_rpm
            && alt.regulated_voltage_v > b.nominal_voltage_v
            && alt.minimum_field_voltage_v < b.nominal_voltage_v
            && positive(d.electrical.low_voltage_v)
            && positive(d.electrical.avionics_minimum_voltage_v),
        "alternator/bus",
    )?;
    require(d.electrical.loads.len() <= MAX_ELECTRICAL_LOADS, "load count")?;
    let mut slots = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut starter = 0;
    let mut field = 0;
    let mut pump = 0;
    let mut prev = None;
    for l in &d.electrical.loads {
        require(
            id(&l.id)
                && ids.insert(&l.id)
                && l.slot < 64
                && slots.insert(l.slot)
                && prev.is_none_or(|p| p < l.slot)
                && l.bus == ElectricalBus::Main
                && l.circuit.is_none(),
            "Stage A main bus load",
        )?;
        prev = Some(l.slot);
        match l.consumer {
            ElectricalLoadKind::Starter => starter += 1,
            ElectricalLoadKind::AlternatorField => field += 1,
            ElectricalLoadKind::AuxiliaryFuelPump { power_w } => {
                pump += 1;
                require(positive(power_w), "fuel pump watts")?;
            }
            ElectricalLoadKind::Constant { power_w } => {
                require(range(power_w, 0.0, 1e6), "constant load watts")?
            }
            _ => return Err(SimError::InvalidInput("electrical load requires a later stage")),
        }
    }
    require(
        starter == 1 && field == 1 && pump <= 1 && (f.auxiliary_pump_pressure_pa == 0.0 || pump == 1),
        "physical load bindings",
    )?;
    checked_commands(&d.running_controls, d)?;
    require(
        d.running_controls.engine.mixture == m.reference
            && d.running_controls.engine.magnetos == MagnetoPosition::Both
            && d.running_controls.engine.carb_heat == 0.0
            && !d.running_controls.fuel.shutoff,
        "running reference commands",
    )
}

pub fn checked_commands(c: &SystemsControls, d: &SystemsDefinition) -> Result<(), SimError> {
    require(
        range(c.engine.mixture, 0.0, 1.0)
            && range(c.engine.carb_heat, 0.0, 1.0)
            && (d.engine.induction != InductionKind::FuelInjected || c.engine.carb_heat == 0.0),
        "engine command",
    )?;
    require(d.fuel.selectors.iter().any(|s| s.slot == c.fuel.selector), "fuel selector slot")?;
    require(
        c.electrical.breakers_closed == 0
            && !c.electrical.pitot_heat
            && !c.alternate_static
            && !c.parking_brake
            && c.lights.switches_on == 0
            && c.lights.dimmers == [0.0; 4],
        "command requires a later stage",
    )
}

pub fn checked_pair(s: &SimulationState, c: &Controls, a: &AircraftDefinition) -> Result<(), SimError> {
    checked_definition(a)?;
    match (&a.systems, &s.systems) {
        (None, None) if c.systems.is_none() => Ok(()),
        (Some(d), Some(_)) => {
            checked_commands(&resolve(c, d), d)?;
            checked_memory(s, d)
        }
        _ => Err(SimError::InvalidInput("systems definition/state/commands mismatch")),
    }
}

/// Strict bounds, including the derived final tank; no negative rounding tolerance is accepted.
pub fn checked_memory(s: &SimulationState, d: &SystemsDefinition) -> Result<(), SimError> {
    let sys = s.systems.as_ref().ok_or(SimError::InvalidInput("missing systems state"))?;
    require((1..=MAX_FUEL_TANKS).contains(&d.fuel.tanks.len()), "tank definition count")?;
    require(sys.fuel.tank_masses_kg.len() == d.fuel.tanks.len() - 1, "tank state count")?;
    for (v, t) in tank_masses(s, d)?.iter().zip(&d.fuel.tanks) {
        require(range(*v, 0.0, t.capacity_kg), "tank state including derived final mass")?;
    }
    let e = sys.engine;
    require(range(e.crank_time_s, 0.0, d.engine.starter.catch_time_s), "crank dwell memory")?;
    require(
        [e.crank_time_s, e.manifold_pressure_pa, e.oil_pressure_pa, sys.fuel.feed_pressure_pa]
            .into_iter()
            .all(|v| range(v, 0.0, 1e12))
            && [e.egt_k, e.cht_k, e.oil_temperature_k].into_iter().all(|v| range(v, 1.0, 10000.0)),
        "engine/fuel memory",
    )?;
    let el = &sys.electrical;
    require(
        range(el.battery_charge_c, 0.0, d.electrical.battery.capacity_c)
            && range(el.main_bus_v, 0.0, d.electrical.alternator.regulated_voltage_v)
            && el.circuits.is_empty()
            && sys.vacuum.is_none()
            && sys.pitot_static.is_none(),
        "electrical/unsupported memory",
    )?;
    let f = sys.faults;
    require(
        !f.vacuum_failed
            && !f.pitot_inlet_blocked
            && !f.pitot_drain_blocked
            && !f.static_port_blocked
            && f.shorted_circuits == 0,
        "fault requires a later stage",
    )
}
