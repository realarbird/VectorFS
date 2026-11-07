//! Fixed-order contact impulses. Rows use contact-speed units (metres per second), including
//! the brake row `radius * wheel_rate`; its impulse limit is torque * dt / radius.
//!
//! Each local update minimizes kinetic energy in the effective-mass metric, with a circular
//! tyre bound and a separate brake interval. Clamping an unconstrained inverse-mass step in
//! Euclidean distance would not solve this problem. No warm starts or persistent memory live here.

use vfs_core::math::hypot;

pub(crate) const WHEELS: usize = 3;
pub(crate) const ROWS: usize = WHEELS * 3 + 1;
const STOP_ROW: usize = ROWS - 1;
pub(crate) const SWEEPS: usize = 48;
pub(crate) const RESIDUAL_LIMIT_MPS: f64 = 1e-6;
const RADIAL_STEPS: usize = 48;

type LocalMatrix = [[f64; 3]; 3];
pub(crate) type Matrix = [[f64; ROWS]; ROWS];

#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub tire: f64,
    pub brake: f64,
}

/// A unilateral caster stop, scaled to contact-speed units by the steering lever.
/// Its interval includes zero, so a stop cannot pull the wheel towards itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stop {
    pub target_mps: f64,
    pub minimum_impulse: f64,
    pub maximum_impulse: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Failure {
    InvalidInput,
    SingularBlock,
    NotConverged { residual_mps: f64 },
    PositiveWork { work_j: f64 },
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Solution {
    pub impulses: [f64; ROWS],
    pub residual_mps: f64,
    /// Change in body-plus-rotor kinetic energy due to these impulses.
    pub work_j: f64,
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn objective(a: &LocalMatrix, q: [f64; 3], x: [f64; 3]) -> f64 {
    dot3(q, x) + 0.5 * dot3(x, a.map(|row| dot3(row, x)))
}

/// Minimize 1/2 x'C x + d'x over a disc. C must be positive definite. The Lagrange
/// multiplier of an active disc is bracketed analytically; the fixed bisection has no
/// data-dependent stopping condition. Keeping the upper bracket makes the impulse feasible.
fn disc(c: [[f64; 2]; 2], d: [f64; 2], radius: f64) -> Result<[f64; 2], Failure> {
    if radius == 0.0 {
        return Ok([0.0; 2]);
    }
    let determinant = c[0][0] * c[1][1] - c[0][1] * c[1][0];
    if c[0][0] <= 0.0 || c[1][1] <= 0.0 || determinant <= 0.0 || !determinant.is_finite() {
        return Err(Failure::SingularBlock);
    }
    let at = |multiplier: f64| {
        let a = c[0][0] + multiplier;
        let b = c[1][1] + multiplier;
        let det = a * b - c[0][1] * c[1][0];
        [(-b * d[0] + c[0][1] * d[1]) / det, (c[1][0] * d[0] - a * d[1]) / det]
    };
    let free = at(0.0);
    if hypot(&free) <= radius {
        return Ok(free);
    }
    let (mut low, mut high) = (0.0, hypot(&d) / radius);
    if !high.is_finite() {
        return Err(Failure::InvalidInput);
    }
    for _ in 0..RADIAL_STEPS {
        let middle = low + (high - low) * 0.5;
        let x = at(middle);
        if hypot(&x) > radius {
            low = middle;
        } else {
            high = middle;
        }
    }
    let x = at(high);
    // Roundoff at the boundary must not turn a feasible friction reaction into an overload.
    let scale = (radius / hypot(&x)).min(1.0);
    Ok(x.map(|v| v * scale))
}

/// The optimum is either on a brake bound, or has a free brake whose Schur complement
/// leaves a two-dimensional disc problem. Enumerating those active sets covers the full
/// convex feasible set; a deterministic objective comparison selects their minimum.
fn local(a: &LocalMatrix, q: [f64; 3], limits: Limits) -> Result<[f64; 3], Failure> {
    if limits.tire == 0.0 {
        if limits.brake == 0.0 {
            return Ok([0.0; 3]);
        }
        if a[2][2] <= 0.0 {
            return Err(Failure::SingularBlock);
        }
        return Ok([0.0, 0.0, (-q[2] / a[2][2]).clamp(-limits.brake, limits.brake)]);
    }
    let c = [[a[0][0], a[0][1]], [a[1][0], a[1][1]]];
    let mut best = [0.0; 3];
    let mut best_objective = f64::INFINITY;
    let mut keep = |candidate: [f64; 3]| {
        let value = objective(a, q, candidate);
        if value < best_objective {
            best = candidate;
            best_objective = value;
        }
    };
    for brake in [-limits.brake, limits.brake] {
        let tire = disc(c, [q[0] + a[0][2] * brake, q[1] + a[1][2] * brake], limits.tire)?;
        keep([tire[0], tire[1], brake]);
    }
    if limits.brake > 0.0 {
        let b = a[2][2];
        if b <= 0.0 {
            return Err(Failure::SingularBlock);
        }
        let reduced = [
            [a[0][0] - a[0][2] * a[2][0] / b, a[0][1] - a[0][2] * a[2][1] / b],
            [a[1][0] - a[1][2] * a[2][0] / b, a[1][1] - a[1][2] * a[2][1] / b],
        ];
        let tire = disc(reduced, [q[0] - a[0][2] * q[2] / b, q[1] - a[1][2] * q[2] / b], limits.tire)?;
        let brake = -(q[2] + a[2][0] * tire[0] + a[2][1] * tire[1]) / b;
        if brake.abs() <= limits.brake {
            keep([tire[0], tire[1], brake]);
        }
    }
    if !best_objective.is_finite() || !best.iter().all(|x| x.is_finite()) {
        return Err(Failure::InvalidInput);
    }
    Ok(best)
}

/// Solve three contacts in stable aircraft-gear order. `a` is J M^-1 J'; it is assembled from
/// a positive-definite generalized mass matrix by the caller. Brake/tyre off-diagonal terms
/// must remain: dropping them recreates the poorly conditioned separate-brake iteration.
pub(crate) fn solve(
    a: &Matrix,
    velocity: [f64; ROWS],
    limits: [Limits; WHEELS],
    available_energy_j: f64,
) -> Result<Solution, Failure> {
    solve_with_stop(a, velocity, limits, None, available_energy_j)
}

pub(crate) fn solve_with_stop(
    a: &Matrix,
    velocity: [f64; ROWS],
    limits: [Limits; WHEELS],
    stop: Option<Stop>,
    available_energy_j: f64,
) -> Result<Solution, Failure> {
    if !velocity.iter().chain(a.iter().flatten()).all(|x| x.is_finite())
        || !available_energy_j.is_finite()
        || available_energy_j < 0.0
        || limits.iter().any(|l| !l.tire.is_finite() || !l.brake.is_finite() || l.tire < 0.0 || l.brake < 0.0)
    {
        return Err(Failure::InvalidInput);
    }
    if let Some(stop) = stop
        && (!stop.target_mps.is_finite()
            || stop.minimum_impulse.is_nan()
            || stop.maximum_impulse.is_nan()
            || stop.minimum_impulse > 0.0
            || stop.maximum_impulse < 0.0
            || a[STOP_ROW][STOP_ROW] <= 0.0)
    {
        return Err(Failure::InvalidInput);
    }
    for i in 0..ROWS {
        for j in 0..i {
            if (a[i][j] - a[j][i]).abs() > 1e-12 * a[i][i].abs().max(a[j][j].abs()).max(1.0) {
                return Err(Failure::InvalidInput);
            }
        }
    }
    let blocks: [LocalMatrix; WHEELS] = std::array::from_fn(|wheel| {
        std::array::from_fn(|i| std::array::from_fn(|j| a[3 * wheel + i][3 * wheel + j]))
    });
    let mut impulses = [0.0; ROWS];
    let mut speed = velocity;
    for _ in 0..SWEEPS {
        for wheel in 0..WHEELS {
            let start = 3 * wheel;
            let previous = [impulses[start], impulses[start + 1], impulses[start + 2]];
            let q = std::array::from_fn(|row| speed[start + row] - dot3(blocks[wheel][row], previous));
            let next = local(&blocks[wheel], q, limits[wheel])?;
            let change = std::array::from_fn(|i| next[i] - previous[i]);
            for row in 0..ROWS {
                speed[row] += dot3([a[row][start], a[row][start + 1], a[row][start + 2]], change);
            }
            impulses[start..start + 3].copy_from_slice(&next);
        }
        if let Some(stop) = stop {
            let q = speed[STOP_ROW] - a[STOP_ROW][STOP_ROW] * impulses[STOP_ROW] - stop.target_mps;
            let next = (-q / a[STOP_ROW][STOP_ROW]).clamp(stop.minimum_impulse, stop.maximum_impulse);
            let change = next - impulses[STOP_ROW];
            for row in 0..ROWS {
                speed[row] += a[row][STOP_ROW] * change;
            }
            impulses[STOP_ROW] = next;
        }
    }
    // Projected optimality: saturated sliding may have nonzero slip, but a further feasible
    // local minimization must not change any contact speed by more than the frozen gate.
    let mut residual_mps = 0.0f64;
    for wheel in 0..WHEELS {
        let start = 3 * wheel;
        let previous = [impulses[start], impulses[start + 1], impulses[start + 2]];
        let q = std::array::from_fn(|row| speed[start + row] - dot3(blocks[wheel][row], previous));
        let next = local(&blocks[wheel], q, limits[wheel])?;
        let change = std::array::from_fn(|i| next[i] - previous[i]);
        for row in &blocks[wheel] {
            residual_mps = residual_mps.max(dot3(*row, change).abs());
        }
    }
    if let Some(stop) = stop {
        let q = speed[STOP_ROW] - a[STOP_ROW][STOP_ROW] * impulses[STOP_ROW] - stop.target_mps;
        let next = (-q / a[STOP_ROW][STOP_ROW]).clamp(stop.minimum_impulse, stop.maximum_impulse);
        residual_mps = residual_mps.max((a[STOP_ROW][STOP_ROW] * (next - impulses[STOP_ROW])).abs());
    }
    if !residual_mps.is_finite() || residual_mps > RESIDUAL_LIMIT_MPS {
        return Err(Failure::NotConverged { residual_mps });
    }
    let work_j: f64 = (0..ROWS).map(|i| 0.5 * impulses[i] * (velocity[i] + speed[i])).sum();
    if !work_j.is_finite() || work_j > 1e-6 * available_energy_j.max(1.0) {
        return Err(Failure::PositiveWork { work_j });
    }
    Ok(Solution { impulses, residual_mps, work_j })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> Matrix {
        std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j))))
    }

    #[test]
    fn the_coupled_brake_block_holds_the_feasible_full_power_example() {
        let (mass, inertia, radius, h) = (587.5, 0.8, 0.3, 1.0 / 480.0);
        let mut a = identity();
        a[0][0] = 1.0 / mass + radius * radius / inertia;
        a[0][2] = -radius * radius / inertia;
        a[2][0] = a[0][2];
        a[2][2] = radius * radius / inertia;
        let mut velocity = [0.0; ROWS];
        velocity[0] = 0.0029893617021276592;
        let out =
            solve(&a, velocity, [Limits { tire: 10.0, brake: 322.0 * h / radius }; WHEELS], 1.0).unwrap();
        let reaction = out.impulses[2].abs() * radius / h;
        assert!((reaction - 252.9).abs() < 1e-8, "{reaction}");
        assert!(out.residual_mps < 1e-12);
        assert!(out.work_j <= 0.0);
        assert!((velocity[0] + a[0][0] * out.impulses[0] + a[0][2] * out.impulses[2]).abs() < 1e-12);
    }

    #[test]
    fn saturation_allows_sliding_but_never_exceeds_the_shared_friction_circle() {
        let mut velocity = [0.0; ROWS];
        velocity[..3].copy_from_slice(&[12.0, -7.0, 3.0]);
        let out = solve(&identity(), velocity, [Limits { tire: 2.0, brake: 0.5 }; WHEELS], 100.0).unwrap();
        assert!((hypot(&out.impulses[..2]) - 2.0).abs() < 1e-12);
        assert_eq!(out.impulses[2], -0.5);
        assert!(out.work_j < 0.0);
        assert!(out.residual_mps < RESIDUAL_LIMIT_MPS);
    }

    #[test]
    fn the_active_set_minimum_beats_an_independent_dense_feasible_grid() {
        use vfs_core::fdlibm::oracle as math;
        let a = [[2.0, 0.3, -0.8], [0.3, 1.4, 0.2], [-0.8, 0.2, 1.2]];
        for q in [[0.1, -0.2, 0.3], [3.0, -2.0, 0.1], [-4.0, 1.0, 3.0], [2.0, 3.0, -5.0]] {
            let limits = Limits { tire: 1.2, brake: 0.7 };
            let best = local(&a, q, limits).unwrap();
            assert!(hypot(&best[..2]) <= limits.tire * (1.0 + 1e-14));
            assert!(best[2].abs() <= limits.brake);
            for radial in 0..=4 {
                for angle in 0..64 {
                    let theta = angle as f64 * std::f64::consts::TAU / 64.0;
                    for brake in -8..=8 {
                        let r = limits.tire * radial as f64 / 4.0;
                        let sample =
                            [r * math::cos(theta), r * math::sin(theta), limits.brake * brake as f64 / 8.0];
                        assert!(
                            objective(&a, q, best) <= objective(&a, q, sample) + 1e-12,
                            "{q:?}: {best:?} vs {sample:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn released_brakes_and_airborne_tyres_supply_no_uncommanded_impulse() {
        let out = solve(&identity(), [4.0; ROWS], [Limits { tire: 0.0, brake: 0.0 }; WHEELS], 100.0).unwrap();
        assert_eq!(out.impulses, [0.0; ROWS]);
        assert_eq!(out.work_j, 0.0);
        let out = solve(&identity(), [4.0; ROWS], [Limits { tire: 0.0, brake: 1.0 }; WHEELS], 100.0).unwrap();
        assert_eq!(out.impulses, [0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0]);
    }

    #[test]
    fn contacts_share_body_momentum_without_adding_wheel_or_brake_capacity() {
        let (mass, inertia, radius, h) = (1157.0, 0.8, 0.3, 1.0 / 480.0);
        let spin = radius * radius / inertia;
        let mut a = [[0.0; ROWS]; ROWS];
        for i in 0..WHEELS {
            for j in 0..WHEELS {
                a[3 * i][3 * j] = 1.0 / mass;
                a[3 * i + 1][3 * j + 1] = 1.0 / mass;
            }
            a[3 * i][3 * i] += spin;
            a[3 * i][3 * i + 2] = -spin;
            a[3 * i + 2][3 * i] = -spin;
            a[3 * i + 2][3 * i + 2] = spin;
        }
        let mut velocity = [0.0; ROWS];
        for i in 0..WHEELS {
            velocity[3 * i] = 1700.0 * h / mass;
        }
        let limits = [
            Limits { tire: 5.0, brake: 0.0 },
            Limits { tire: 7.0, brake: 322.0 * h / radius },
            Limits { tire: 7.0, brake: 322.0 * h / radius },
        ];
        let out = solve(&a, velocity, limits, 1.0).unwrap();
        let final_body_speed = velocity[0] + (out.impulses[0] + out.impulses[3] + out.impulses[6]) / mass;
        assert!(final_body_speed.abs() < RESIDUAL_LIMIT_MPS, "{final_body_speed}");
        assert_eq!(out.impulses[2], 0.0, "the nose brake is uninstalled");
        assert!(out.impulses[5].abs() <= limits[1].brake);
        assert!(out.impulses[8].abs() <= limits[2].brake);
        assert!(out.work_j <= 0.0);
    }

    #[test]
    fn an_unconverged_system_returns_a_failed_solve_after_the_frozen_budget() {
        let mut a = identity();
        a[0][3] = 0.999999;
        a[3][0] = a[0][3];
        let mut velocity = [0.0; ROWS];
        velocity[0] = 1.0;
        velocity[3] = -1.0;
        let result = solve(&a, velocity, [Limits { tire: 1e9, brake: 0.0 }; WHEELS], 1e9);
        assert!(
            matches!(result, Err(Failure::NotConverged { residual_mps }) if residual_mps > RESIDUAL_LIMIT_MPS)
        );
    }

    #[test]
    fn a_caster_stop_only_opposes_outward_motion_and_accounts_for_its_work() {
        for sign in [-1.0, 1.0] {
            let mut velocity = [0.0; ROWS];
            velocity[STOP_ROW] = 3.0 * sign;
            let stop = Stop {
                target_mps: sign,
                minimum_impulse: if sign > 0.0 { f64::NEG_INFINITY } else { 0.0 },
                maximum_impulse: if sign > 0.0 { 0.0 } else { f64::INFINITY },
            };
            let out = solve_with_stop(
                &identity(),
                velocity,
                [Limits { tire: 0.0, brake: 0.0 }; WHEELS],
                Some(stop),
                4.5,
            )
            .unwrap();
            assert_eq!(out.impulses[STOP_ROW], -2.0 * sign);
            assert_eq!(out.work_j, -4.0);
            velocity[STOP_ROW] = -3.0 * sign;
            let inward = solve_with_stop(
                &identity(),
                velocity,
                [Limits { tire: 0.0, brake: 0.0 }; WHEELS],
                Some(stop),
                4.5,
            )
            .unwrap();
            assert_eq!(inward.impulses[STOP_ROW], 0.0, "a stop cannot pull a caster towards itself");
            assert_eq!(inward.work_j, 0.0);
        }
    }

    #[test]
    fn malformed_systems_fail_closed() {
        let limits = [Limits { tire: 1.0, brake: 1.0 }; WHEELS];
        assert_eq!(solve(&identity(), [f64::NAN; ROWS], limits, 1.0).unwrap_err(), Failure::InvalidInput);
        let mut a = identity();
        a[0][2] = 0.5;
        assert_eq!(solve(&a, [1.0; ROWS], limits, 1.0).unwrap_err(), Failure::InvalidInput);
        let mut a = identity();
        a[0][0] = -1.0;
        assert_eq!(solve(&a, [1.0; ROWS], limits, 1.0).unwrap_err(), Failure::SingularBlock);
    }
}
