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

/// Validate the implemented model, including bounded collections and optional installations.
pub fn checked_definition(a: &AircraftDefinition) -> Result<(), SimError> {
    let Some(d) = &a.systems else { return Ok(()) };
    require(d.schema_version == SYSTEMS_SCHEMA_VERSION && d.revision > 0, "systems schema/revision")?;
    require(d.model_id == MODEL_ID, "unsupported systems physics model")?;
    if let Some(v) = d.vacuum {
        require(
            range(v.full_rpm, 1.0, 10000.0)
                && positive(v.rated_suction_pa)
                && range(v.maximum_suction_pa, v.rated_suction_pa, 1e6)
                && positive(v.rise_time_s)
                && positive(v.decay_time_s)
                && range(v.gyro_minimum_suction_pa, 1e-6, v.low_warning_pa)
                && range(v.low_warning_pa, v.gyro_minimum_suction_pa, v.rated_suction_pa)
                && range(v.high_warning_pa, v.rated_suction_pa, v.maximum_suction_pa),
            "vacuum definition",
        )?;
    }
    if let Some(p) = d.pitot_static {
        require(
            positive(p.line_response_time_s)
                && range(p.alternate_static_offset_pa, -1000.0, 1000.0)
                && positive(p.heater_rise_time_s)
                && positive(p.heater_cooling_time_s)
                && range(p.heater_delta_k, 0.0, 1000.0)
                && (p.heater_delta_k == 0.0
                    || electrical::has_consumer(d, |k| matches!(k, ElectricalLoadKind::PitotHeat { .. })))
                && p.heater_delta_k
                    * (d.electrical.alternator.regulated_voltage_v / d.electrical.battery.nominal_voltage_v)
                        .powi(2)
                    <= 5000.0,
            "pitot/static definition",
        )?;
    }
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
    checked_electrical(d)?;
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
        c.electrical.breakers_closed & !circuit_mask(d) == 0
            && (!c.electrical.pitot_heat
                || d.electrical
                    .loads
                    .iter()
                    .any(|l| matches!(l.consumer, ElectricalLoadKind::PitotHeat { .. })))
            && (!c.alternate_static || d.pitot_static.is_some())
            && c.lights.switches_on & !light_mask(d) == 0
            && c.lights.dimmers.iter().enumerate().all(|(i, v)| {
                range(*v, 0.0, 1.0)
                    && (*v == 0.0
                        || d.lighting
                            .as_ref()
                            .is_some_and(|l| l.dimmers.iter().any(|dim| usize::from(dim.index) == i)))
            }),
        "unknown or unavailable system command",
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
            && el.circuits.len() == d.electrical.circuits.len(),
        "electrical memory",
    )?;
    for (m, spec) in el.circuits.iter().zip(&d.electrical.circuits) {
        require(
            m.slot == spec.slot
                && range(m.heat_a2_s, 0.0, spec.trip_i2t_a2_s)
                && (m.heat_a2_s < spec.trip_i2t_a2_s || m.tripped),
            "circuit memory",
        )?;
    }
    match (d.vacuum, sys.vacuum) {
        (None, None) => {}
        (Some(v), Some(m)) => require(range(m.suction_pa, 0.0, v.maximum_suction_pa), "vacuum memory")?,
        _ => return Err(SimError::InvalidInput("vacuum definition/state mismatch")),
    }
    match (d.pitot_static, sys.pitot_static) {
        (None, None) => {}
        (Some(_), Some(m)) => require(
            [m.pitot_pressure_pa, m.static_pressure_pa, m.previous_static_pressure_pa]
                .into_iter()
                .all(|v| range(v, 1e-6, 1e7))
                && range(m.heater_temperature_k, 1.0, 10000.0),
            "pitot/static memory",
        )?,
        _ => return Err(SimError::InvalidInput("pitot/static definition/state mismatch")),
    }
    checked_faults(sys.faults, d)
}

pub fn checked_faults(f: SystemsFaults, d: &SystemsDefinition) -> Result<(), SimError> {
    require(
        (!f.vacuum_failed || d.vacuum.is_some())
            && (!(f.pitot_inlet_blocked || f.pitot_drain_blocked || f.static_port_blocked)
                || d.pitot_static.is_some())
            && f.shorted_circuits & !circuit_mask(d) == 0,
        "fault targets an unavailable system",
    )
}

pub(super) fn circuit_mask(d: &SystemsDefinition) -> u64 {
    d.electrical.circuits.iter().fold(0, |m, c| m | 1_u64.checked_shl(u32::from(c.slot)).unwrap_or(0))
}
fn light_mask(d: &SystemsDefinition) -> u64 {
    d.lighting.as_ref().map_or(0, |l| {
        l.switches.iter().fold(0, |m, c| m | 1_u64.checked_shl(u32::from(c.slot)).unwrap_or(0))
    })
}
fn checked_electrical(d: &SystemsDefinition) -> Result<(), SimError> {
    require(
        d.electrical.circuits.len() <= MAX_CIRCUITS && d.electrical.loads.len() <= MAX_ELECTRICAL_LOADS,
        "electrical collection size",
    )?;
    let mut ids = BTreeSet::new();
    let mut previous = None;
    for c in &d.electrical.circuits {
        require(
            id(&c.id)
                && ids.insert(&c.id)
                && c.slot < 64
                && previous.is_none_or(|p| p < c.slot)
                && range(c.breaker_rating_a, 1e-6, 1e5)
                && positive(c.trip_i2t_a2_s)
                && positive(c.cooling_time_s)
                && range(c.reset_heat_fraction, 0.0, 1.0)
                && c.reset_heat_fraction < 1.0,
            "circuit definition/order",
        )?;
        previous = Some(c.slot);
    }
    for c in &d.electrical.circuits {
        let mut next = c.parent;
        let mut visited = 1_u64 << c.slot;
        while let Some(slot) = next {
            require(slot < 64 && visited & (1 << slot) == 0, "circuit parent cycle")?;
            let p = d
                .electrical
                .circuits
                .iter()
                .find(|v| v.slot == slot)
                .ok_or(SimError::InvalidInput("unknown circuit parent"))?;
            require(
                c.bus != ElectricalBus::Main || p.bus == ElectricalBus::Main,
                "main circuit below avionics bus",
            )?;
            visited |= 1 << slot;
            next = p.parent;
        }
    }
    let mut switches = BTreeSet::new();
    let mut dimmers = BTreeSet::new();
    if let Some(l) = &d.lighting {
        require(
            l.switches.len() <= MAX_LIGHT_SWITCHES && l.dimmers.len() <= LIGHT_DIMMER_COUNT,
            "lighting collection size",
        )?;
        let mut ids = BTreeSet::new();
        for v in &l.switches {
            require(
                id(&v.id) && ids.insert(&v.id) && v.slot < 64 && switches.insert(v.slot),
                "light switch definition",
            )?;
        }
        for v in &l.dimmers {
            require(
                id(&v.id)
                    && ids.insert(&v.id)
                    && usize::from(v.index) < LIGHT_DIMMER_COUNT
                    && dimmers.insert(v.index),
                "light dimmer definition",
            )?;
        }
    }
    let mut ids = BTreeSet::new();
    let mut roles = BTreeSet::new();
    let mut mapped_switches = BTreeSet::new();
    let mut mapped_dimmers = BTreeSet::new();
    let mut previous = None;
    for l in &d.electrical.loads {
        require(
            id(&l.id) && ids.insert(&l.id) && l.slot < 64 && previous.is_none_or(|p| p < l.slot),
            "load definition/order",
        )?;
        previous = Some(l.slot);
        if let Some(slot) = l.circuit {
            require(
                d.electrical.circuits.iter().any(|c| c.slot == slot && c.bus == l.bus),
                "load circuit/bus",
            )?;
        }
        let (role, power) = match l.consumer {
            ElectricalLoadKind::Starter => {
                require(l.bus == ElectricalBus::Main, "starter bus")?;
                (Some(0), 0.0)
            }
            ElectricalLoadKind::AlternatorField => {
                require(l.bus == ElectricalBus::Main, "alternator field bus")?;
                (Some(1), 0.0)
            }
            ElectricalLoadKind::AuxiliaryFuelPump { power_w } => (Some(2), power_w),
            ElectricalLoadKind::PitotHeat { power_w } => (Some(3), power_w),
            ElectricalLoadKind::FlapMotor { power_w } => (Some(4), power_w),
            ElectricalLoadKind::TurnCoordinator { power_w } => (Some(5), power_w),
            ElectricalLoadKind::Annunciators { power_w } => (Some(6), power_w),
            ElectricalLoadKind::Avionics { power_w } => (Some(7), power_w),
            ElectricalLoadKind::NavCom { power_w } => (Some(8), power_w),
            ElectricalLoadKind::Transponder { power_w } => (Some(9), power_w),
            ElectricalLoadKind::Autopilot { standby_power_w, active_power_w } => {
                require(
                    range(standby_power_w, 0.0, 1e6) && active_power_w >= standby_power_w,
                    "autopilot watts",
                )?;
                (Some(10), active_power_w)
            }
            ElectricalLoadKind::LightSwitch { slot, power_w } => {
                require(switches.contains(&slot) && mapped_switches.insert(slot), "light switch load")?;
                (None, power_w)
            }
            ElectricalLoadKind::LightDimmer { index, power_w } => {
                require(dimmers.contains(&index) && mapped_dimmers.insert(index), "light dimmer load")?;
                (None, power_w)
            }
            ElectricalLoadKind::Constant { power_w } => (None, power_w),
        };
        require(range(power, 0.0, 1e6) && (role.is_none_or(|r| r < 2) || power > 0.0), "load watts")?;
        if let Some(role) = role {
            require(roles.insert(role), "duplicate physical consumer")?;
        }
    }
    require(
        roles.contains(&0)
            && roles.contains(&1)
            && (d.fuel.auxiliary_pump_pressure_pa == 0.0 || roles.contains(&2)),
        "physical load bindings",
    )?;
    require(switches == mapped_switches && dimmers == mapped_dimmers, "unbound lighting definition")
}
