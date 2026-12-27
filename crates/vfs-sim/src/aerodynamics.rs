//! Component-build-up aerodynamics, fixed-pitch propulsion and dissipative contact.
use crate::{
    atmosphere::{isa_with_qnh, isa_without_viscosity},
    error::SimError,
    types::*,
};
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::{flight_model::PropellerFactorsDefinition, geodesy::*, math::*};

#[derive(Debug, Clone, Copy)]
pub struct MassProperties {
    pub mass: f64,
    pub cg: Vec3,
    pub inertia: Mat3,
}
/// The advance ratio from which the standing thrust's factor does nothing: under every full-throttle
/// row of the air fit.
const STANDING_THRUST_ENDS: f64 = 0.42;

/// What a factor on the standing propeller's thrust leaves of itself at `advance`, V/nD
/// (docs/design/m7-low-speed-thrust.md, section 2): all of it at 0, none from 0.42 up.
pub(crate) fn low_speed_thrust(standing: f64, advance: f64) -> f64 {
    if advance >= STANDING_THRUST_ENDS {
        return 1.0;
    }
    1.0 + (standing - 1.0) * fdlibm::pow(1.0 - advance / STANDING_THRUST_ENDS, 1.1)
}

pub fn mass_properties(a: &AircraftDefinition, fuel: f64) -> MassProperties {
    let dry = a.empty_mass + a.payload_mass;
    let mass = dry + max(0.0, fuel);
    let cg = scale(a.fuel_position, max(0.0, fuel) / mass);
    let mut inertia = a.empty_inertia;
    for (m, r) in [
        (dry, scale(cg, -1.0)),
        (max(0.0, fuel) / 2.0, sub(add(a.fuel_position, [0.0, -2.2, 0.0]), cg)),
        (max(0.0, fuel) / 2.0, sub(add(a.fuel_position, [0.0, 2.2, 0.0]), cg)),
    ] {
        let rr = dot(r, r);
        for i in 0..3 {
            for j in 0..3 {
                inertia[i * 3 + j] += m * ((if i == j { rr } else { 0.0 }) - r[i] * r[j]);
            }
        }
    }
    MassProperties { mass, cg, inertia }
}
#[derive(Debug, Clone, Copy)]
pub struct LiftPolar {
    pub cl: f64,
    pub separation: f64,
}
pub fn lift_polar(alpha: f64, zero_lift: f64, slope: f64, cl_max: f64) -> LiftPolar {
    lift_polar_with_critical(alpha, zero_lift, slope, cl_max, 15.5 * DEG)
}
pub fn lift_polar_with_critical(
    alpha: f64,
    zero_lift: f64,
    slope: f64,
    cl_max: f64,
    critical: f64,
) -> LiftPolar {
    let separation = smoothstep(critical, critical + 12.0 * DEG, fdlibm::fabs(alpha));
    let attached = clamp(zero_lift + slope * alpha, -cl_max, cl_max);
    LiftPolar { cl: lerp(attached, 1.05 * fdlibm::sin(2.0 * alpha), separation), separation }
}
#[cfg(test)]
thread_local! {
    /// Test-only: how fast all the air rises, m/s, in both models' winds (m7-altitude-hold.md, AH6).
    pub(crate) static RISING_AIR: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}
/// A continuous seeded field; RK stages never consume RNG values.
pub fn wind_at(env: &EnvironmentSnapshot, time: f64, position: Vec3) -> Vec3 {
    let g = from_ecef(position);
    let [n, e, d] = ned_basis(g.lat, g.lon);
    let w = env.weather;
    let dir = w.wind_direction * DEG;
    let phase = f64::from(env.turbulence_seed) * 0.0000137;
    let spatial = (position[0] + position[1] * 0.71 + position[2] * 0.19) * 0.0002;
    let gust = max(0.0, w.gust - w.wind_speed) * (0.5 + 0.5 * fdlibm::sin(time * 0.43 + phase));
    let intensity = w.turbulence * 3.0;
    let down = intensity * 0.6 * fdlibm::sin(1.7 * time + phase * 1.9);
    #[cfg(test)]
    let down = down - RISING_AIR.with(std::cell::Cell::get);
    add(
        add(
            scale(
                n,
                -fdlibm::cos(dir) * (w.wind_speed + gust)
                    + intensity * fdlibm::sin(0.71 * time + spatial + phase),
            ),
            scale(
                e,
                -fdlibm::sin(dir) * (w.wind_speed + gust)
                    + intensity * fdlibm::sin(1.13 * time - spatial + phase * 1.3),
            ),
        ),
        scale(d, down),
    )
}
pub fn evaluate_forces(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
) -> Result<ForceResult, SimError> {
    forces(s, c, env, a, false, true, isa_with_qnh, Airframe::Legacy, PropellerFactorsDefinition::UNCHANGED)
}

/// [`evaluate_forces`] for the crate's own evaluations, whose results are never published: the
/// atmosphere's viscosity, which none of them reads, isn't computed and is NaN
/// (docs/design/m7-tick-cost-proposal.md, item 4). Every other field is the same bits.
pub(crate) fn evaluate_forces_internal(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
) -> Result<ForceResult, SimError> {
    forces(
        s,
        c,
        env,
        a,
        false,
        true,
        isa_without_viscosity,
        Airframe::Legacy,
        PropellerFactorsDefinition::UNCHANGED,
    )
}

/// Internal legacy force evaluation on a borrowed aircraft and state whose flight model has
/// already been validated by an admitted evaluator (avoids per-tick `AircraftDefinition` clones).
/// Like [`evaluate_forces_internal`], its results are never published, and the viscosity is NaN.
pub(crate) fn evaluate_forces_legacy_view(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
) -> Result<ForceResult, SimError> {
    forces(
        s,
        c,
        env,
        a,
        false,
        false,
        isa_without_viscosity,
        Airframe::Legacy,
        PropellerFactorsDefinition::UNCHANGED,
    )
}

/// The legacy evaluator without the airframe's aerodynamics (docs/design/m7-strip-step4.md,
/// item 2): the propeller, its torque and gyroscopic moment, the crash points and the gear, with
/// `stall` 0. For slice 2's strips, which are the airframe's aerodynamics in their place. Like
/// [`evaluate_forces_legacy_view`], its results are never published, the viscosity is NaN, and
/// the flight model isn't checked: its callers have, the strips' branch (`strips::live`) by its
/// admission, and their test-only flight harness by refusing an aircraft with one.
///
/// `propeller` is the strip group's own. It's an argument, not read from `a`, because the contact
/// tick's aircraft carry no flight model, where a missing factor would pass for 1.
pub(crate) fn evaluate_forces_for_strips(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    propeller: PropellerFactorsDefinition,
) -> Result<ForceResult, SimError> {
    forces(s, c, env, a, false, false, isa_without_viscosity, Airframe::None, propeller)
}

/// [`evaluate_forces_for_strips`] with the propeller as it is, for the harnesses, which apply the
/// factors themselves, and the gates. Test-only, so production can't leave the factors out.
#[cfg(test)]
pub(crate) fn evaluate_forces_without_airframe(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
) -> Result<ForceResult, SimError> {
    evaluate_forces_for_strips(s, c, env, a, PropellerFactorsDefinition::UNCHANGED)
}

/// The airspeed at and above which `evaluate_forces_faded_downwash` is the legacy evaluator, m/s.
const DOWNWASH_FADE_MPS: f64 = 2.0;

/// The legacy evaluator with the horizontal tail's downwash faded in from rest, smoothstep to
/// `DOWNWASH_FADE_MPS` true airspeed: for M7's ground branch (`ground::live`, for its one
/// installation), which stands a braked aircraft still on stiff contacts. The
/// legacy downwash is 0.38 of the freestream's angle of attack at any airspeed. At rest that
/// angle is the direction of whatever slight motion the aircraft has, so it swings between near
/// 0 and near 180 degrees each time the motion reverses, and the propwash carries the swing to
/// the tail: on the braked trainer at idle, about 40 N and 120 N m in phase with its rocking on
/// the struts, feeding that rocking about 0.7 W and holding it in a limit cycle. A wing's
/// downwash grows with its lift, which vanishes at rest.
pub(crate) fn evaluate_forces_faded_downwash(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
) -> Result<ForceResult, SimError> {
    forces(
        s,
        c,
        env,
        a,
        true,
        true,
        isa_without_viscosity,
        Airframe::Legacy,
        PropellerFactorsDefinition::UNCHANGED,
    )
}

/// Whether [`forces`] includes the airframe's aerodynamics (docs/design/m7-strip-step4.md,
/// item 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Airframe {
    /// The legacy's: every evaluator but [`evaluate_forces_for_strips`].
    Legacy,
    /// Without the four surfaces' loop, the body terms and the buffet.
    None,
}

#[allow(clippy::too_many_arguments)]
fn forces(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    fade_downwash: bool,
    check_flight_model: bool,
    air: fn(f64, f64, f64) -> Atmosphere,
    airframe: Airframe,
    propeller: PropellerFactorsDefinition,
) -> Result<ForceResult, SimError> {
    if check_flight_model {
        crate::validation::checked_flight_model(Some(s), a)?;
    }
    if a.gear.len() != 3
        || a.prop_diameter <= 0.0
        || a.prop_inertia <= 0.0
        || a.wing_span <= 0.0
        || a.wing_area <= 0.0
        || a.limits.flaps <= 0.0
        || a.gear.iter().any(|g| g.wheel_inertia <= 0.0)
    {
        return Err(SimError::InvalidInput("aircraft dimensions or gear"));
    }
    let geo = from_ecef(s.position);
    let terrain = env.terrain.sample(geo.lat, geo.lon);
    let msl = geo.altitude - env.terrain.geoid(geo.lat, geo.lon);
    let atmosphere = air(msl, env.weather.temperature_delta, env.weather.qnh);
    let MassProperties { mass, cg, inertia } = mass_properties(a, s.fuel);
    let (wind, has_active_wind) = crate::wind::field::with_active_field_ref(|f| match f {
        Some(f) => (f.air_at_cg(s.position), true),
        None => (wind_at(env, s.time, s.position), false),
    });
    let v = unrotate(s.attitude, sub(s.velocity, wind));
    let tas = norm(v);
    let omega = sub(s.omega, unrotate(s.attitude, EARTH_RATE));
    let alpha = fdlibm::atan2(v[2], v[0]);
    let beta = fdlibm::atan2(v[1], hypot(&[v[0], v[2]]));
    let dynamic_pressure = 0.5 * atmosphere.density * tas * tas;
    let agl = geo.altitude - terrain.height_ellipsoid;
    let turns = max(0.0, s.rpm) / 60.0;
    let advance = tas / (max(turns, 3.0) * a.prop_diameter);
    let j = min(advance, 1.25);
    let past = max(0.0, advance - 1.25);
    let cp_at = |x: f64| {
        0.06 - 0.022183073826246576 * x + 0.058567973629838316 * x * x - 0.07998938158019016 * x * x * x
    };
    let cp_slope =
        -0.022183073826246576 + 2.0 * 0.058567973629838316 * 1.25 - 3.0 * 0.07998938158019016 * (1.25 * 1.25);
    let cp = clamp(cp_at(j) + cp_slope * past, -0.05, 0.075);
    let cq = cp / (2.0 * std::f64::consts::PI);
    let ct = clamp(
        0.065 + 0.005 * smoothstep(0.0, 0.4, j) + 0.073 * j - 0.143 * j * j
            + (0.073 - 2.0 * 0.143 * 1.25) * past,
        -0.09,
        0.09,
    ) - 0.04 * smoothstep(0.85, 1.1, advance);
    let thrust = ct
        * atmosphere.density
        * turns
        * turns
        * fdlibm::pow(a.prop_diameter, 4.0)
        * propeller.thrust_factor
        * low_speed_thrust(propeller.standing_thrust_factor, advance);
    let prop_torque =
        cq * atmosphere.density * turns * turns * fdlibm::pow(a.prop_diameter, 5.0) * propeller.power_factor;
    let rpm_ratio = s.rpm / 2700.0;
    let rpm_diff = rpm_ratio - 0.8;
    let torque_shape = clamp((1.0 - 0.32 * (rpm_diff * rpm_diff)) / 0.9872, 0.1, 1.02);
    let charge = (atmosphere.pressure / 101325.0)
        * fdlibm::pow(288.15 / atmosphere.temperature, a.engine_loss.induction_exponent);
    let pressure_deficit = max(0.0, 1.0 - atmosphere.pressure / 101325.0);
    let rpm_deficit = max(0.0, 1.0 - rpm_ratio);
    let filling = max(
        0.0,
        1.0 - a.engine_loss.rpm_efficiency_loss
            * fdlibm::pow(pressure_deficit, 3.0)
            * (rpm_deficit * rpm_deficit),
    );
    let altitude_power = max(0.0, charge - a.engine_loss.pumping_fraction * pressure_deficit) * filling;
    let torque = if s.fuel > 0.0 {
        ((c.throttle * a.power) / ((2700.0 * std::f64::consts::PI) / 30.0)) * torque_shape * altitude_power
    } else {
        0.0
    };
    let fuel_flow = if s.fuel > 0.0 && s.rpm > 300.0 {
        max(0.0, (torque * s.rpm * std::f64::consts::PI) / 30.0) * 6.45e-8 + 0.00122
    } else {
        0.0
    };
    let (torque, fuel_flow) = crate::systems::propulsion(s, c, a, torque, fuel_flow)?;
    let rpm_derivative = (((torque - prop_torque - 2.0 * fdlibm::tanh(s.rpm / 80.0)) / a.prop_inertia)
        * 30.0)
        / std::f64::consts::PI;
    let mut force = [thrust, 0.0, 0.0];
    let mut moment = [-torque, 0.0, 0.0];
    let mut stall = 0.0;
    moment = sub(moment, cross(omega, [(a.prop_inertia * s.rpm * std::f64::consts::PI) / 30.0, 0.0, 0.0]));
    // The airframe's aerodynamics: the four surfaces' loop, the body terms and the buffet, which
    // are contiguous. Without them (`Airframe::None`), slice 2's strips stand in their place.
    if airframe == Airframe::Legacy {
        let flap = s.surfaces[3];
        let flap_fraction = flap / a.limits.flaps;
        for surf in &a.surfaces {
            let r = sub(surf.position, cg);
            let mut local = add(v, cross(omega, r));
            if has_active_wind {
                local = sub(
                    local,
                    crate::wind::field::with_active_field_ref(|f| {
                        f.map_or([0.0; 3], |f| f.gradient_body_at(s.attitude, r))
                    }),
                );
            }
            if matches!(surf.kind, SurfaceKind::Tail | SurfaceKind::Fin) {
                let half = a.prop_diameter / 2.0;
                let wash = fdlibm::sqrt(
                    v[0] * v[0]
                        + (max(0.0, thrust) * 2.0)
                            / (atmosphere.density * std::f64::consts::PI * (half * half)),
                );
                local = [lerp(local[0], wash, 0.42), local[1], local[2]];
            }
            let speed = norm(local);
            let q = 0.5 * atmosphere.density * speed * speed;
            if surf.kind == SurfaceKind::Fin {
                let b = fdlibm::atan2(local[1], hypot(&[local[0], local[2]])) + s.surfaces[2] * 0.65;
                let polar = lift_polar_with_critical(b, 0.0, surf.lift_slope, surf.cl_max, 22.0 * DEG);
                let fy = -q * surf.area * polar.cl;
                let drag = q
                    * surf.area
                    * (surf.cd0
                        + (polar.cl * polar.cl)
                            / (std::f64::consts::PI
                                * ((surf.span * surf.span) / surf.area)
                                * surf.efficiency));
                let f = [-drag, fy, 0.0];
                force = add(force, f);
                moment = add(moment, cross(r, f));
                continue;
            }
            let mut local_alpha = fdlibm::atan2(local[2], local[0]) + surf.incidence;
            if surf.kind == SurfaceKind::Wing {
                local_alpha += -surf.side * s.surfaces[1] * 0.32 + flap * 0.12;
            } else {
                let downwash = if fade_downwash {
                    0.38 * alpha * smoothstep(0.0, DOWNWASH_FADE_MPS, tas)
                } else {
                    0.38 * alpha
                };
                local_alpha -= downwash + s.surfaces[0] * 0.65 + c.trim * a.limits.trim;
            }
            let wing = surf.kind == SurfaceKind::Wing;
            let polar = lift_polar(
                local_alpha,
                surf.zero_lift + if wing { 0.4 * flap_fraction } else { 0.0 },
                surf.lift_slope,
                surf.cl_max + if wing { 0.25 * flap_fraction } else { 0.0 },
            );
            if wing {
                stall = max(
                    stall,
                    smoothstep((12.0 - 2.5 * flap_fraction) * DEG, 20.0 * DEG, fdlibm::fabs(local_alpha)),
                );
            }
            let aspect = (surf.span * surf.span) / (if wing { a.wing_area } else { surf.area });
            let height = max(0.1, agl - surf.position[2]);
            let ratio = (16.0 * height) / a.wing_span;
            let ground = if wing { (ratio * ratio) / (1.0 + ratio * ratio) } else { 1.0 };
            let cl = polar.cl * (1.0 + (1.0 - ground) * 0.18);
            let sl = fdlibm::sin(local_alpha);
            let cd = surf.cd0
                + (ground * cl * cl) / (std::f64::consts::PI * aspect * surf.efficiency)
                + 1.4 * polar.separation * (sl * sl)
                + if wing { 0.03 * flap_fraction * flap_fraction } else { 0.0 };
            let lift = q * surf.area * cl;
            let drag = q * surf.area * cd;
            let flow = fdlibm::atan2(local[2], local[0]);
            let f = [
                lift * fdlibm::sin(flow) - drag * fdlibm::cos(flow),
                0.0,
                -lift * fdlibm::cos(flow) - drag * fdlibm::sin(flow),
            ];
            force = add(force, f);
            moment = add(moment, cross(r, f));
            if wing {
                moment[1] +=
                    q * surf.area * surf.chord * (-0.028 - 0.065 * flap_fraction - 0.13 * polar.separation);
            }
        }
        force = add(force, scale(unit(v), -dynamic_pressure * 0.19));
        force = add(
            force,
            [0.0, -dynamic_pressure * 0.9 * fdlibm::sin(beta), -dynamic_pressure * 0.5 * fdlibm::sin(alpha)],
        );
        moment[1] += stall
            * stall
            * dynamic_pressure
            * a.wing_area
            * a.chord
            * 0.0015
            * fdlibm::sin(39.0 * s.time + f64::from(s.rng) * 0.0001);
    }
    let mut gear_loads = [0.0; 3];
    let mut wheel_derivatives = [0.0; 3];
    let friction_derivatives = [0.0; 3];
    let mut friction_rates = [20.0; 3];
    let mut friction_targets = [0.0; 3];
    if agl < 8.0 {
        for point_body in
            [[-4.35, 0.0, 0.14], [0.0, 0.0, 0.55], [2.4, 0.0, 0.3], [0.0, -5.2, -0.65], [0.0, 5.2, -0.65]]
        {
            let r = sub(point_body, cg);
            let point = add(s.position, rotate(s.attitude, r));
            let g = from_ecef(point);
            let surface = env.terrain.sample(g.lat, g.lon);
            let depth = surface.height_ellipsoid - g.altitude;
            if depth <= 0.0 {
                continue;
            }
            let normal = unit(surface.normal);
            let velocity = add(s.velocity, rotate(s.attitude, cross(omega, r)));
            let vn = dot(velocity, normal);
            let load = max(0.0, 500000.0 * depth - 12000.0 * vn);
            let tangent = sub(velocity, scale(normal, vn));
            let friction = scale(unit(tangent), -0.25 * load * fdlibm::tanh(norm(tangent) / 0.25));
            let f = unrotate(s.attitude, add(scale(normal, load), friction));
            force = add(force, f);
            moment = add(moment, cross(r, f));
        }
    }
    for (i, gear) in a.gear.iter().enumerate() {
        let r = sub(gear.position, cg);
        let point = add(s.position, rotate(s.attitude, r));
        let pgeo = from_ecef(point);
        let sample = env.terrain.sample(pgeo.lat, pgeo.lon);
        let depth = gear.radius - (pgeo.altitude - sample.height_ellipsoid);
        let normal = unit(sample.normal);
        let pv = add(s.velocity, rotate(s.attitude, cross(omega, r)));
        let vn = dot(pv, normal);
        if depth <= 0.0 {
            wheel_derivatives[i] = -s.wheels[i] * 0.2;
            continue;
        }
        let compression = min(depth, gear.max_travel);
        let excess = max(0.0, depth - gear.max_travel);
        let load = max(
            0.0,
            gear.stiffness * compression + gear.stiffness * 12.0 * (excess * excess) - gear.damping * vn,
        );
        gear_loads[i] = load;
        let steer = if gear.steering { s.surfaces[2] * 0.75 } else { 0.0 };
        let forward = rotate(s.attitude, [fdlibm::cos(steer), fdlibm::sin(steer), 0.0]);
        let tangent = unit(sub(forward, scale(normal, dot(forward, normal))));
        let right = unit(cross(tangent, normal));
        let vl = dot(pv, tangent);
        let vs = dot(pv, right);
        let slip = vl - s.wheels[i] * gear.radius;
        let mut brake = if gear.steering {
            0.0
        } else if i == 1 {
            c.brake_left
        } else {
            c.brake_right
        };
        if !gear.steering && a.systems.as_ref().is_some_and(|d| crate::systems::resolve(c, d).parking_brake) {
            brake = max(brake, 1.0);
        }
        let mu = sample.friction;
        let limit = max(1.0, mu * load);
        let sigma = 180000.0;
        let zdot = slip - (fdlibm::fabs(slip) * sigma * s.friction[i]) / limit;
        let fx_raw =
            -sigma * s.friction[i] - 100.0 * zdot - 20.0 * slip - load * 0.018 * fdlibm::tanh(vl / 0.2);
        let fy_raw = -load * mu * fdlibm::tanh(vs / 0.25);
        let mag = hypot(&[fx_raw, fy_raw]);
        let fac = min(1.0, limit / max(1.0, mag));
        let fx = fx_raw * fac;
        let fy = fy_raw * fac;
        friction_rates[i] = (fdlibm::fabs(slip) * sigma) / limit;
        friction_targets[i] = if fdlibm::fabs(slip) > 1e-12 {
            ((if slip > 0.0 { 1.0 } else { -1.0 }) * limit) / sigma
        } else {
            s.friction[i]
        };
        let drive = -fx * gear.radius - 0.02 * s.wheels[i];
        let speed = s.wheels[i] / 0.5;
        let capacity = brake * gear.brake_torque * (1.0 + 0.4 * fdlibm::exp(-(speed * speed)));
        let brake_reaction =
            clamp(drive + (gear.wheel_inertia * s.wheels[i]) / (1.0 / 480.0), -capacity, capacity);
        wheel_derivatives[i] = (drive - brake_reaction) / gear.wheel_inertia;
        let f_e = add(scale(normal, load), add(scale(tangent, fx), scale(right, fy)));
        let f = unrotate(s.attitude, f_e);
        force = add(force, f);
        moment = add(moment, cross(r, f));
    }
    if !force
        .iter()
        .chain(moment.iter())
        .chain(gear_loads.iter())
        .chain(wheel_derivatives.iter())
        .all(|v| v.is_finite())
        || !mass.is_finite()
        || mass <= 0.0
        || !rpm_derivative.is_finite()
        || !fuel_flow.is_finite()
    {
        return Err(SimError::NonFinite("forces"));
    }
    Ok(ForceResult {
        force,
        moment,
        mass,
        cg,
        inertia,
        tas,
        alpha,
        beta,
        dynamic_pressure,
        stall,
        thrust,
        fuel_flow,
        rpm_derivative,
        gear_loads,
        wheel_derivatives,
        friction_derivatives,
        friction_rates,
        friction_targets,
        agl,
        atmosphere,
        wind,
    })
}
