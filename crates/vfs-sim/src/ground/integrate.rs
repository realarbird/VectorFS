//! Transactional 480 Hz contact integration policy, still compiled only in unit tests.
//! A pure caller supplies smooth prediction, normal impulses and instantaneous geometry/mass.
//! It must exclude tangential tyre/brake forces and include frame/articulation transport.
//! This is not the live aircraft predictor, terrain binder or recording adapter.
use super::{
    assembly::Assembly,
    mass::{Mass, Velocity},
    solver,
};
use crate::error::SimError;
use vfs_core::{
    fdlibm::oracle::{cos, sin},
    math::{Quat, Vec3, hypot, qmul, qnormalize},
};

pub(super) const H: f64 = 1.0 / 480.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Modes {
    pub tyre: [bool; 3],
    pub brake: [bool; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct State {
    pub position_ecef: Vec3,
    pub attitude: Quat,
    /// Angular triplet is relative to ECEF, NOT the public state's inertial body rate.
    pub velocity: Velocity,
    pub wheel_angle: [f64; 3],
    pub caster_angle: f64,
    pub modes: Modes,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Policy {
    pub tyre_recapture_mps: f64,
    pub brake_recapture_rad_s: f64,
    pub brake_static_multiplier: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct WheelLimit {
    pub normal_impulse_ns: f64,
    pub static_mu: f64,
    pub kinetic_mu: f64,
    /// Dynamic commanded torque times H / radius, in the solver's row units.
    pub brake_impulse_ns: f64,
}

pub(super) struct Prepared {
    pub assembly: Assembly,
    pub mass: Mass,
    pub predicted_velocity: Velocity,
    pub limits: [WheelLimit; 3],
    /// Bound to Assembly's installed caster: (angle limit, row lever in metres).
    /// No caster is represented by None and a zero angle/rate in State.
    pub caster: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Diagnostics {
    pub impulses: [f64; solver::ROWS],
    pub speeds_mps: [f64; solver::ROWS],
    pub work_j: f64,
    pub residual_mps: f64,
    pub mode_solves: usize,
}

#[derive(Debug)]
pub(super) enum Failure {
    Model(SimError),
    Contact(solver::Failure),
}
impl From<SimError> for Failure {
    fn from(value: SimError) -> Self {
        Self::Model(value)
    }
}
impl From<solver::Failure> for Failure {
    fn from(value: solver::Failure) -> Self {
        Self::Contact(value)
    }
}

fn invalid() -> Failure {
    SimError::InvalidInput("ground contact integration").into()
}

fn check(state: &State, policy: Policy) -> Result<(), Failure> {
    if !state
        .position_ecef
        .iter()
        .chain(state.attitude.iter())
        .chain(state.velocity.iter())
        .chain(state.wheel_angle.iter())
        .chain([&state.caster_angle])
        .all(|v| v.is_finite())
        || (hypot(&state.attitude) - 1.0).abs() > 1e-10
        || ![policy.tyre_recapture_mps, policy.brake_recapture_rad_s, policy.brake_static_multiplier]
            .iter()
            .all(|v| v.is_finite())
        || policy.tyre_recapture_mps < 0.0
        || policy.brake_recapture_rad_s < 0.0
        || policy.brake_static_multiplier < 1.0
    {
        return Err(invalid());
    }
    Ok(())
}

/// Returns a candidate, never writes the supplied accepted state. A tick's four substeps are
/// committed together by the eventual engine adapter; a failed fourth substep publishes none.
pub(super) fn tick(
    accepted: &State,
    time: f64,
    policy: Policy,
    prepare: impl Fn(f64, &State) -> Result<Prepared, SimError>,
) -> Result<(State, [Diagnostics; 4]), Failure> {
    check(accepted, policy)?;
    if !time.is_finite() || !(time + 1.0 / 120.0).is_finite() {
        return Err(invalid());
    }
    let empty = Diagnostics {
        impulses: [0.0; solver::ROWS],
        speeds_mps: [0.0; solver::ROWS],
        work_j: 0.0,
        residual_mps: 0.0,
        mode_solves: 0,
    };
    let mut candidate = *accepted;
    let mut diagnostics = [empty; 4];
    for (i, result) in diagnostics.iter_mut().enumerate() {
        let prepared = prepare(time + i as f64 * H, &candidate)?;
        (candidate, *result) = substep(&candidate, policy, prepared)?;
    }
    Ok((candidate, diagnostics))
}

fn substep(old: &State, policy: Policy, p: Prepared) -> Result<(State, Diagnostics), Failure> {
    let mut modes = old.modes;
    let old_speeds = p.assembly.speeds(old.velocity)?;
    for (i, l) in p.limits.iter().enumerate() {
        if ![l.normal_impulse_ns, l.static_mu, l.kinetic_mu, l.brake_impulse_ns].iter().all(|v| v.is_finite())
            || l.normal_impulse_ns < 0.0
            || l.kinetic_mu < 0.0
            || l.static_mu < l.kinetic_mu
            || l.brake_impulse_ns < 0.0
            || (p.assembly.contacts[i].is_none() && l.normal_impulse_ns != 0.0)
        {
            return Err(invalid());
        }
        let contact = p.assembly.contacts[i].is_some() && l.normal_impulse_ns > 0.0;
        modes.tyre[i] =
            contact && (modes.tyre[i] || hypot(&old_speeds[3 * i..3 * i + 2]) <= policy.tyre_recapture_mps);
        modes.brake[i] = contact
            && l.brake_impulse_ns > 0.0
            && (modes.brake[i] || old.velocity[6 + i].abs() <= policy.brake_recapture_rad_s);
    }
    if p.caster.is_some() != p.assembly.caster().is_some() {
        return Err(invalid());
    }
    let stop_bounds = match p.caster {
        None => {
            if old.caster_angle != 0.0 || old.velocity[9] != 0.0 {
                return Err(invalid());
            }
            None
        }
        Some((limit, lever)) => {
            if !limit.is_finite()
                || limit <= 0.0
                || !lever.is_finite()
                || lever <= 0.0
                || old.caster_angle.abs() > limit + 1e-12
                || p.assembly.caster().is_none_or(|c| c.stop_lever_m != lever)
            {
                return Err(invalid());
            }
            // Pose is trapezoidal: constrain the NEW rate so the accepted angle stays in travel.
            let upper = 2.0 * (limit - old.caster_angle) / H - old.velocity[9];
            let lower = 2.0 * (-limit - old.caster_angle) / H - old.velocity[9];
            Some((lower, upper, lever))
        }
    };
    let matrix = p.mass.effective_mass(&p.assembly.rows)?;
    let predicted_speeds = p.assembly.speeds(p.predicted_velocity)?;
    let energy = p.mass.kinetic_energy(p.predicted_velocity)?;
    // At most six bits can drop. Never promote a dropped bit again within this substep.
    // A kinetic solve can invalidate another wheel's static candidate through body coupling.
    for mode_solves in 1..=7 {
        let limits = std::array::from_fn(|i| solver::Limits {
            tire: p.limits[i].normal_impulse_ns
                * if modes.tyre[i] { p.limits[i].static_mu } else { p.limits[i].kinetic_mu },
            brake: p.limits[i].brake_impulse_ns
                * if modes.brake[i] { policy.brake_static_multiplier } else { 1.0 },
        });
        let free = solver::solve(&matrix, predicted_speeds, limits, energy)?;
        let free_velocity = p.assembly.apply(&p.mass, p.predicted_velocity, free.impulses)?;
        // Tyre reactions themselves can push a caster into its stop, even when smooth
        // prediction did not. Select the active stop from the FREE COUPLED result.
        let stop = stop_bounds.and_then(|(lower, upper, lever)| {
            if free_velocity[9] > upper {
                Some(solver::Stop {
                    target_mps: upper * lever,
                    minimum_impulse: f64::NEG_INFINITY,
                    maximum_impulse: 0.0,
                })
            } else if free_velocity[9] < lower {
                Some(solver::Stop {
                    target_mps: lower * lever,
                    minimum_impulse: 0.0,
                    maximum_impulse: f64::INFINITY,
                })
            } else {
                None
            }
        });
        let solution = if stop.is_some() {
            solver::solve_with_stop(&matrix, predicted_speeds, limits, stop, energy)?
        } else {
            free
        };
        let velocity = if stop.is_some() {
            p.assembly.apply(&p.mass, p.predicted_velocity, solution.impulses)?
        } else {
            free_velocity
        };
        let speeds = p.assembly.speeds(velocity)?;
        let mut next = modes;
        for i in 0..3 {
            next.tyre[i] &= hypot(&speeds[3 * i..3 * i + 2]) <= solver::RESIDUAL_LIMIT_MPS;
            next.brake[i] &= speeds[3 * i + 2].abs() <= solver::RESIDUAL_LIMIT_MPS;
        }
        if next == modes {
            let position_ecef =
                std::array::from_fn(|i| old.position_ecef[i] + 0.5 * H * (old.velocity[i] + velocity[i]));
            let rotation: Vec3 = std::array::from_fn(|i| 0.5 * H * (old.velocity[3 + i] + velocity[3 + i]));
            let angle = hypot(&rotation);
            let factor = if angle == 0.0 { 0.5 } else { sin(0.5 * angle) / angle };
            let increment =
                [cos(0.5 * angle), rotation[0] * factor, rotation[1] * factor, rotation[2] * factor];
            let attitude = qnormalize(qmul(old.attitude, increment)).map_err(SimError::from)?;
            let wheel_angle = std::array::from_fn(|i| {
                old.wheel_angle[i] + 0.5 * H * (old.velocity[6 + i] + velocity[6 + i])
            });
            let caster_angle = old.caster_angle + 0.5 * H * (old.velocity[9] + velocity[9]);
            if p.caster.is_some_and(|(limit, _)| caster_angle.abs() > limit + 1e-12) {
                return Err(invalid());
            }
            let state = State { position_ecef, attitude, velocity, wheel_angle, caster_angle, modes };
            check(&state, policy)?;
            return Ok((
                state,
                Diagnostics {
                    impulses: solution.impulses,
                    speeds_mps: speeds,
                    work_j: solution.work_j,
                    residual_mps: solution.residual_mps,
                    mode_solves,
                },
            ));
        }
        modes = next;
    }
    Err(invalid())
}

#[cfg(test)]
mod tests {
    use super::super::assembly::Wheel;
    use super::*;
    const POLICY: Policy =
        Policy { tyre_recapture_mps: 0.02, brake_recapture_rad_s: 0.1, brake_static_multiplier: 1.4 };
    fn state() -> State {
        State {
            position_ecef: [0.0; 3],
            attitude: [1.0, 0.0, 0.0, 0.0],
            velocity: [0.0; 10],
            wheel_angle: [0.0; 3],
            caster_angle: 0.0,
            modes: Modes::default(),
        }
    }
    fn prepare(s: &State, acceleration: f64, brake: f64, contact: bool) -> Prepared {
        let w = |centre| Wheel {
            centre_body: centre,
            spin_axis_body: [0.0, -1.0, 0.0],
            radius_m: 0.3,
            up_ecef: contact.then_some([0.0, 0.0, -1.0]),
        };
        let a =
            Assembly::new(s.attitude, [w([1.0, 0.0, 1.0]), w([-1.0, -1.0, 1.0]), w([-1.0, 1.0, 1.0])], None)
                .unwrap();
        let mass =
            a.mass(1000.0, [1000.0, 0.0, 0.0, 0.0, 1500.0, 0.0, 0.0, 0.0, 2000.0], [0.8; 3], None).unwrap();
        let mut v = s.velocity;
        v[0] += acceleration * H;
        // Applied normal-support moment balances the tangential wrench at the actual tread point.
        // This fixture supplies that smooth suspension response, not a bare force at the CG.
        v[4] += 1000.0 * acceleration * H * a.contacts[0].map_or(1.3, |c| c.point_body[2]) / 1500.0;
        Prepared {
            assembly: a,
            mass,
            predicted_velocity: v,
            caster: None,
            limits: [WheelLimit {
                normal_impulse_ns: if contact { 3500.0 * H } else { 0.0 },
                static_mu: 0.8,
                kinetic_mu: 0.68,
                brake_impulse_ns: brake * H / 0.3,
            }; 3],
        }
    }

    #[test]
    fn feasible_rest_uses_solved_velocities_for_pose_and_keeps_the_static_branch() {
        let mut s = state();
        for _ in 0..120 {
            let (next, d) = tick(&s, 0.0, POLICY, |s_time, s| {
                assert!((0.0..1.0 / 120.0).contains(&s_time));
                Ok(prepare(s, 1.0, 100.0, true))
            })
            .unwrap();
            for d in d {
                assert!(d.work_j <= 1e-6);
                assert!(d.residual_mps <= 1e-6);
                assert!(d.mode_solves <= 7);
            }
            s = next;
        }
        assert!(s.position_ecef[0].abs() < 1e-6, "{}", s.position_ecef[0]);
        assert!(s.velocity[0].abs() < 1e-6);
        assert_eq!(s.modes, Modes { tyre: [true; 3], brake: [true; 3] });
    }

    #[test]
    fn overload_slips_without_freezing_and_static_recapture_needs_low_old_speed() {
        let mut s = state();
        s.modes = Modes { tyre: [true; 3], brake: [true; 3] };
        let (over, d) = tick(&s, 0.0, POLICY, |_, s| Ok(prepare(s, 20.0, 100.0, true))).unwrap();
        assert!(over.velocity[0] > 0.0 && over.position_ecef[0] > 0.0);
        assert!(over.modes.brake.iter().any(|v| !v), "brake overload releases hold while tyres may roll");
        assert!(d.iter().any(|v| v.mode_solves > 1));
        let mut fast = state();
        fast.velocity[6] = 1.0;
        let (next, _) = substep(&fast, POLICY, prepare(&fast, 0.0, 100.0, true)).unwrap();
        assert!(!next.modes.brake[0]);
        let mut slow = state();
        slow.velocity[6] = 0.05;
        let (next, _) = substep(&slow, POLICY, prepare(&slow, 0.0, 100.0, true)).unwrap();
        assert!(next.modes.brake[0]);
    }

    #[test]
    fn airborne_braking_remains_active_but_contact_mode_memory_clears() {
        let mut s = state();
        s.modes = Modes { tyre: [true; 3], brake: [true; 3] };
        s.velocity[6] = 10.0;
        let (next, d) = tick(&s, 0.0, POLICY, |_, s| Ok(prepare(s, 0.0, 100.0, false))).unwrap();
        assert_eq!(next.modes, Modes::default());
        assert!(next.velocity[6] < 10.0 && next.velocity[4].abs() > 0.0);
        assert!(d.iter().any(|d| d.impulses[2] != 0.0));
        assert!(d.iter().all(|d| d.speeds_mps[0] == 0.0));
    }

    #[test]
    fn rejection_of_a_late_substep_advances_nothing_and_retry_is_identical() {
        let s = state();
        let saved = s;
        let err = tick(&s, 0.0, POLICY, |t, s| {
            if t > 2.5 * H {
                Err(SimError::InvalidInput("terrain unavailable"))
            } else {
                Ok(prepare(s, 1.0, 100.0, true))
            }
        });
        assert!(matches!(err, Err(Failure::Model(SimError::InvalidInput("terrain unavailable")))));
        assert_eq!(s, saved);
        let a = tick(&s, 0.0, POLICY, |_, s| Ok(prepare(s, 1.0, 100.0, true))).unwrap().0;
        let b = tick(&saved, 0.0, POLICY, |_, s| Ok(prepare(s, 1.0, 100.0, true))).unwrap().0;
        assert_eq!(a, b);
        let bits = |s: &State| {
            s.position_ecef
                .iter()
                .chain(s.attitude.iter())
                .chain(s.velocity.iter())
                .chain(s.wheel_angle.iter())
                .chain([&s.caster_angle])
                .map(|v| v.to_bits())
                .collect::<Vec<_>>()
        };
        assert_eq!(bits(&a), bits(&b), "retry preserves every floating-point bit, including signed zero");
        let failed = tick(&s, 0.0, POLICY, |_, s| {
            let mut p = prepare(s, 0.0, 0.0, true);
            p.predicted_velocity[0] = f64::NAN;
            Ok(p)
        });
        match failed {
            Err(Failure::Model(error)) => assert!(error.to_string().contains("ground")),
            Err(Failure::Contact(error)) => assert_eq!(error, solver::Failure::InvalidInput),
            Ok(_) => panic!("nonfinite prediction accepted"),
        }
    }

    #[test]
    fn constant_airborne_rates_advance_all_poses_by_one_tick() {
        let mut s = state();
        s.velocity[0] = 3.0;
        s.velocity[5] = 0.7;
        s.velocity[6] = 4.0;
        let (next, _) = tick(&s, 0.0, POLICY, |_, s| Ok(prepare(s, 0.0, 0.0, false))).unwrap();
        assert!((next.position_ecef[0] - 3.0 / 120.0).abs() < 1e-14);
        assert!((next.wheel_angle[0] - 4.0 / 120.0).abs() < 1e-14);
        let expected = vfs_core::math::q_euler(0.0, 0.0, 0.7 / 120.0);
        for (a, b) in next.attitude.iter().zip(expected) {
            assert!((a - b).abs() < 1e-14);
        }
    }

    #[test]
    fn a_caster_stop_constrains_trapezoidal_angle_and_keeps_the_body_reaction() {
        use super::super::assembly::Caster;
        for sign in [-1.0, 1.0] {
            let limit = 0.5;
            let mut s = state();
            s.caster_angle = sign * (limit - H / 2.0);
            s.velocity[9] = sign;
            let wheel = Wheel {
                centre_body: [1.0, 0.0, 1.0],
                spin_axis_body: [0.0, -1.0, 0.0],
                radius_m: 0.3,
                up_ecef: None,
            };
            let a = Assembly::new(
                s.attitude,
                [wheel; 3],
                Some(Caster {
                    wheel: 0,
                    pivot_body: [1.08, 0.0, 1.0],
                    axis_body: [0.0, 0.0, 1.0],
                    stop_lever_m: 0.08,
                }),
            )
            .unwrap();
            let mass = a
                .mass(1000.0, [1000.0, 0.0, 0.0, 0.0, 1500.0, 0.0, 0.0, 0.0, 2000.0], [0.8; 3], Some(0.06))
                .unwrap();
            let p = Prepared {
                assembly: a,
                mass,
                predicted_velocity: s.velocity,
                limits: [WheelLimit {
                    normal_impulse_ns: 0.0,
                    static_mu: 0.8,
                    kinetic_mu: 0.68,
                    brake_impulse_ns: 0.0,
                }; 3],
                caster: Some((limit, 0.08)),
            };
            let (next, d) = substep(&s, POLICY, p).unwrap();
            assert!((next.caster_angle - sign * limit).abs() < 1e-14);
            assert!(next.velocity[9].abs() < 1e-12);
            assert!(sign * next.velocity[5] > 0.0, "opposite body reaction to the stopping impulse");
            assert!(sign * d.impulses[9] < 0.0 && d.work_j < 0.0);
        }
    }

    #[test]
    fn loss_and_release_clear_modes_and_fast_lateral_slip_cannot_recapture() {
        let mut s = state();
        s.modes = Modes { tyre: [true; 3], brake: [true; 3] };
        let (released, _) = substep(&s, POLICY, prepare(&s, 0.0, 0.0, true)).unwrap();
        assert_eq!(released.modes.brake, [false; 3]);
        s.velocity[1] = 2.0;
        let (sliding, _) = substep(&s, POLICY, prepare(&s, 0.0, 100.0, true)).unwrap();
        assert_eq!(sliding.modes.tyre, [false; 3]);
        assert!(sliding.velocity[1] > 0.0);
        let (next, _) = substep(&sliding, POLICY, prepare(&sliding, 0.0, 100.0, true)).unwrap();
        assert_eq!(next.modes.tyre, [false; 3]);
    }
}
