//! Sensor measurements from dynamics, with source validity and altitude semantics.
use crate::{
    aerodynamics::{evaluate_forces_for_strips, evaluate_forces_internal, evaluate_forces_legacy_view},
    atmosphere::{altitude_at_qnh, altitude_from_pressure, calibrated_airspeed},
    error::SimError,
    strips::live::Air,
    types::*,
};
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::{geodesy::*, math::*};
pub fn read_sensors(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
) -> Result<SensorFrame, SimError> {
    read_sensors_with_force(s, c, env, a, None)
}
/// [`read_sensors`], the slip and load factor read from `force`, the force without gravity on
/// the airframe, body axes, N, where it is given (M7's ground model), not from the legacy force.
pub(crate) fn read_sensors_with_force(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    force: Option<Vec3>,
) -> Result<SensorFrame, SimError> {
    read_sensors_inner(s, c, env, a, force, || evaluate_forces_internal(s, c, env, a))
}

/// Borrowed variant of [`read_sensors_with_force`] for already-validated flight-model
/// installations, avoiding per-tick `AircraftDefinition` clones.
pub(crate) fn read_sensors_with_force_legacy_view(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    force: Option<Vec3>,
) -> Result<SensorFrame, SimError> {
    read_sensors_on(s, c, env, a, force, Air::Legacy)
}

/// [`read_sensors_with_force_legacy_view`] on `air`'s airframe: with the strips, the stall value is
/// their warning, and the slip and load factor, where `force` isn't given, come from their force
/// (docs/design/m7-strip-step5.md, item 7).
pub(crate) fn read_sensors_on(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    force: Option<Vec3>,
    air: Air,
) -> Result<SensorFrame, SimError> {
    read_sensors_inner(s, c, env, a, force, || match air {
        Air::Legacy => evaluate_forces_legacy_view(s, c, env, a),
        Air::Strips(strips) => strips.forces(s, c, env, a),
        Air::Without(propeller) => evaluate_forces_for_strips(s, c, env, a, propeller),
    })
}

fn read_sensors_inner(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    force: Option<Vec3>,
    forces: impl FnOnce() -> Result<ForceResult, SimError>,
) -> Result<SensorFrame, SimError> {
    let location = from_ecef(s.position);
    let terrain = env.terrain.sample(location.lat, location.lon);
    let [n, e, d] = ned_basis(location.lat, location.lon);
    let attitude = qmul(qconj(ned_quaternion(location.lat, location.lon)?), s.attitude);
    let angles = euler(attitude);
    let f = forces()?;
    let force = force.unwrap_or(f.force);
    let vn = dot(s.velocity, n);
    let ve = dot(s.velocity, e);
    let msl = location.altitude - env.terrain.geoid(location.lat, location.lon);
    let specific = unrotate(s.attitude, sub(s.velocity, f.wind));
    let rates = sub(s.omega, unrotate(s.attitude, EARTH_RATE));
    let pressure_altitude = altitude_from_pressure(f.atmosphere.pressure);
    let mut sample = SensorFrame {
        time: s.time,
        utc: env.utc + s.time * 1000.0,
        location,
        msl,
        agl: f.agl,
        ias: calibrated_airspeed(f.tas, &f.atmosphere),
        tas: f.tas,
        mach: f.tas / f.atmosphere.sound_speed,
        ground_speed: hypot(&[vn, ve]),
        altitude_indicated: altitude_at_qnh(f.atmosphere.pressure, env.weather.qnh, pressure_altitude),
        pressure_altitude,
        vertical_speed: -dot(s.velocity, d),
        roll: angles[0],
        pitch: angles[1],
        heading: wrap360(angles[2] / DEG),
        track: wrap360(fdlibm::atan2(ve, vn) / DEG),
        roll_rate: rates[0],
        pitch_rate: rates[1],
        yaw_rate: rates[2],
        alpha: f.alpha,
        beta: f.beta,
        slip: fdlibm::atan2(force[1], max(1.0, -force[2])),
        load_factor: -force[2] / f.mass / normal_gravity(location.lat, location.altitude),
        rpm: s.rpm,
        fuel: s.fuel,
        fuel_flow: f.fuel_flow,
        throttle: c.throttle,
        flaps: s.surfaces[3] / a.limits.flaps,
        trim: c.trim,
        stall: f.stall,
        weight_on_wheels: f.gear_loads.iter().any(|v| *v > 50.0),
        gear_loads: f.gear_loads,
        valid: env.terrain.ready(location.lat, location.lon) && norm(specific) < 400.0,
        crashed: s.crashed,
        terrain_quality: terrain.quality,
    };
    if ![
        sample.time,
        sample.utc,
        sample.msl,
        sample.agl,
        sample.ias,
        sample.tas,
        sample.mach,
        sample.ground_speed,
        sample.altitude_indicated,
        sample.pressure_altitude,
        sample.vertical_speed,
        sample.roll,
        sample.pitch,
        sample.heading,
        sample.track,
        sample.roll_rate,
        sample.pitch_rate,
        sample.yaw_rate,
        sample.alpha,
        sample.beta,
        sample.slip,
        sample.load_factor,
        sample.rpm,
        sample.fuel,
        sample.fuel_flow,
        sample.throttle,
        sample.flaps,
        sample.trim,
        sample.stall,
    ]
    .iter()
    .all(|v| v.is_finite())
    {
        sample.valid = false;
    }
    Ok(sample)
}
