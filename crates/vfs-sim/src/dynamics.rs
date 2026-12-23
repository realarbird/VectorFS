//! ECEF rigid-body dynamics and source-compatible contact subdivision.
use crate::{
    aerodynamics::{evaluate_forces_internal, evaluate_forces_legacy_view},
    error::SimError,
    integrator::rk4,
    types::*,
};
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::{geodesy::*, math::*};
pub const PHYSICS_DT: f64 = 1.0 / 120.0;
pub(crate) const FLAP_TIME_S: f64 = 1.5;
pub(crate) const FLAP_MAX_RATE_RAD_S: f64 = 0.07;
pub type PackedState = [f64; 25];

/// Copy every `Copy` field of `s` onto the stack with `flight_model: None` (zero heap allocations).
#[inline]
pub(crate) fn copy_without_flight_model(s: &SimulationState) -> SimulationState {
    SimulationState {
        time: s.time,
        position: s.position,
        velocity: s.velocity,
        attitude: s.attitude,
        omega: s.omega,
        fuel: s.fuel,
        rpm: s.rpm,
        surfaces: s.surfaces,
        wheels: s.wheels,
        friction: s.friction,
        contact_mode: s.contact_mode,
        rng: s.rng,
        crashed: s.crashed,
        systems: s.systems.clone(),
        flight_model: None,
    }
}

pub fn pack(s: &SimulationState) -> PackedState {
    [
        s.position[0],
        s.position[1],
        s.position[2],
        s.velocity[0],
        s.velocity[1],
        s.velocity[2],
        s.attitude[0],
        s.attitude[1],
        s.attitude[2],
        s.attitude[3],
        s.omega[0],
        s.omega[1],
        s.omega[2],
        s.fuel,
        s.rpm,
        s.surfaces[0],
        s.surfaces[1],
        s.surfaces[2],
        s.surfaces[3],
        s.wheels[0],
        s.wheels[1],
        s.wheels[2],
        s.friction[0],
        s.friction[1],
        s.friction[2],
    ]
}
pub fn unpack(x: &PackedState, base: &SimulationState, time: f64) -> SimulationState {
    SimulationState {
        time,
        position: [x[0], x[1], x[2]],
        velocity: [x[3], x[4], x[5]],
        attitude: [x[6], x[7], x[8], x[9]],
        omega: [x[10], x[11], x[12]],
        fuel: x[13],
        rpm: x[14],
        surfaces: [x[15], x[16], x[17], x[18]],
        wheels: [x[19], x[20], x[21]],
        friction: [x[22], x[23], x[24]],
        ..base.clone()
    }
}
pub fn derivatives(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
) -> Result<PackedState, SimError> {
    derivatives_inner(s, c, env, a, true)
}

fn derivatives_inner(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    check_flight_model: bool,
) -> Result<PackedState, SimError> {
    if check_flight_model {
        crate::validation::checked_flight_model(Some(s), a)?;
    }
    let normalized = SimulationState { attitude: qnormalize(s.attitude)?, ..copy_without_flight_model(s) };
    let f = evaluate_forces_legacy_view(&normalized, c, env, a)?;
    derivatives_from(s, c, a, &f)
}

/// The packed state's rates from a force result at `s` (docs/design/m7-strip-step4.md, item 3):
/// the translation, the quaternion, the angular rates by the inertia, the fuel flow, the RPM, the
/// surfaces' actuators, the wheels and the friction. `derivatives_inner` calls it with the
/// legacy's forces; slice 2's strips and their test-only flight harness, with their own.
pub(crate) fn derivatives_from(
    s: &SimulationState,
    c: &Controls,
    a: &AircraftDefinition,
    f: &ForceResult,
) -> Result<PackedState, SimError> {
    let g = from_ecef(s.position);
    let down = ned_basis(g.lat, g.lon)[2];
    let acceleration = add(
        add(
            scale(rotate(qnormalize(s.attitude)?, f.force), 1.0 / f.mass),
            scale(down, normal_gravity(g.lat, g.altitude)),
        ),
        scale(cross(EARTH_RATE, s.velocity), -2.0),
    );
    let w_earth = sub(s.omega, unrotate(qnormalize(s.attitude)?, EARTH_RATE));
    let qd = qmul(s.attitude, [0.0, w_earth[0], w_earth[1], w_earth[2]]);
    let angular = mat_vec(inverse(f.inertia)?, sub(f.moment, cross(s.omega, mat_vec(f.inertia, s.omega))));
    let targets = [
        c.elevator * a.limits.elevator,
        c.aileron * a.limits.aileron,
        c.rudder * a.limits.rudder,
        c.flaps * a.limits.flaps,
    ];
    let mut rates: [f64; 4] = std::array::from_fn(|i| {
        clamp(
            (targets[i] - s.surfaces[i]) / if i == 3 { FLAP_TIME_S } else { 0.09 },
            -if i == 3 { FLAP_MAX_RATE_RAD_S } else { 1.8 },
            if i == 3 { FLAP_MAX_RATE_RAD_S } else { 1.8 },
        )
    });
    if let Some(gain) = crate::systems::flap_rate_gain(s, c, a)
        && gain != 1.0
    {
        rates[3] *= gain;
    }
    Ok([
        s.velocity[0],
        s.velocity[1],
        s.velocity[2],
        acceleration[0],
        acceleration[1],
        acceleration[2],
        qd[0] * 0.5,
        qd[1] * 0.5,
        qd[2] * 0.5,
        qd[3] * 0.5,
        angular[0],
        angular[1],
        angular[2],
        -f.fuel_flow,
        f.rpm_derivative,
        rates[0],
        rates[1],
        rates[2],
        rates[3],
        f.wheel_derivatives[0],
        f.wheel_derivatives[1],
        f.wheel_derivatives[2],
        f.friction_derivatives[0],
        f.friction_derivatives[1],
        f.friction_derivatives[2],
    ])
}
fn relax(
    state: &mut SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    half: f64,
    check_flight_model: bool,
) -> Result<(), SimError> {
    let f = if check_flight_model {
        evaluate_forces_internal(state, c, env, a)?
    } else {
        evaluate_forces_legacy_view(state, c, env, a)?
    };
    state.friction = std::array::from_fn(|i| {
        f.friction_targets[i]
            + (state.friction[i] - f.friction_targets[i]) * fdlibm::exp(-f.friction_rates[i] * half)
    });
    Ok(())
}
pub fn advance(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    dt: f64,
) -> Result<SimulationState, SimError> {
    advance_with_autopilot(s, c, env, a, dt, false)
}

pub(crate) fn advance_with_autopilot(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    dt: f64,
    autopilot: bool,
) -> Result<SimulationState, SimError> {
    if !dt.is_finite() || dt <= 0.0 || dt > PHYSICS_DT + 1e-10 {
        return Err(SimError::InvalidTimestep);
    }
    if s.crashed {
        return Ok(s.clone());
    }
    if let Some(wind) = crate::wind::field::installed(a, s) {
        return crate::wind::field::advance_with_wind(s, c, env, a, wind, dt, autopilot);
    }
    // M7's contact branch for its one installation, admitted by identity (adapter step 4,
    // docs/design/m7-adapter-step4.md); every other flight runs on below.
    if let Some(ground) = crate::ground::live::installed(a, s) {
        return crate::ground::live::advance(s, c, env, a, ground, dt, autopilot);
    }
    advance_core(s, c, env, a, dt, autopilot, true, None)
}

/// Borrowed legacy dynamics step for already-validated flight-model installations (`ground::live`
/// airborne ticks and `wind::field` ticks): zero `AircraftDefinition` clones and zero
/// `SimulationState.flight_model` heap allocations.
#[allow(clippy::too_many_arguments)]
pub(crate) fn advance_legacy_view(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    dt: f64,
    autopilot: bool,
    precomputed_geo: Option<Geodetic>,
) -> Result<SimulationState, SimError> {
    if !dt.is_finite() || dt <= 0.0 || dt > PHYSICS_DT + 1e-10 {
        return Err(SimError::InvalidTimestep);
    }
    if s.crashed {
        return Ok(copy_without_flight_model(s));
    }
    advance_core(s, c, env, a, dt, autopilot, false, precomputed_geo)
}

#[allow(clippy::too_many_arguments)]
fn advance_core(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    dt: f64,
    autopilot: bool,
    check_flight_model: bool,
    precomputed_geo: Option<Geodetic>,
) -> Result<SimulationState, SimError> {
    if a.systems.is_some() || s.systems.is_some() || c.systems.is_some() {
        crate::systems::checked_pair(s, c, a)?;
    }
    let geo = precomputed_geo.unwrap_or_else(|| from_ecef(s.position));
    let ground = env.terrain.sample(geo.lat, geo.lon).height_ellipsoid;
    let agl = geo.altitude - ground;
    let contact_mode = if s.contact_mode { agl < 3.0 } else { agl < 2.0 };
    let n = if contact_mode { 4 } else { 1 };
    let h = dt / f64::from(n);
    let mut state = if check_flight_model {
        SimulationState { contact_mode, ..s.clone() }
    } else {
        SimulationState { contact_mode, ..copy_without_flight_model(s) }
    };
    for _ in 0..n {
        crate::systems::prepare(&mut state, c, a, h, autopilot);
        if contact_mode {
            relax(&mut state, c, env, a, h / 2.0, check_flight_model)?;
        }
        state = step_from(state, c, env, a, h, autopilot, |probe| {
            derivatives_inner(probe, c, env, a, check_flight_model)
        })?;
        if contact_mode {
            relax(&mut state, c, env, a, h / 2.0, check_flight_model)?;
        }
        if below_the_crash_height(&state, env) {
            state.crashed = true;
            break;
        }
    }
    Ok(state)
}

/// One RK4 step of `h` from `base` on `rates`, with M3's systems as [`advance_core`] runs them:
/// the fuel allocated at every stage, then the accepted step allocated, normalized, clamped and
/// finished. The legacy's rates are `derivatives_inner`'s; slice 2's strips give their own
/// (docs/design/m7-strip-step5.md, item 3).
pub(crate) fn step_from(
    base: SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    h: f64,
    autopilot: bool,
    mut rates: impl FnMut(&SimulationState) -> Result<PackedState, SimError>,
) -> Result<SimulationState, SimError> {
    let result = rk4(&pack(&base), base.time, h, |time, x| {
        let mut probe = unpack(x, &base, time);
        crate::systems::allocate(&base, &mut probe, c, a)?;
        rates(&probe)
    })?;
    let mut state = unpack(&result, &base, base.time + h);
    crate::systems::allocate(&base, &mut state, c, a)?;
    state.attitude = qnormalize(state.attitude)?;
    state.fuel = max(0.0, state.fuel);
    state.rpm = max(0.0, state.rpm);
    crate::systems::finish(&base, &mut state, c, env, a, h, autopilot)?;
    Ok(state)
}

/// The crash rule: the CG under 0.4 m above the terrain below it.
pub(crate) fn below_the_crash_height(s: &SimulationState, env: &EnvironmentSnapshot) -> bool {
    let here = from_ecef(s.position);
    here.altitude - env.terrain.sample(here.lat, here.lon).height_ellipsoid < 0.4
}
