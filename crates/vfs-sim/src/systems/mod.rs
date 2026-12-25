//! Engine, fuel, electrical, actuator and instrument supply model. No IO, wall clock, or mutable RK probe state.
//!
//! The old path is selected when definition/state/commands are absent. With systems installed,
//! sources and slow memory are split at each accepted contact substep. Engine torque is evaluated
//! at each RK stage, tank debit once after acceptance. Telemetry cannot refit nominal propulsion.
//! Instrument state advances only on accepted substeps; frames and guidance are pure reads.
use crate::{error::SimError, types::*};
pub use vfs_core::systems::*;
use vfs_core::{
    fdlibm::oracle as fdlibm,
    flight_model::PropellerFactorsDefinition,
    math::{clamp, lerp, max, min, norm, sub},
};
mod definition;
mod electrical;
mod instruments;
mod validation;
pub use definition::trainer_definition;
pub(crate) use instruments::{guidance, guidance_valid};
pub use validation::{checked_commands, checked_definition, checked_faults, checked_memory, checked_pair};
// The square-root EGT power law changes accepted systems state even for a saved old definition.
// Keep its replay identity distinct from the original linear thermal model.
pub const MODEL_ID: &str = "vectorfs-native-m3-systems-v2";

pub fn resolve(c: &Controls, d: &SystemsDefinition) -> SystemsControls {
    c.systems.unwrap_or(d.running_controls)
}

pub fn tank_masses(s: &SimulationState, d: &SystemsDefinition) -> Result<Vec<f64>, SimError> {
    let sys = s.systems.as_ref().ok_or(SimError::InvalidInput("missing systems state"))?;
    if sys.fuel.tank_masses_kg.len() + 1 != d.fuel.tanks.len() {
        return Err(SimError::InvalidInput("tank state count"));
    }
    let mut masses = sys.fuel.tank_masses_kg.clone();
    masses.push(s.fuel - masses.iter().sum::<f64>());
    Ok(masses)
}
fn selected(c: SystemsControls, d: &SystemsDefinition) -> u8 {
    if c.fuel.shutoff {
        0
    } else {
        d.fuel.selectors.iter().find(|v| v.slot == c.fuel.selector).map_or(0, |v| v.tank_mask)
    }
}
fn available(s: &SimulationState, c: SystemsControls, d: &SystemsDefinition) -> f64 {
    let mask = selected(c, d);
    tank_masses(s, d).map_or(0.0, |m| {
        m.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, v)| max(0.0, *v)).sum()
    })
}
fn ignition(c: SystemsControls, d: &SystemsDefinition, f: SystemsFaults) -> f64 {
    let position = if c.engine.magnetos == MagnetoPosition::Start {
        d.engine.ignition.starting_magnetos
    } else {
        c.engine.magnetos
    };
    let left = matches!(position, MagnetoPosition::Left | MagnetoPosition::Both) && !f.left_magneto_failed;
    let right = matches!(position, MagnetoPosition::Right | MagnetoPosition::Both) && !f.right_magneto_failed;
    match (left, right) {
        (true, true) => 1.0,
        (true, false) => d.engine.ignition.left_power_factor,
        (false, true) => d.engine.ignition.right_power_factor,
        _ => 0.0,
    }
}
fn mixture(c: SystemsControls, d: &SystemsDefinition) -> MixturePoint {
    let curve = &d.engine.mixture.points;
    if let Some(p) = curve.iter().find(|p| p.command == c.engine.mixture) {
        return *p;
    }
    for pair in curve.windows(2) {
        if c.engine.mixture <= pair[1].command {
            let t = (c.engine.mixture - pair[0].command) / (pair[1].command - pair[0].command);
            return MixturePoint {
                command: c.engine.mixture,
                power_factor: lerp(pair[0].power_factor, pair[1].power_factor, t),
                fuel_factor: lerp(pair[0].fuel_factor, pair[1].fuel_factor, t),
                egt_delta_k: lerp(pair[0].egt_delta_k, pair[1].egt_delta_k, t),
            };
        }
    }
    curve[curve.len() - 1]
}
fn can_burn(s: &SimulationState, c: SystemsControls, d: &SystemsDefinition) -> bool {
    let sys = s.systems.as_ref().expect("validated systems");
    c.engine.mixture > d.engine.mixture.cutoff
        && mixture(c, d).power_factor > 0.0
        && ignition(c, d, sys.faults) > 0.0
        && available(s, c, d) > 0.0
        && sys.fuel.feed_pressure_pa >= d.fuel.minimum_feed_pressure_pa
}
fn burning(s: &SimulationState, c: SystemsControls, d: &SystemsDefinition) -> bool {
    let sys = s.systems.as_ref().expect("validated systems");
    sys.engine.combusting
        && can_burn(s, c, d)
        && (s.rpm >= d.engine.starter.sustain_rpm
            || (sys.engine.starter_engaged && c.engine.magnetos == MagnetoPosition::Start))
}
fn pump_ratio(power: electrical::Supply, d: &SystemsDefinition) -> f64 {
    if power.pump { clamp(power.voltage / d.electrical.battery.nominal_voltage_v, 0.0, 1.0) } else { 0.0 }
}
fn pressure_target(s: &SimulationState, c: SystemsControls, d: &SystemsDefinition, pump_ratio: f64) -> f64 {
    if available(s, c, d) <= 0.0 {
        return 0.0;
    }
    let f = s.systems.as_ref().expect("validated systems").faults;
    max(
        d.fuel.gravity_pressure_pa,
        max(
            if f.engine_fuel_pump_failed {
                0.0
            } else {
                d.fuel.engine_pump_pressure_pa * clamp(s.rpm / d.fuel.engine_pump_full_rpm, 0.0, 1.0)
            },
            d.fuel.auxiliary_pump_pressure_pa * pump_ratio,
        ),
    )
}
fn atmosphere(s: &SimulationState, env: &EnvironmentSnapshot) -> Atmosphere {
    let g = vfs_core::geodesy::from_ecef(s.position);
    crate::atmosphere::isa_without_viscosity(
        g.altitude - env.terrain.geoid(g.lat, g.lon),
        env.weather.temperature_delta,
        env.weather.qnh,
    )
}
fn oil_target(rpm: f64, temp: f64, o: OilPressureDefinition) -> f64 {
    clamp(
        o.rated_pressure_pa
            * clamp(rpm / o.rated_rpm, 0.0, 1.0)
            * max(0.0, 1.0 + o.temperature_factor_per_k * (o.rated_temperature_k - temp)),
        0.0,
        o.relief_pressure_pa,
    )
}
fn lag(old: f64, target: f64, h: f64, tau: f64) -> f64 {
    target + (old - target) * fdlibm::exp(-h / tau)
}

/// Initialize all installed resumable memory, preserving the supplied pose/fuel/RPM for Running.
pub fn initialize(
    s: &mut SimulationState,
    c: &mut Controls,
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    condition: SystemsInitialCondition,
) -> Result<(), SimError> {
    checked_definition(a)?;
    let Some(d) = &a.systems else {
        if condition == SystemsInitialCondition::ColdAndDark {
            return Err(SimError::InvalidInput("cold-and-dark requires systems"));
        }
        return Ok(());
    };
    let cold = condition == SystemsInitialCondition::ColdAndDark;
    let mut commands = d.running_controls;
    if cold {
        commands.engine.mixture = 0.0;
        commands.engine.magnetos = MagnetoPosition::Off;
        commands.fuel.shutoff = true;
        commands.fuel.auxiliary_pump = false;
        commands.electrical.master_battery = false;
        commands.electrical.master_alternator = false;
        commands.electrical.avionics_master = false;
        commands.electrical.pitot_heat = false;
        commands.lights.switches_on = 0;
        commands.parking_brake = true;
        c.throttle = 0.0;
        s.rpm = 0.0;
    }
    let air = atmosphere(s, env);
    let e = &d.engine;
    s.systems = Some(SystemsState {
        engine: EngineSystemState {
            combusting: !cold && s.fuel > 0.0 && s.rpm >= e.starter.sustain_rpm,
            starter_engaged: false,
            crank_time_s: 0.0,
            manifold_pressure_pa: air.pressure
                * if cold {
                    1.0
                } else {
                    lerp(e.manifold.idle_pressure_ratio, e.manifold.open_pressure_ratio, c.throttle)
                },
            egt_k: if cold { air.temperature } else { e.thermal.egt.warm_k },
            cht_k: if cold { air.temperature } else { e.thermal.cht.warm_k },
            oil_temperature_k: if cold { air.temperature } else { e.thermal.oil.warm_k },
            oil_pressure_pa: if cold { 0.0 } else { oil_target(s.rpm, e.thermal.oil.warm_k, e.oil) },
        },
        fuel: FuelSystemState {
            tank_masses_kg: d
                .fuel
                .tanks
                .iter()
                .take(d.fuel.tanks.len() - 1)
                .map(|t| s.fuel * t.initial_fraction)
                .collect(),
            feed_pressure_pa: 0.0,
        },
        electrical: ElectricalSystemState {
            battery_charge_c: d.electrical.battery.capacity_c,
            main_bus_v: 0.0,
            alternator_online: false,
            circuits: d
                .electrical
                .circuits
                .iter()
                .map(|v| CircuitState {
                    slot: v.slot,
                    heat_a2_s: 0.0,
                    tripped: false,
                    previous_command_closed: commands.electrical.breakers_closed & (1 << v.slot) != 0,
                })
                .collect(),
        },
        vacuum: None,
        pitot_static: None,
        faults: SystemsFaults::default(),
    });
    instruments::initialize(s, env, d, cold);
    c.systems = Some(commands);
    let distribution_base = s.clone();
    allocate(&distribution_base, s, c, a)?;
    let supply = electrical::supply(
        s,
        commands,
        d,
        crate::dynamics::PHYSICS_DT,
        electrical::Demand::new(s, c, a, false),
    );
    let pressure = if cold { 0.0 } else { pressure_target(s, commands, d, pump_ratio(supply, d)) };
    let sys = s.systems.as_mut().expect("initialized");
    sys.fuel.feed_pressure_pa = pressure;
    sys.electrical.main_bus_v = supply.voltage;
    sys.electrical.alternator_online = supply.online;
    checked_pair(s, c, a)
}

/// Start-of-substep physical supplies. No elapsed memory is advanced here.
pub(crate) fn prepare(
    s: &mut SimulationState,
    c: &Controls,
    a: &AircraftDefinition,
    h: f64,
    autopilot: bool,
) {
    let Some(d) = &a.systems else { return };
    let command = resolve(c, d);
    electrical::reset_edges(s, command, d);
    let power = electrical::supply(s, command, d, h, electrical::Demand::new(s, c, a, autopilot));
    let burning = burning(s, command, d);
    let sys = s.systems.as_mut().expect("validated systems");
    sys.electrical.main_bus_v = power.voltage;
    sys.electrical.alternator_online = power.online;
    sys.engine.starter_engaged = power.starter;
    sys.engine.combusting = burning;
}

/// Systems adjust the already-evaluated original shaft torque without reassociating unity paths.
pub(crate) fn propulsion(
    s: &SimulationState,
    c: &Controls,
    a: &AircraftDefinition,
    base_torque: f64,
    base_flow: f64,
) -> Result<(f64, f64), SimError> {
    let Some(d) = &a.systems else {
        if s.systems.is_some() || c.systems.is_some() {
            return Err(SimError::InvalidInput("systems without definition"));
        }
        return Ok((base_torque, base_flow));
    };
    checked_pair(s, c, a)?;
    let sys = s.systems.as_ref().ok_or(SimError::InvalidInput("missing systems state"))?;
    let command = resolve(c, d);
    let burn = burning(s, command, d);
    let mix = mixture(command, d);
    let mut torque = if burn { base_torque } else { 0.0 };
    let mut flow = if burn { base_flow } else { 0.0 };
    if burn {
        let mag = ignition(command, d, sys.faults);
        let heat = lerp(1.0, d.engine.carb_heat_power_factor, command.engine.carb_heat);
        if mix.power_factor != 1.0 {
            torque *= mix.power_factor;
        }
        if mag != 1.0 {
            torque *= mag;
        }
        if heat != 1.0 {
            torque *= heat;
        }
        if torque < d.engine.idle_torque_nm && s.rpm < d.engine.idle_rpm {
            torque = d.engine.idle_torque_nm * mix.power_factor * mag * heat;
        }
        // Only the non-reference path recomputes fuel from changed torque. The reference returns
        // the original expression's bits, including its idle intercept and >300 RPM condition.
        if torque.to_bits() != base_torque.to_bits() || s.rpm <= 300.0 {
            flow = max(0.0, (torque * s.rpm * std::f64::consts::PI) / 30.0) * 6.45e-8 + 0.00122;
        }
        if mix.fuel_factor != 1.0 {
            flow *= mix.fuel_factor;
        }
    }
    if sys.engine.starter_engaged
        && command.engine.magnetos == MagnetoPosition::Start
        && !sys.faults.starter_failed
        && s.rpm < d.engine.starter.maximum_engage_rpm
    {
        let starter = electrical::starter_torque(s.rpm, sys.electrical.main_bus_v, d.engine.starter);
        if starter != 0.0 {
            torque += starter;
        }
    }
    Ok((torque, flow))
}

/// Allocate only the accepted/probed total decrement, proportionally over selected available
/// tanks. RK stages get cloned distribution; the source state is never debited. Last-tank mass
/// remains derived. A requested overdraw clamps total to selected usable fuel, never other tanks.
pub(crate) fn allocate(
    base: &SimulationState,
    out: &mut SimulationState,
    c: &Controls,
    a: &AircraftDefinition,
) -> Result<(), SimError> {
    let Some(d) = &a.systems else { return Ok(()) };
    let mut masses = tank_masses(base, d)?;
    let mask = selected(resolve(c, d), d);
    let available = available(base, resolve(c, d), d);
    let requested = max(0.0, base.fuel - out.fuel);
    let used = min(requested, available);
    if requested > available {
        out.fuel = base.fuel - used;
    }
    let mut remaining = used;
    let mut weight = available;
    for (i, mass) in masses.iter_mut().enumerate() {
        if mask & (1 << i) != 0 && *mass > 0.0 {
            let debit = if *mass >= weight { remaining } else { min(remaining, used * (*mass / available)) };
            *mass = max(0.0, *mass - debit);
            remaining = max(0.0, remaining - debit);
            weight = max(0.0, weight - (*mass + debit));
        }
    }
    let last = masses.len() - 1;
    let sys = out.systems.as_mut().expect("validated systems");
    sys.fuel.tank_masses_kg = masses[..last].to_vec();
    // Keep the integrated total exact. At a boundary, a subtraction can round the implicit tank
    // one ulp outside [0,capacity]. Move an explicit tank by the rounding residual (at most a few
    // ulps), never the integrated total. External replacement/resume still uses strict rejection.
    for _ in 0..16 {
        let implicit = out.fuel - sys.fuel.tank_masses_kg.iter().sum::<f64>();
        if implicit >= 0.0 && implicit <= d.fuel.tanks[last].capacity_kg {
            return Ok(());
        }
        let target = clamp(implicit, 0.0, d.fuel.tanks[last].capacity_kg);
        let correction = implicit - target;
        let mut moved = false;
        for (m, t) in sys.fuel.tank_masses_kg.iter_mut().zip(&d.fuel.tanks).rev() {
            let proposed = clamp(*m + correction, 0.0, t.capacity_kg);
            let adjusted = if proposed == *m {
                if correction > 0.0 { m.next_up() } else { m.next_down() }
            } else {
                proposed
            };
            if adjusted >= 0.0 && adjusted <= t.capacity_kg {
                *m = adjusted;
                moved = true;
                break;
            }
        }
        if !moved {
            break;
        }
    }
    checked_memory(out, d)?;
    Ok(())
}

pub(crate) fn finish(
    base: &SimulationState,
    out: &mut SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    h: f64,
    autopilot: bool,
) -> Result<(), SimError> {
    let Some(d) = &a.systems else { return Ok(()) };
    let command = resolve(c, d);
    let power = electrical::supply(base, command, d, h, electrical::Demand::new(base, c, a, autopilot));
    let target_pressure = pressure_target(out, command, d, pump_ratio(power, d));
    let valid = can_burn(out, command, d);
    let previous = base.systems.as_ref().expect("validated systems");
    let mut combustion = burning(out, command, d);
    let mut crank = previous.engine.crank_time_s;
    if !combustion
        && valid
        && out.rpm >= d.engine.starter.catch_rpm
        && (power.starter || out.rpm >= d.engine.starter.sustain_rpm)
    {
        crank = min(d.engine.starter.catch_time_s, crank + h);
        combustion = crank >= d.engine.starter.catch_time_s;
    } else if !combustion {
        crank = 0.0;
    }
    if combustion {
        crank = 0.0;
    }
    let air = atmosphere(out, env);
    let air_vel = crate::wind::field::with_active_field_ref(|f| {
        f.map_or_else(
            || crate::aerodynamics::wind_at(env, out.time, out.position),
            |f| f.air_at_cg(out.position),
        )
    });
    let speed = norm(sub(out.velocity, air_vel));
    let mix = mixture(command, d);
    let heat = lerp(1.0, d.engine.carb_heat_power_factor, command.engine.carb_heat);
    let fraction = if combustion {
        clamp(c.throttle * mix.power_factor * ignition(command, d, previous.faults) * heat, 0.0, 1.5)
    } else {
        0.0
    };
    let temperature = |old: f64, t: TemperatureDefinition, egt: bool| {
        // Exhaust gas heats steeply off idle and flattens towards full power; the heads and the
        // oil follow power in proportion.
        let load = if egt { fdlibm::sqrt(fraction) } else { fraction };
        let delta = if combustion {
            lerp(t.idle_delta_k, t.rated_delta_k, load) / (1.0 + speed * t.airspeed_cooling_per_mps)
                + if egt {
                    mix.egt_delta_k + command.engine.carb_heat * d.engine.carb_heat_delta_k
                } else {
                    0.0
                }
        } else {
            0.0
        };
        let target = max(air.temperature, air.temperature + delta);
        lag(old, target, h, if target > old { t.heat_time_s } else { t.cool_time_s })
    };
    let sys = out.systems.as_mut().expect("validated systems");
    sys.engine.combusting = combustion;
    sys.engine.starter_engaged = power.starter;
    sys.engine.crank_time_s = crank;
    sys.fuel.feed_pressure_pa =
        lag(previous.fuel.feed_pressure_pa, target_pressure, h, d.fuel.line_response_time_s);
    let e = &d.engine;
    sys.engine.manifold_pressure_pa = lag(
        previous.engine.manifold_pressure_pa,
        air.pressure
            * if !combustion && out.rpm < e.starter.catch_rpm {
                1.0
            } else {
                lerp(e.manifold.idle_pressure_ratio, e.manifold.open_pressure_ratio, c.throttle)
            },
        h,
        e.manifold.response_time_s,
    );
    sys.engine.egt_k = temperature(previous.engine.egt_k, e.thermal.egt, true);
    sys.engine.cht_k = temperature(previous.engine.cht_k, e.thermal.cht, false);
    sys.engine.oil_temperature_k = temperature(previous.engine.oil_temperature_k, e.thermal.oil, false);
    sys.engine.oil_pressure_pa = lag(
        previous.engine.oil_pressure_pa,
        oil_target(out.rpm, sys.engine.oil_temperature_k, e.oil),
        h,
        e.oil.response_time_s,
    );
    let delta = power.battery_a
        * h
        * if power.battery_a > 0.0 { d.electrical.battery.charge_efficiency } else { 1.0 };
    sys.electrical.battery_charge_c =
        clamp(previous.electrical.battery_charge_c + delta, 0.0, d.electrical.battery.capacity_c);
    sys.electrical.main_bus_v = power.voltage;
    sys.electrical.alternator_online = power.online;
    electrical::finish_circuits(out, d, power, h);
    instruments::finish(base, out, command, env, d, power, h);
    checked_memory(out, d)
}

pub fn frame(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
) -> Result<Option<SystemsFrame>, SimError> {
    let forces = || crate::aerodynamics::evaluate_forces_internal(s, c, env, a);
    frame_inner(s, c, env, a, false, forces)
}

/// The frame of an admitted flight model's state. Where the airframe is the strips', `strips` is
/// their stall value, which the sensors' frame has read already, and their propeller's factors. The
/// legacy's surfaces aren't evaluated then (docs/design/m7-strip-step5.md, item 7).
pub(crate) fn frame_with_autopilot_legacy_view(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    autopilot: bool,
    strips: Option<(f64, PropellerFactorsDefinition)>,
) -> Result<Option<SystemsFrame>, SimError> {
    frame_inner(s, c, env, a, autopilot, || match strips {
        None => crate::aerodynamics::evaluate_forces_legacy_view(s, c, env, a),
        Some((stall, propeller)) => {
            let f = crate::aerodynamics::evaluate_forces_for_strips(s, c, env, a, propeller)?;
            Ok(ForceResult { stall, ..f })
        }
    })
}

fn frame_inner(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    autopilot: bool,
    forces: impl FnOnce() -> Result<ForceResult, SimError>,
) -> Result<Option<SystemsFrame>, SimError> {
    checked_pair(s, c, a)?;
    let Some(d) = &a.systems else { return Ok(None) };
    let command = resolve(c, d);
    let sys = s.systems.as_ref().expect("validated systems");
    let power = electrical::supply(
        s,
        command,
        d,
        crate::dynamics::PHYSICS_DT,
        electrical::Demand::new(s, c, a, autopilot),
    );
    let force = forces()?;
    let starved = !can_burn(s, command, d)
        && (available(s, command, d) <= 0.0 || sys.fuel.feed_pressure_pa < d.fuel.minimum_feed_pressure_pa);
    let masses = tank_masses(s, d)?;
    let low = masses
        .iter()
        .zip(&d.fuel.tanks)
        .enumerate()
        .fold(0, |mask, (i, (m, t))| mask | if *m <= t.low_quantity_kg { 1 << i } else { 0 });
    Ok(Some(SystemsFrame {
        controls: command,
        engine: EngineFrame {
            rpm: s.rpm,
            manifold_pressure_pa: sys.engine.manifold_pressure_pa,
            egt_k: sys.engine.egt_k,
            cht_k: sys.engine.cht_k,
            oil_temperature_k: sys.engine.oil_temperature_k,
            oil_pressure_pa: sys.engine.oil_pressure_pa,
            fuel_flow_kg_s: force.fuel_flow,
            combusting: burning(s, command, d),
            starter_engaged: power.starter,
        },
        fuel: FuelFrame {
            tanks: d
                .fuel
                .tanks
                .iter()
                .zip(masses)
                .map(|(t, quantity_kg)| FuelTankFrame { id: t.id.clone(), quantity_kg })
                .collect(),
            total_kg: s.fuel,
            feed_pressure_pa: sys.fuel.feed_pressure_pa,
            starved,
        },
        electrical: ElectricalFrame {
            main_bus_v: power.voltage,
            avionics_bus_v: power.avionics_v,
            battery_charge_c: sys.electrical.battery_charge_c,
            battery_current_a: power.battery_a,
            alternator_current_a: power.alternator_a,
            load_current_a: power.load_a,
            alternator_online: power.online,
            circuits: power.circuits,
        },
        lighting: power.lighting,
        vacuum: instruments::vacuum_frame(s, d),
        pitot_static: instruments::pitot_frame(s, command, env, d, instruments::heater_is_powered(d, power)),
        annunciators: AnnunciatorConditions {
            low_fuel_tanks: low,
            low_oil_pressure: sys.engine.oil_pressure_pa < d.engine.warnings.low_oil_pressure_pa,
            high_oil_temperature: sys.engine.oil_temperature_k > d.engine.warnings.high_oil_temperature_k,
            high_cht: sys.engine.cht_k > d.engine.warnings.high_cht_k,
            low_voltage: power.voltage < d.electrical.low_voltage_v,
            alternator_offline: !power.online,
            fuel_starvation: starved,
            starter_active: power.starter,
            stall: force.stall > 0.0,
            low_vacuum: d.vacuum.zip(sys.vacuum).map(|(v, m)| m.suction_pa < v.low_warning_pa),
            high_vacuum: d.vacuum.zip(sys.vacuum).map(|(v, m)| m.suction_pa > v.high_warning_pa),
        },
    }))
}

/// An absent actuator installation retains the pre-systems flight path. An installed dead motor
/// holds the existing integrated flap angle; the pilot's handle request is never overwritten.
pub(crate) fn flap_rate_gain(s: &SimulationState, c: &Controls, a: &AircraftDefinition) -> Option<f64> {
    let d = a.systems.as_ref()?;
    electrical::flap_gain(s, resolve(c, d), d)
}
pub(crate) fn autopilot_powered(
    s: &SimulationState,
    c: &Controls,
    a: &AircraftDefinition,
    h: f64,
    requested: bool,
) -> bool {
    let Some(d) = &a.systems else { return true };
    if !electrical::has_consumer(d, |k| matches!(k, ElectricalLoadKind::Autopilot { .. })) {
        return true;
    }
    let power = electrical::supply(s, resolve(c, d), d, h, electrical::Demand::new(s, c, a, requested));
    // A custom unbreakered AP is supported as well as the trainer's circuit frame.
    d.electrical
        .loads
        .iter()
        .find(|l| matches!(l.consumer, ElectricalLoadKind::Autopilot { .. }))
        .is_some_and(|l| power.powered_loads & (1 << l.slot) != 0)
}
