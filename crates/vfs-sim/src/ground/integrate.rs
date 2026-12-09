//! Transactional 480 Hz contact integration policy, still compiled only in unit tests.
//! A pure caller supplies smooth prediction, normal impulses and instantaneous geometry/mass.
//! The caller supplies frame/articulation transport. The integrator applies tangential tyre,
//! brake and optional linkage impulses after that free prediction.
//! This is not the live aircraft predictor, terrain binder or recording adapter.
use super::{
    assembly::Assembly,
    mass::{Mass, Velocity},
    solver,
    steering::Linkage,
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
    pub linkage_angle: f64,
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

pub(super) struct Prepared<'a> {
    pub assembly: Assembly,
    pub mass: Mass,
    pub predicted_velocity: Velocity,
    pub limits: [WheelLimit; 3],
    /// Bound to Assembly's installed caster: (angle limit, row lever in metres).
    /// No caster is represented by None and a zero angle/rate in State.
    pub caster: Option<(f64, f64)>,
    /// A free caster has stops but no pedal linkage.
    pub linkage: Option<Linkage<'a>>,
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

pub(super) fn check(state: &State, policy: Policy) -> Result<(), Failure> {
    if !state
        .position_ecef
        .iter()
        .chain(state.attitude.iter())
        .chain(state.velocity.iter())
        .chain(state.wheel_angle.iter())
        .chain([&state.caster_angle, &state.linkage_angle])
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

/// `attitude` right-multiplied by the exponential of a body-axis rotation vector, then normalized.
pub(super) fn turned(attitude: Quat, rotation: Vec3) -> Result<Quat, SimError> {
    let angle = hypot(&rotation);
    let factor = if angle == 0.0 { 0.5 } else { sin(0.5 * angle) / angle };
    let increment = [cos(0.5 * angle), rotation[0] * factor, rotation[1] * factor, rotation[2] * factor];
    qnormalize(qmul(attitude, increment)).map_err(SimError::from)
}

/// Returns a candidate, never writes the supplied accepted state. A tick's four substeps are
/// committed together by the eventual engine adapter; a failed fourth substep publishes none.
pub(super) fn tick<'a>(
    accepted: &State,
    time: f64,
    policy: Policy,
    prepare: impl Fn(f64, &State) -> Result<Prepared<'a>, SimError>,
) -> Result<(State, [Diagnostics; 4]), Failure> {
    tick_with(accepted, time, policy, |time, _, s| prepare(time, s))
}

/// [`tick`] with `N` substeps of `1 / (120 N)` s; `prepare` also takes the substep's length,
/// which its impulses scale with. Four is the 480 Hz policy, bit for bit; eight halves the
/// step, for the test-only harness's step-halving gate. There is no adaptive step.
pub(super) fn tick_with<'a, const N: usize>(
    accepted: &State,
    time: f64,
    policy: Policy,
    prepare: impl Fn(f64, f64, &State) -> Result<Prepared<'a>, SimError>,
) -> Result<(State, [Diagnostics; N]), Failure> {
    check(accepted, policy)?;
    if N == 0 || !time.is_finite() || !(time + 1.0 / 120.0).is_finite() {
        return Err(invalid());
    }
    let h = 1.0 / (120.0 * N as f64);
    let empty = Diagnostics {
        impulses: [0.0; solver::ROWS],
        speeds_mps: [0.0; solver::ROWS],
        work_j: 0.0,
        residual_mps: 0.0,
        mode_solves: 0,
    };
    let mut candidate = *accepted;
    let mut diagnostics = [empty; N];
    for (i, result) in diagnostics.iter_mut().enumerate() {
        let prepared = prepare(time + i as f64 * h, h, &candidate)?;
        (candidate, *result) = substep(&candidate, policy, h, prepared)?;
    }
    Ok((candidate, diagnostics))
}

pub(super) fn substep(
    old: &State,
    policy: Policy,
    h: f64,
    mut p: Prepared<'_>,
) -> Result<(State, Diagnostics), Failure> {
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
            let wheel = p.assembly.caster().map_or(0, |c| c.wheel);
            // Pose is trapezoidal: constrain the NEW rate so the accepted angle stays in travel.
            let upper = 2.0 * (limit - old.caster_angle) / h - old.velocity[9];
            let lower = 2.0 * (-limit - old.caster_angle) / h - old.velocity[9];
            Some((lower, upper, lever, wheel))
        }
    };
    let linkage_angle = match (p.linkage, p.caster) {
        (Some(linkage), Some((limit, _))) => {
            linkage.predict(old, &p.mass, &mut p.predicted_velocity, limit, h)?
        }
        (None, _) if old.linkage_angle == 0.0 => 0.0,
        _ => return Err(invalid()),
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
        #[cfg(test)]
        solver::capture::note(solver::capture::Note {
            mode_pass: mode_solves,
            tyre_static: modes.tyre,
            brake_static: modes.brake,
            rows: p.assembly.rows,
            predicted: p.predicted_velocity,
            depth_m: p.assembly.contacts.map(|c| c.map_or(f64::NAN, |c| c.depth_m)),
        });
        let free = solver::solve(&matrix, predicted_speeds, limits, energy)?;
        let free_velocity = p.assembly.apply(&p.mass, p.predicted_velocity, free.impulses)?;
        // Tyre reactions themselves can push a caster into its stop, even when smooth
        // prediction did not. Select the active stop from the FREE COUPLED result.
        let stop = stop_bounds.and_then(|(lower, upper, lever, wheel)| {
            // A stop never reflects the caster: where staying in travel would need its end rate
            // turned back inwards, the stop takes the outward rate to zero instead, and the angle
            // is held at the stop it reached within the substep (below).
            if free_velocity[9] > upper {
                Some(solver::Stop {
                    wheel,
                    target_mps: upper.max(0.0) * lever,
                    minimum_impulse: f64::NEG_INFINITY,
                    maximum_impulse: 0.0,
                })
            } else if free_velocity[9] < lower {
                Some(solver::Stop {
                    wheel,
                    target_mps: lower.min(0.0) * lever,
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
                std::array::from_fn(|i| old.position_ecef[i] + 0.5 * h * (old.velocity[i] + velocity[i]));
            let rotation: Vec3 = std::array::from_fn(|i| 0.5 * h * (old.velocity[3 + i] + velocity[3 + i]));
            let attitude = turned(old.attitude, rotation)?;
            let wheel_angle = std::array::from_fn(|i| {
                old.wheel_angle[i] + 0.5 * h * (old.velocity[6 + i] + velocity[6 + i])
            });
            let mut caster_angle = old.caster_angle + 0.5 * h * (old.velocity[9] + velocity[9]);
            // With a stop acting the caster met it within the substep and stays at it: the
            // trapezoid's overshoot is travel it didn't have. Its rate is the stop's, unchanged,
            // so no kinetic energy is added.
            if let (Some(_), Some((limit, _))) = (stop, p.caster) {
                caster_angle = caster_angle.clamp(-limit, limit);
            }
            if p.caster.is_some_and(|(limit, _)| caster_angle.abs() > limit + 1e-12) {
                return Err(invalid());
            }
            let state =
                State { position_ecef, attitude, velocity, wheel_angle, caster_angle, linkage_angle, modes };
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
    use super::super::assembly::{Surface, Wheel};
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
            linkage_angle: 0.0,
            modes: Modes::default(),
        }
    }
    fn prepare(s: &State, acceleration: f64, brake: f64, contact: bool) -> Prepared<'static> {
        let w = |centre| Wheel {
            centre_body: centre,
            spin_axis_body: [0.0, -1.0, 0.0],
            radius_m: 0.3,
            surface: contact.then_some(Surface { up_ecef: [0.0, 0.0, -1.0], centre_height_m: 0.3 }),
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
            linkage: None,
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
        let (next, _) = substep(&fast, POLICY, H, prepare(&fast, 0.0, 100.0, true)).unwrap();
        assert!(!next.modes.brake[0]);
        let mut slow = state();
        slow.velocity[6] = 0.05;
        let (next, _) = substep(&slow, POLICY, H, prepare(&slow, 0.0, 100.0, true)).unwrap();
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
                .chain([&s.caster_angle, &s.linkage_angle])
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

    fn caster_fixture<'a>(
        s: &State,
        limit: f64,
        inertia: f64,
        linkage: Option<Linkage<'a>>,
        nose_load_ns: f64,
    ) -> Prepared<'a> {
        use super::super::assembly::Caster;
        let wheel = Wheel {
            centre_body: [1.0, 0.0, 1.0],
            spin_axis_body: [0.0, -1.0, 0.0],
            radius_m: 0.3,
            surface: None,
        };
        let (sine, cosine) = (sin(s.caster_angle), cos(s.caster_angle));
        let nose = Wheel {
            centre_body: [1.08 - 0.08 * cosine, -0.08 * sine, 1.0],
            spin_axis_body: [sine, -cosine, 0.0],
            surface: (nose_load_ns > 0.0)
                .then_some(Surface { up_ecef: [0.0, 0.0, -1.0], centre_height_m: 0.3 }),
            ..wheel
        };
        let a = Assembly::new(
            s.attitude,
            [nose, wheel, wheel],
            Some(Caster {
                wheel: 0,
                pivot_body: [1.08, 0.0, 1.0],
                axis_body: [0.0, 0.0, 1.0],
                stop_lever_m: 0.08,
            }),
        )
        .unwrap();
        let mass = a
            .mass(1000.0, [1000.0, 0.0, 0.0, 0.0, 1500.0, 0.0, 0.0, 0.0, 2000.0], [0.8; 3], Some(inertia))
            .unwrap();
        Prepared {
            assembly: a,
            mass,
            predicted_velocity: s.velocity,
            limits: std::array::from_fn(|i| WheelLimit {
                normal_impulse_ns: if i == 0 { nose_load_ns } else { 0.0 },
                static_mu: 0.8,
                kinetic_mu: 0.68,
                brake_impulse_ns: 0.0,
            }),
            caster: Some((limit, 0.08)),
            linkage,
        }
    }

    #[test]
    fn a_caster_stop_constrains_trapezoidal_angle_and_keeps_the_body_reaction() {
        for sign in [-1.0, 1.0] {
            let limit = 0.5;
            let mut s = state();
            s.caster_angle = sign * (limit - H / 2.0);
            s.velocity[9] = sign;
            let p = caster_fixture(&s, limit, 0.06, None, 0.0);
            let (next, d) = substep(&s, POLICY, H, p).unwrap();
            assert!((next.caster_angle - sign * limit).abs() < 1e-14);
            assert!(next.velocity[9].abs() < 1e-12);
            assert!(sign * next.velocity[5] > 0.0, "opposite body reaction to the stopping impulse");
            assert!(sign * d.impulses[9] < 0.0 && d.work_j < 0.0);

            // Arriving fast, staying in travel would need the end rate turned back past zero:
            // the stop doesn't reflect the caster but stops it, holding the angle at the stop.
            let mut s = state();
            s.caster_angle = sign * (limit - 0.05 * H);
            s.velocity[9] = 4.0 * sign;
            let p = caster_fixture(&s, limit, 0.06, None, 0.0);
            let (next, d) = substep(&s, POLICY, H, p).unwrap();
            assert_eq!(next.caster_angle, sign * limit);
            assert!(next.velocity[9].abs() < 1e-12, "{}", next.velocity[9]);
            assert!(sign * d.impulses[9] < 0.0 && d.work_j < 0.0);
        }
    }

    mod profile {
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/m7-ground-profile-revised.rs"));
    }

    fn linked_caster<'a>(
        s: &State,
        d: &'a vfs_core::flight_model::NoseSteeringDefinition,
        pedal: f64,
    ) -> Prepared<'a> {
        caster_fixture(s, d.caster_limit_rad, d.inertia_kg_m2, Some(Linkage { definition: d, pedal }), 0.0)
    }

    #[test]
    fn pedal_slews_the_linkage_and_the_airborne_caster_reacts_through_the_body() {
        let d = profile::ground_profile().steering.unwrap();
        for sign in [-1.0, 1.0] {
            let s = state();
            let (next, _) = tick(&s, 0.0, POLICY, |_, s| Ok(linked_caster(s, &d, sign))).unwrap();
            let expected = sign * d.linkage_rate_rad_s / 120.0;
            assert!((next.linkage_angle - expected).abs() < 1e-15);
            assert!(sign * next.caster_angle > 0.0 && sign * next.caster_angle < expected.abs());
            assert!(sign * next.velocity[9] > 0.0 && sign * next.velocity[5] < 0.0);
            let mass = linked_caster(&s, &d, sign).mass;
            let momentum = mass.momentum(next.velocity).unwrap();
            assert!(momentum[..9].iter().all(|x| x.abs() < 1e-13));
            assert!(sign * momentum[9] > 0.0);

            // A quarter-step ramp followed by three quarters at the requested angle.
            let target = sign * 0.25 * d.linkage_rate_rad_s * H;
            let pedal = target / d.linkage_limit_rad;
            let (early, _) = substep(&s, POLICY, H, linked_caster(&s, &d, pedal)).unwrap();
            assert!((early.linkage_angle - target).abs() < 1e-15);
            let mid_rate = 0.5 * early.velocity[9];
            let mean_linkage = (0.25 * 0.5 + 0.75) * target;
            let torque = d.linkage_stiffness_nm_per_rad * (mean_linkage - 0.5 * early.caster_angle)
                - d.damping_nm_s_per_rad * mid_rate;
            assert!((mass.momentum(early.velocity).unwrap()[9] - H * torque).abs() < 1e-14);
            let (held, _) = tick(&early, H, POLICY, |_, s| Ok(linked_caster(s, &d, pedal))).unwrap();
            assert_eq!(held.linkage_angle.to_bits(), early.linkage_angle.to_bits());
        }
    }

    #[test]
    fn held_linkage_dissipates_damper_work_and_limits_the_spring_torque() {
        let d = profile::ground_profile().steering.unwrap();
        for sign in [-1.0, 1.0] {
            for (deflection, limited) in [(0.01, false), (0.42, true)] {
                let mut s = state();
                s.caster_angle = sign * deflection;
                s.velocity[9] = 0.8 * sign;
                let mass = linked_caster(&s, &d, 0.0).mass;
                let (next, _) = substep(&s, POLICY, H, linked_caster(&s, &d, 0.0)).unwrap();
                let mid_rate = 0.5 * (s.velocity[9] + next.velocity[9]);
                let damper = -d.damping_nm_s_per_rad * mid_rate;
                let before = mass.momentum(s.velocity).unwrap();
                let after = mass.momentum(next.velocity).unwrap();
                assert!((before[5] - after[5]).abs() < 1e-14);
                if limited {
                    let impulse = H * (-sign * d.linkage_torque_limit_nm + damper);
                    assert!((after[9] - before[9] - impulse).abs() < 1e-14);
                } else {
                    let energy = |s: &State| {
                        mass.kinetic_energy(s.velocity).unwrap()
                            + 0.5 * d.linkage_stiffness_nm_per_rad * s.caster_angle.powi(2)
                    };
                    assert!(energy(&next) < energy(&s));
                    assert!((energy(&next) - energy(&s) - H * damper * mid_rate).abs() < 1e-14);
                }
            }
        }
    }

    #[test]
    fn a_loaded_stationary_tyre_opposes_caster_recentering() {
        let d = profile::ground_profile().steering.unwrap();
        for sign in [-1.0, 1.0] {
            let mut s = state();
            s.caster_angle = sign * 0.02;
            let free = substep(&s, POLICY, H, linked_caster(&s, &d, 0.0)).unwrap().0;
            let linkage = Linkage { definition: &d, pedal: 0.0 };
            let loaded = caster_fixture(&s, d.caster_limit_rad, d.inertia_kg_m2, Some(linkage), 3500.0 * H);
            let (next, diagnostic) = substep(&s, POLICY, H, loaded).unwrap();
            assert!(sign * free.velocity[9] < 0.0);
            assert!(next.velocity[9].abs() < free.velocity[9].abs());
            assert!(sign * next.caster_angle > sign * free.caster_angle);
            assert!(next.modes.tyre[0] && diagnostic.impulses[1] * sign < 0.0);
            assert!(diagnostic.speeds_mps[1].abs() <= solver::RESIDUAL_LIMIT_MPS);
        }
    }

    #[test]
    fn the_authored_trainer_can_steer_with_the_nose_gear_in_any_slot() {
        let d = profile::ground_profile().steering.unwrap();
        let mut aircraft = crate::aircraft::trainer();
        let body = crate::aerodynamics::mass_properties(&aircraft, aircraft.fuel_capacity);
        let mut by_slot = Vec::new();
        for _ in 0..3 {
            let (next, _) = tick(&state(), 0.0, POLICY, |_, s| {
                let (assembly, mass) = Assembly::from_gear(
                    s.attitude,
                    &body,
                    &aircraft.gear,
                    Some(&d),
                    s.caster_angle,
                    |_, _| Ok(None),
                )?;
                Ok(Prepared {
                    assembly,
                    mass,
                    predicted_velocity: s.velocity,
                    limits: [WheelLimit {
                        normal_impulse_ns: 0.0,
                        static_mu: 0.8,
                        kinetic_mu: 0.68,
                        brake_impulse_ns: 0.0,
                    }; 3],
                    caster: Some((d.caster_limit_rad, d.trail_m)),
                    linkage: Some(Linkage { definition: &d, pedal: 1.0 }),
                })
            })
            .unwrap();
            assert!(next.caster_angle > 0.0 && next.velocity[5] < 0.0);
            by_slot.push(next);
            aircraft.gear.rotate_left(1);
        }
        for s in &by_slot[1..] {
            assert!((s.caster_angle - by_slot[0].caster_angle).abs() < 1e-14);
            for (a, b) in s.velocity[..6].iter().zip(&by_slot[0].velocity[..6]) {
                assert!((a - b).abs() < 1e-14);
            }
        }
    }

    #[test]
    fn rejected_steering_input_cannot_advance_linkage_or_caster() {
        let d = profile::ground_profile().steering.unwrap();
        let s = state();
        let expected = tick(&s, 0.0, POLICY, |_, s| Ok(linked_caster(s, &d, 1.0))).unwrap().0;
        for bad in [f64::NAN, -1.001, 1.001] {
            let failed = tick(&s, 0.0, POLICY, |time, s| {
                let pedal = if time > 2.5 * H {
                    assert!(s.linkage_angle > 0.0 && s.caster_angle > 0.0);
                    bad
                } else {
                    1.0
                };
                Ok(linked_caster(s, &d, pedal))
            });
            assert!(matches!(failed, Err(Failure::Model(SimError::InvalidInput("ground steering linkage")))));
            assert_eq!(s, state());
            assert_eq!(tick(&s, 0.0, POLICY, |_, s| Ok(linked_caster(s, &d, 1.0))).unwrap().0, expected);
        }
        let mut p = linked_caster(&s, &d, 0.0);
        p.caster = Some((d.caster_limit_rad * 0.5, 0.08));
        assert!(substep(&s, POLICY, H, p).is_err());
        let mut p = prepare(&s, 0.0, 0.0, false);
        p.linkage = Some(Linkage { definition: &d, pedal: 0.0 });
        assert!(substep(&s, POLICY, H, p).is_err());
        let mut invalid = d;
        invalid.damping_nm_s_per_rad = -1.0;
        assert!(substep(&s, POLICY, H, linked_caster(&s, &invalid, 0.0)).is_err());
    }

    #[test]
    fn loss_and_release_clear_modes_and_fast_lateral_slip_cannot_recapture() {
        let mut s = state();
        s.modes = Modes { tyre: [true; 3], brake: [true; 3] };
        let (released, _) = substep(&s, POLICY, H, prepare(&s, 0.0, 0.0, true)).unwrap();
        assert_eq!(released.modes.brake, [false; 3]);
        s.velocity[1] = 2.0;
        let (sliding, _) = substep(&s, POLICY, H, prepare(&s, 0.0, 100.0, true)).unwrap();
        assert_eq!(sliding.modes.tyre, [false; 3]);
        assert!(sliding.velocity[1] > 0.0);
        let (next, _) = substep(&sliding, POLICY, H, prepare(&sliding, 0.0, 100.0, true)).unwrap();
        assert_eq!(next.modes.tyre, [false; 3]);
    }
}
