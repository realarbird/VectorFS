//! Accepted-step pressure lines, pitot heater and regulated engine-driven vacuum supply.
use super::*;

fn vacuum_target(rpm: f64, failed: bool, d: VacuumDefinition) -> f64 {
    if failed {
        0.0
    } else {
        min(d.maximum_suction_pa, d.rated_suction_pa * clamp(rpm / d.full_rpm, 0.0, 1.0))
    }
}
fn impact_pressure(speed: f64, air: Atmosphere) -> f64 {
    let mach = speed / air.sound_speed;
    air.pressure * (fdlibm::pow(1.0 + 0.2 * mach * mach, 3.5) - 1.0)
}
fn airspeed(impact_pa: f64) -> f64 {
    // The same compressible standard-density calibration as sensors::read_sensors.
    fdlibm::sqrt(
        5.0 * 1.4 * 287.05287 * 288.15 * (fdlibm::pow(max(0.0, impact_pa) / 101325.0 + 1.0, 2.0 / 7.0) - 1.0),
    )
}
fn static_target(
    air: Atmosphere,
    c: SystemsControls,
    f: SystemsFaults,
    d: PitotStaticDefinition,
) -> Option<f64> {
    if c.alternate_static {
        Some(max(1e-6, air.pressure + d.alternate_static_offset_pa))
    } else if f.static_port_blocked {
        None
    } else {
        Some(air.pressure)
    }
}
fn heater_powered(d: &SystemsDefinition, p: electrical::Supply) -> bool {
    d.electrical.loads.iter().any(|l| {
        matches!(l.consumer, ElectricalLoadKind::PitotHeat { .. }) && p.powered_loads & (1 << l.slot) != 0
    })
}

pub(super) fn initialize(
    s: &mut SimulationState,
    env: &EnvironmentSnapshot,
    d: &SystemsDefinition,
    cold: bool,
) {
    let air = atmosphere(s, env);
    #[cfg(test)]
    let air_vel = crate::wind::field::active_field().map_or_else(
        || crate::aerodynamics::wind_at(env, s.time, s.position),
        |f| f.air_at_pitot(s.position),
    );
    #[cfg(not(test))]
    let air_vel = crate::aerodynamics::wind_at(env, s.time, s.position);
    let speed = norm(sub(s.velocity, air_vel));
    let sys = s.systems.as_mut().expect("initialized systems");
    sys.vacuum =
        d.vacuum.map(|v| VacuumState { suction_pa: if cold { 0.0 } else { vacuum_target(s.rpm, false, v) } });
    sys.pitot_static = d.pitot_static.map(|_| PitotStaticState {
        pitot_pressure_pa: air.pressure + impact_pressure(speed, air),
        static_pressure_pa: air.pressure,
        previous_static_pressure_pa: air.pressure,
        heater_temperature_k: air.temperature,
    });
}

pub(super) fn finish(
    base: &SimulationState,
    out: &mut SimulationState,
    c: SystemsControls,
    env: &EnvironmentSnapshot,
    d: &SystemsDefinition,
    power: electrical::Supply,
    h: f64,
) {
    if d.vacuum.is_none() && d.pitot_static.is_none() {
        return;
    }
    let previous = base.systems.as_ref().expect("validated systems");
    let air = atmosphere(out, env);
    #[cfg(test)]
    let air_vel = crate::wind::field::active_field().map_or_else(
        || crate::aerodynamics::wind_at(env, out.time, out.position),
        |f| f.air_at_pitot(out.position),
    );
    #[cfg(not(test))]
    let air_vel = crate::aerodynamics::wind_at(env, out.time, out.position);
    let speed = norm(sub(out.velocity, air_vel));
    let sys = out.systems.as_mut().expect("validated systems");
    if let (Some(v), Some(old)) = (d.vacuum, previous.vacuum) {
        let target = vacuum_target(out.rpm, previous.faults.vacuum_failed, v);
        sys.vacuum = Some(VacuumState {
            suction_pa: lag(
                old.suction_pa,
                target,
                h,
                if target > old.suction_pa { v.rise_time_s } else { v.decay_time_s },
            ),
        });
    }
    if let (Some(p), Some(old)) = (d.pitot_static, previous.pitot_static) {
        let f = previous.faults;
        let target = if !f.pitot_inlet_blocked {
            Some(air.pressure + impact_pressure(speed, air))
        } else if !f.pitot_drain_blocked {
            // Open drain vents the obstructed inlet line to ambient, not the trapped static line.
            Some(air.pressure)
        } else {
            None
        };
        let static_pressure_pa = static_target(air, c, f, p)
            .map_or(old.static_pressure_pa, |t| lag(old.static_pressure_pa, t, h, p.line_response_time_s));
        let heater = if heater_powered(d, power) {
            let ratio = power.voltage / d.electrical.battery.nominal_voltage_v;
            p.heater_delta_k * ratio * ratio
        } else {
            0.0
        };
        let target_temperature = air.temperature + heater;
        sys.pitot_static = Some(PitotStaticState {
            pitot_pressure_pa: target
                .map_or(old.pitot_pressure_pa, |t| lag(old.pitot_pressure_pa, t, h, p.line_response_time_s)),
            static_pressure_pa,
            previous_static_pressure_pa: old.static_pressure_pa,
            heater_temperature_k: lag(
                old.heater_temperature_k,
                target_temperature,
                h,
                if target_temperature > old.heater_temperature_k {
                    p.heater_rise_time_s
                } else {
                    p.heater_cooling_time_s
                },
            ),
        });
    }
}

pub(super) fn vacuum_frame(s: &SimulationState, d: &SystemsDefinition) -> Option<VacuumFrame> {
    let v = d.vacuum?;
    let m = s.systems.as_ref()?.vacuum?;
    Some(VacuumFrame {
        suction_pa: m.suction_pa,
        gyro_supply_valid: m.suction_pa >= v.gyro_minimum_suction_pa,
    })
}
pub(super) fn pitot_frame(
    s: &SimulationState,
    c: SystemsControls,
    env: &EnvironmentSnapshot,
    d: &SystemsDefinition,
    heater_powered: bool,
) -> Option<PitotStaticFrame> {
    let p = d.pitot_static?;
    let sys = s.systems.as_ref()?;
    let m = sys.pitot_static?;
    let target = static_target(atmosphere(s, env), c, sys.faults, p);
    // The line ODE gives an instantaneous VSI, independent of the previous substep's dt.
    // That is essential for resumed memory and the four accepted contact substeps per tick.
    let pressure_rate = target.map_or(0.0, |t| (t - m.static_pressure_pa) / p.line_response_time_s);
    let altitude_valid = target.is_some();
    Some(PitotStaticFrame {
        pitot_pressure_pa: m.pitot_pressure_pa,
        static_pressure_pa: m.static_pressure_pa,
        indicated_airspeed_mps: airspeed(m.pitot_pressure_pa - m.static_pressure_pa),
        pressure_altitude_m: crate::atmosphere::altitude_from_pressure(m.static_pressure_pa),
        vertical_speed_mps: crate::atmosphere::altitude_pressure_rate(m.static_pressure_pa, pressure_rate),
        airspeed_valid: !sys.faults.pitot_inlet_blocked && altitude_valid,
        altitude_valid,
        vertical_speed_valid: altitude_valid,
        heater_powered,
    })
}

/// Guidance sees physical indicated sources; public raw sensors retain their legacy meaning.
pub(crate) fn guidance(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    raw: &mut SensorFrame,
) {
    let Some(d) = &a.systems else { return };
    if let Some(v) = vacuum_frame(s, d) {
        raw.valid &= v.gyro_supply_valid;
    }
    if let Some(p) = pitot_frame(s, resolve(c, d), env, d, false) {
        raw.ias = p.indicated_airspeed_mps;
        raw.pressure_altitude = p.pressure_altitude_m;
        raw.altitude_indicated =
            crate::atmosphere::altitude_from_pressure_with_qnh(p.static_pressure_pa, env.weather.qnh);
        raw.vertical_speed = p.vertical_speed_mps;
        raw.valid &= p.airspeed_valid && p.altitude_valid && p.vertical_speed_valid;
    }
}

pub(crate) fn guidance_valid(s: &SimulationState, c: &Controls, a: &AircraftDefinition) -> bool {
    let Some(d) = &a.systems else { return true };
    let Some(sys) = &s.systems else { return false };
    vacuum_frame(s, d).is_none_or(|v| v.gyro_supply_valid)
        && (d.pitot_static.is_none()
            || (!sys.faults.pitot_inlet_blocked
                && (!sys.faults.static_port_blocked || resolve(c, d).alternate_static)))
}

pub(super) fn heater_is_powered(d: &SystemsDefinition, p: electrical::Supply) -> bool {
    heater_powered(d, p)
}
