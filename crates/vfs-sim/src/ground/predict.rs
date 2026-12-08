//! The smooth part of a contact substep, compiled only in unit tests: the generalized velocity
//! after one substep under every force but the tyre, brake, linkage and stop impulses, which the
//! integrator then solves for. The caller supplies the loads, held over the substep; this adds
//! the rotating-frame, gyroscopic and steered-wheel transport terms the integrator leaves to its
//! predictor (m7-contact-integrator.md).
//!
//! The mechanics are those of the coupled mass (`mass`): a carrier airframe with the authored
//! locked-rotor inertia, three wheels spinning on their axles and an optional caster turning
//! about its axis, with the steered wheel's axle turning with it. Its kinetic energy is
//! `T = ½ u·M(ψ) u` with inertial body rates, where only the steered axle depends on the caster
//! angle ψ. Lagrange's equations in quasi-velocities give, for loads τ:
//!
//! - airframe: `M u̇ = τ - ω × H - I_n s_n ȧ_n`, H the total body angular momentum;
//! - each wheel: `ṗ_r = τ_r`, its axial momentum `p_r = I_r (a_r·ω + s_r)` held but for its own
//!   torque, so the steered wheel's row loses `I_n ȧ_n·ω` as its axle turns;
//! - the caster: `ṗ_c = τ_c + ∂T/∂ψ = τ_c + I_n s_n (c × a_n)·ω`, the spinning wheel's
//!   gyroscopic torque about the steering axis (a rolling wheel steers into a lean).
//!
//! with `ȧ_n = ψ̇ c × a_n`. Without loads these keep the energy, the inertial angular momentum
//! and each wheel's axial momentum exactly; the tests check all of them. Two omissions, both
//! in the profile's estimate: the locked inertia doesn't change as the steered wheel's axle
//! turns, and the wheel centre's translation with the caster isn't in the mass. Rates relative
//! to ECEF become inertial by adding the Earth's rate in body axes, and back again with its
//! transport `ω × R'Ω`; the linear motion takes the Coriolis term, the supplied gravity the
//! centrifugal one, as `dynamics::derivatives` does.
//!
//! The step is the explicit midpoint rule: rates at the old state, then again at the half-step
//! pose and velocity, which are second order with the integrator's trapezoidal pose.
use super::{
    integrate::{State, turned},
    mass::{DOFS, Mass, Velocity},
};
use crate::error::SimError;
use vfs_core::math::{Quat, Vec3, add, cross, dot, scale, sub, unrotate};

/// Loads on the aircraft held over one substep, besides the contact impulses.
#[derive(Clone, Copy, Debug)]
pub(super) struct Loads {
    /// Aerodynamic, propulsive and smooth normal-support force, ECEF newtons.
    pub force_ecef: Vec3,
    /// Gravity with the Earth's centrifugal part (normal gravity), ECEF m/s².
    pub gravity_ecef: Vec3,
    /// Their moment about the CG on the airframe, body axes, N m.
    pub moment_body: Vec3,
    /// Smooth axial torque on each wheel from its axle (bearing drag), N m along its positive
    /// spin; the airframe's opposite reaction comes through the coupled mass.
    pub wheel_torque_nm: [f64; 3],
    /// Smooth torque on the caster about its axis from the airframe, besides the linkage's.
    pub caster_torque_nm: f64,
}

impl Loads {
    pub const NONE: Self = Self {
        force_ecef: [0.0; 3],
        gravity_ecef: [0.0; 3],
        moment_body: [0.0; 3],
        wheel_torque_nm: [0.0; 3],
        caster_torque_nm: 0.0,
    };

    fn finite(&self) -> bool {
        self.force_ecef
            .iter()
            .chain(&self.gravity_ecef)
            .chain(&self.moment_body)
            .chain(&self.wheel_torque_nm)
            .chain([&self.caster_torque_nm])
            .all(|v| v.is_finite())
    }
}

/// The free generalized velocity after `h` seconds from `old`, with `mass` the installation at
/// `old`'s caster angle and `steered` the wheel the caster carries (None without a caster).
/// `earth_rate_ecef` is `geodesy::EARTH_RATE` for the live aircraft.
pub(super) fn predict(
    old: &State,
    mass: &Mass,
    steered: Option<usize>,
    loads: &Loads,
    earth_rate_ecef: Vec3,
    h: f64,
) -> Result<Velocity, SimError> {
    if !h.is_finite() || h <= 0.0 || !loads.finite() || !earth_rate_ecef.iter().all(|v| v.is_finite()) {
        return Err(SimError::InvalidInput("ground prediction"));
    }
    if steered.is_some() != mass.rotor(3).is_some() {
        return Err(SimError::InvalidInput("ground steered wheel"));
    }
    let u = old.velocity;
    let first = rates(old.attitude, mass, steered, loads, earth_rate_ecef, &u)?;
    let half_velocity: Velocity = std::array::from_fn(|i| u[i] + 0.5 * h * first[i]);
    let half_attitude = turned(old.attitude, [3, 4, 5].map(|i| 0.5 * h * u[i]))?;
    let half_mass = match steered {
        Some(wheel) => mass.steered(wheel, 0.5 * h * u[9])?,
        None => *mass,
    };
    let second = rates(half_attitude, &half_mass, steered, loads, earth_rate_ecef, &half_velocity)?;
    let velocity: Velocity = std::array::from_fn(|i| u[i] + h * second[i]);
    if !velocity.iter().all(|v| v.is_finite()) {
        return Err(SimError::NonFinite("ground prediction"));
    }
    Ok(velocity)
}

/// The generalized acceleration, angular rates relative to ECEF.
fn rates(
    attitude: Quat,
    mass: &Mass,
    steered: Option<usize>,
    loads: &Loads,
    earth_rate_ecef: Vec3,
    u: &Velocity,
) -> Result<Velocity, SimError> {
    let earth = unrotate(attitude, earth_rate_ecef);
    let relative = [u[3], u[4], u[5]];
    let omega = add(relative, earth);
    let mut inertial = *u;
    inertial[3..6].copy_from_slice(&omega);
    let momentum = mass.momentum(inertial)?;
    let total = [momentum[3], momentum[4], momentum[5]];

    let mut force = [0.0; DOFS];
    let coriolis = cross(earth_rate_ecef, [u[0], u[1], u[2]]);
    for i in 0..3 {
        force[i] = loads.force_ecef[i] + mass.linear() * (loads.gravity_ecef[i] - 2.0 * coriolis[i]);
    }
    let mut body = sub(loads.moment_body, cross(omega, total));
    force[6..9].copy_from_slice(&loads.wheel_torque_nm);
    force[9] = loads.caster_torque_nm;
    if let Some(wheel) = steered {
        let (Some(spun), Some(caster)) = (mass.rotor(wheel).filter(|_| wheel < 3), mass.rotor(3)) else {
            return Err(SimError::InvalidInput("ground steered wheel"));
        };
        // How the steered axle turns per radian of caster.
        let swing = cross(caster.axis, spun.axis);
        let (spin, steer) = (u[6 + wheel], u[9]);
        // The spin's share of the body momentum turns with the axle,
        body = sub(body, scale(swing, spun.inertia * spin * steer));
        // the wheel's axial momentum stays while its axle turns under the body's rotation,
        force[6 + wheel] -= spun.inertia * steer * dot(swing, omega);
        // and the spin pushes the caster about its axis as the body rotates (∂T/∂ψ).
        force[9] += spun.inertia * spin * dot(swing, omega);
    }
    force[3..6].copy_from_slice(&body);
    let mut acceleration = mass.response(force)?;
    // ω_relative = ω - R'Ω, whose rate in body axes adds ω_relative × R'Ω.
    let transport = cross(relative, earth);
    for i in 0..3 {
        acceleration[3 + i] += transport[i];
    }
    Ok(acceleration)
}

#[cfg(test)]
mod tests {
    use super::super::{
        assembly::{Assembly, Caster, Wheel},
        integrate::{H, Modes, Policy, Prepared, WheelLimit, tick},
    };
    use super::*;
    use vfs_core::{
        fdlibm::oracle as math,
        geodesy::EARTH_RATE,
        math::{hypot, q_euler, qmul, rotate},
    };

    const LOCKED: [f64; 9] = [1250.0, 0.0, -85.0, 0.0, 1850.0, 0.0, -85.0, 0.0, 2650.0];
    const WHEEL_INERTIA: [f64; 3] = [0.3, 0.8, 0.8];
    /// The Trainer 180 profile's assembled caster (m7-profile-revision.md).
    const CASTER_INERTIA: f64 = 0.3212;
    const LIMIT: f64 = 1.0;
    const LEVER: f64 = 0.08;

    fn assembly(attitude: Quat, angle: f64) -> Assembly {
        let centres = [[1.4, 0.0, 1.02], [-0.25, -1.22, 1.08], [-0.25, 1.22, 1.08]];
        let wheels = std::array::from_fn(|i| Wheel {
            centre_body: centres[i],
            spin_axis_body: if i == 0 {
                [math::sin(angle), -math::cos(angle), 0.0]
            } else {
                [0.0, -1.0, 0.0]
            },
            radius_m: [0.2, 0.3, 0.3][i],
            surface: None,
        });
        let caster = Caster {
            wheel: 0,
            pivot_body: [1.48, 0.0, 1.02],
            axis_body: [0.0, 0.0, 1.0],
            stop_lever_m: LEVER,
        };
        Assembly::new(attitude, wheels, Some(caster)).unwrap()
    }

    fn mass_at(s: &State) -> Mass {
        assembly(s.attitude, s.caster_angle)
            .mass(1157.0, LOCKED, WHEEL_INERTIA, Some(CASTER_INERTIA))
            .unwrap()
    }

    /// Tumbling airborne with every rotor turning: taxiing wheel spins, the caster swinging. Gentle
    /// enough that the spin's gyroscopic torque keeps the caster off its stops for a second.
    fn tumbling() -> State {
        State {
            position_ecef: [0.0; 3],
            attitude: q_euler(0.2, -0.1, 0.7),
            velocity: [12.0, -3.0, 1.5, 0.05, -0.03, 0.04, 10.0, 24.0, -18.0, 0.1],
            wheel_angle: [0.0; 3],
            caster_angle: 0.05,
            linkage_angle: 0.0,
            modes: Modes::default(),
        }
    }

    /// With the Earth's rate added: the kinetic energy, the inertial angular momentum in the
    /// frame the attitude is relative to, and each wheel's axial momentum.
    fn invariants(s: &State, earth_rate: Vec3) -> (f64, Vec3, [f64; 3]) {
        let mass = mass_at(s);
        let mut inertial = s.velocity;
        let omega = add([s.velocity[3], s.velocity[4], s.velocity[5]], unrotate(s.attitude, earth_rate));
        inertial[3..6].copy_from_slice(&omega);
        let p = mass.momentum(inertial).unwrap();
        (mass.kinetic_energy(inertial).unwrap(), rotate(s.attitude, [p[3], p[4], p[5]]), [p[6], p[7], p[8]])
    }

    /// One substep of `h` as the integrator takes it with no impulse to solve.
    fn free_step(s: &State, loads: &Loads, earth_rate: Vec3, h: f64) -> State {
        let u = predict(s, &mass_at(s), Some(0), loads, earth_rate, h).unwrap();
        let mean = |i: usize| 0.5 * h * (s.velocity[i] + u[i]);
        State {
            position_ecef: [0, 1, 2].map(|i| s.position_ecef[i] + mean(i)),
            attitude: turned(s.attitude, [3, 4, 5].map(mean)).unwrap(),
            velocity: u,
            wheel_angle: [0, 1, 2].map(|i| s.wheel_angle[i] + mean(6 + i)),
            caster_angle: s.caster_angle + mean(9),
            ..*s
        }
    }

    fn run(mut s: State, earth_rate: Vec3, h: f64, seconds: f64) -> State {
        for _ in 0..(seconds / h).round() as usize {
            s = free_step(&s, &Loads::NONE, earth_rate, h);
        }
        s
    }

    /// The largest difference between two states' rates and the directions of their attitudes.
    fn distance(a: &State, b: &State) -> f64 {
        let rates = (0..DOFS).map(|i| (a.velocity[i] - b.velocity[i]).abs());
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .into_iter()
            .map(|e| hypot(&sub(rotate(a.attitude, e), rotate(b.attitude, e))));
        rates.chain(axes).chain([(a.caster_angle - b.caster_angle).abs()]).fold(0.0, f64::max)
    }

    #[test]
    fn a_free_tumble_through_the_integrator_keeps_energy_momentum_and_wheel_spins() {
        let start = tumbling();
        let (energy, momentum, spins) = invariants(&start, [0.0; 3]);
        let policy =
            Policy { tyre_recapture_mps: 0.02, brake_recapture_rad_s: 0.1, brake_static_multiplier: 1.4 };
        let mut s = start;
        let mut swing = 0.0_f64;
        for step in 0..120 {
            let (next, diagnostics) = tick(&s, step as f64 / 120.0, policy, |_, s| {
                let mass = mass_at(s);
                Ok(Prepared {
                    assembly: assembly(s.attitude, s.caster_angle),
                    predicted_velocity: predict(s, &mass, Some(0), &Loads::NONE, [0.0; 3], H)?,
                    mass,
                    limits: [WheelLimit {
                        normal_impulse_ns: 0.0,
                        static_mu: 0.8,
                        kinetic_mu: 0.7,
                        brake_impulse_ns: 0.0,
                    }; 3],
                    caster: Some((LIMIT, LEVER)),
                    linkage: None,
                })
            })
            .unwrap();
            assert!(
                diagnostics.iter().all(|d| d.impulses.iter().all(|&j| j == 0.0)),
                "nothing to solve airborne, the caster clear of its stops"
            );
            s = next;
            swing = swing.max(s.caster_angle.abs());
        }
        // A second of gyroscopic exchange: the caster really swings and the steered spin really
        // trades with its axle's turn, so constant invariants are not constant rates.
        assert!(swing > 0.2 && swing < LIMIT, "caster swing {swing}");
        assert!(
            (s.velocity[6] - start.velocity[6]).abs() > 1e-3,
            "the steered spin trades with its axle's turn"
        );
        let (after_energy, after_momentum, after_spins) = invariants(&s, [0.0; 3]);
        assert!((after_energy / energy - 1.0).abs() < 1e-10, "energy {energy} -> {after_energy}");
        assert!(
            hypot(&sub(after_momentum, momentum)) < 1e-7 * hypot(&momentum),
            "{momentum:?} -> {after_momentum:?}"
        );
        for i in 0..3 {
            assert!(
                (after_spins[i] - spins[i]).abs() < 1e-8 * spins[i].abs(),
                "wheel {i}: {} -> {}",
                spins[i],
                after_spins[i]
            );
        }
    }

    #[test]
    fn the_prediction_converges_at_second_order() {
        let reference = run(tumbling(), [0.0; 3], H / 16.0, 0.5);
        let coarse = distance(&run(tumbling(), [0.0; 3], H, 0.5), &reference);
        let fine = distance(&run(tumbling(), [0.0; 3], H / 2.0, 0.5), &reference);
        assert!(coarse > 1e-9, "the test must move: {coarse}");
        assert!((3.5..4.5).contains(&(coarse / fine)), "error {coarse} at H, {fine} at H/2");
    }

    #[test]
    fn a_rolling_nose_wheel_steers_into_a_lean() {
        // As a bicycle's front wheel does: rolling right (right side down) with the wheel spinning
        // forwards, the spin's gyroscopic torque swings the caster right (positive about body z).
        let lean = |spin: f64| {
            let mut s = tumbling();
            s.attitude = [1.0, 0.0, 0.0, 0.0];
            s.caster_angle = 0.0;
            s.velocity = [0.0; DOFS];
            s.velocity[3] = 0.2;
            s.velocity[6] = spin;
            predict(&s, &mass_at(&s), Some(0), &Loads::NONE, [0.0; 3], H).unwrap()[9]
        };
        let expected = H * WHEEL_INERTIA[0] * 30.0 * 0.2 / CASTER_INERTIA;
        let right = lean(30.0);
        assert!((right / expected - 1.0).abs() < 1e-5, "{right} against {expected}");
        assert!((lean(-30.0) + right).abs() < 2e-6 * right, "spinning backwards steers the other way");
        assert!(lean(0.0).abs() < 1e-6 * right, "without a spin the lean doesn't steer: {}", lean(0.0));
    }

    #[test]
    fn the_rotating_frame_describes_the_same_motion_as_the_inertial_one() {
        // The same tumble seen from a frame turning at an exaggerated 0.5 rad/s about z: its
        // attitude turns back by the frame's angle and its rates lose the frame's rate.
        let spin = [0.0, 0.0, 0.5];
        // At rest at the frames' common origin, so only the rotation differs.
        let mut start = tumbling();
        start.velocity[..3].copy_from_slice(&[0.0; 3]);
        // Rates relative to the turning frame: less the frame's rate in body axes.
        let relative = |mut s: State| {
            let frame = unrotate(s.attitude, spin);
            for (rate, frame) in s.velocity[3..6].iter_mut().zip(frame) {
                *rate -= frame;
            }
            s
        };
        let seconds = 1.0;
        let inertial = run(start, [0.0; 3], H / 4.0, seconds);
        let seen = run(relative(start), spin, H / 4.0, seconds);
        let back = [math::cos(-0.25 * seconds), 0.0, 0.0, math::sin(-0.25 * seconds)];
        let expected = relative(State { attitude: qmul(back, inertial.attitude), ..inertial });
        let error = distance(&seen, &expected);
        assert!(error < 1e-7, "rotating frame differs by {error}");
        // A sign slip in the frame's terms is of the order of its rate.
        assert!(distance(&inertial, &expected) > 0.1);
    }

    #[test]
    fn linear_motion_takes_gravity_and_coriolis_on_the_turning_earth() {
        let mut s = tumbling();
        s.velocity = [0.0; DOFS];
        s.velocity[..3].copy_from_slice(&[40.0, -25.0, 10.0]);
        let g = [3.1, -1.2, -9.2];
        let loads = Loads { gravity_ecef: g, ..Loads::NONE };
        let u = predict(&s, &mass_at(&s), Some(0), &loads, EARTH_RATE, H).unwrap();
        // Taylor to second order of v' = g - 2Ω × v.
        let a = sub(g, scale(cross(EARTH_RATE, [40.0, -25.0, 10.0]), 2.0));
        let jerk = scale(cross(EARTH_RATE, a), -2.0);
        for i in 0..3 {
            let expected = s.velocity[i] + H * a[i] + 0.5 * H * H * jerk[i];
            assert!((u[i] - expected).abs() < 1e-12, "axis {i}: {} against {expected}", u[i]);
        }
        // At rest on the Earth, the body's z axis along the Earth's. The locked inertia's xz
        // product makes z no principal axis, so turning with the Earth takes a torque; free, the
        // airframe starts to pitch at Ω² I_xz / I_yy, while the wheels keep their spin about y.
        let mut still = s;
        still.velocity = [0.0; DOFS];
        still.attitude = [1.0, 0.0, 0.0, 0.0];
        let u = predict(&still, &mass_at(&still), Some(0), &Loads::NONE, EARTH_RATE, H).unwrap();
        let carrier = 1850.0 - 0.8 - 0.8 - WHEEL_INERTIA[0] * math::cos(still.caster_angle).powi(2);
        let pitch = H * 85.0 * EARTH_RATE[2] * EARTH_RATE[2] / carrier;
        assert!((u[4] / pitch - 1.0).abs() < 1e-6, "{u:?} against {pitch}");
        assert!(u[3].abs() < 1e-4 * pitch && u[5].abs() < 1e-4 * pitch && u[9].abs() < 1e-4 * pitch, "{u:?}");
        assert!((u[6] / (math::cos(still.caster_angle) * pitch) - 1.0).abs() < 1e-6, "{u:?}");
        assert!((u[7] / pitch - 1.0).abs() < 1e-6 && (u[8] / pitch - 1.0).abs() < 1e-6, "{u:?}");
    }

    #[test]
    fn loads_act_through_the_coupled_mass() {
        // A brake-free bearing torque on a wheel spins it down and turns the airframe the other
        // way, as an internal torque: the total angular momentum stays.
        let mut s = tumbling();
        s.velocity = [0.0; DOFS];
        s.velocity[7] = 20.0;
        let loads = Loads { wheel_torque_nm: [0.0, -2.0, 0.0], ..Loads::NONE };
        let mass = mass_at(&s);
        let u = predict(&s, &mass, Some(0), &loads, [0.0; 3], H).unwrap();
        assert!(u[7] < 20.0);
        let before = mass.momentum(s.velocity).unwrap();
        let after = mass.momentum(u).unwrap();
        assert!((after[7] - before[7] + 2.0 * H).abs() < 1e-12, "the wheel loses τh");
        // Without the reaction the body's momentum would take up the wheel's 2h; it moves only by
        // the spinning wheel's precession under the reaction, far less.
        for i in 3..6 {
            assert!(
                (after[i] - before[i]).abs() < 1e-3 * 2.0 * H,
                "body row {i}: {} -> {}",
                before[i],
                after[i]
            );
        }
        // A moment on the airframe turns it at I⁻¹τ to first order.
        let still = State { velocity: [0.0; DOFS], ..s };
        let loads = Loads { moment_body: [0.0, 185.0, 0.0], ..Loads::NONE };
        let u = predict(&still, &mass, Some(0), &loads, [0.0; 3], H).unwrap();
        // The carrier's pitch inertia: the locked one less the wheels' spins about the y axis.
        let carrier = 1850.0 - 0.8 - 0.8 - WHEEL_INERTIA[0] * math::cos(s.caster_angle).powi(2);
        assert!((u[4] / (H * 185.0 / carrier) - 1.0).abs() < 1e-6, "{}", u[4]);
    }

    #[test]
    fn inconsistent_installations_and_bad_inputs_are_refused() {
        let s = tumbling();
        let mass = mass_at(&s);
        assert!(predict(&s, &mass, None, &Loads::NONE, [0.0; 3], H).is_err());
        assert!(predict(&s, &mass, Some(3), &Loads::NONE, [0.0; 3], H).is_err());
        assert!(predict(&s, &mass, Some(0), &Loads::NONE, [0.0; 3], 0.0).is_err());
        assert!(
            predict(&s, &mass, Some(0), &Loads { caster_torque_nm: f64::NAN, ..Loads::NONE }, [0.0; 3], H)
                .is_err()
        );
        assert!(predict(&s, &mass, Some(0), &Loads::NONE, [f64::INFINITY, 0.0, 0.0], H).is_err());
        let fixed = Assembly::new(
            s.attitude,
            std::array::from_fn(|i| Wheel {
                centre_body: [[1.4, 0.0, 1.02], [-0.25, -1.22, 1.08], [-0.25, 1.22, 1.08]][i],
                spin_axis_body: [0.0, -1.0, 0.0],
                radius_m: 0.3,
                surface: None,
            }),
            None,
        )
        .unwrap()
        .mass(1157.0, LOCKED, WHEEL_INERTIA, None)
        .unwrap();
        let mut rolling = s;
        rolling.velocity[9] = 0.0;
        rolling.caster_angle = 0.0;
        assert!(predict(&rolling, &fixed, Some(0), &Loads::NONE, [0.0; 3], H).is_err());
        assert!(
            predict(&rolling, &fixed, None, &Loads { caster_torque_nm: 1.0, ..Loads::NONE }, [0.0; 3], H)
                .is_err()
        );
        assert!(predict(&rolling, &fixed, None, &Loads::NONE, [0.0; 3], H).is_ok());
    }
}
