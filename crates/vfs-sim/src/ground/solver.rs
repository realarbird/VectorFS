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
/// A solve that misses [`RESIDUAL_LIMIT_MPS`] after its [`SWEEPS`] goes on from where it is, for whole
/// rounds of them, until it meets it: up to this many rounds in all, 1,008 sweeps, and then it fails
/// (m7-ground-pauses.md, G). A solve that meets it in its first round takes that one alone.
pub(crate) const ROUNDS: usize = 21;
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
    /// The caster's wheel. The stop row and that tyre's lateral row both turn mostly the
    /// caster's small inertia, so they are nearly parallel and solving them in turn converges
    /// too slowly to meet the gate (a caster sliding into its stop); the stop is solved inside
    /// that wheel's block instead.
    pub wheel: usize,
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

type JointMatrix = [[f64; 4]; 4];

fn dot4(a: [f64; 4], b: [f64; 4]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

fn joint_objective(a: &JointMatrix, q: [f64; 4], x: [f64; 4]) -> f64 {
    dot4(q, x) + 0.5 * dot4(x, a.map(|row| dot4(row, x)))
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
    let bisects = hypot(&free) > radius;
    #[cfg(test)]
    pauses::DISCS.with(|n| n.set(n.get().map(|n| [n[0] + 1, n[1] + usize::from(bisects)])));
    if !bisects {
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

/// [`local`] with the caster's stop as a fourth row: the tyre's disc, the brake's interval and
/// the stop's. At the optimum each interval row is on a bound or free. For each such active
/// set the bound rows are fixed, the free ones eliminated by their Schur complement, which
/// leaves the tyre's disc problem; their values then follow, and those inside their intervals
/// are feasible candidates. The optimum is one of them, and a deterministic objective
/// comparison selects it.
fn local_with_stop(a: &JointMatrix, q: [f64; 4], limits: Limits, stop: Stop) -> Result<[f64; 4], Failure> {
    const LOW: usize = 0;
    const HIGH: usize = 1;
    const FREE: usize = 2;
    let bounds = [[-limits.brake, limits.brake], [stop.minimum_impulse, stop.maximum_impulse]];
    let mut best = [0.0; 4];
    let mut best_objective = f64::INFINITY;
    for brake_state in [LOW, HIGH, FREE] {
        for stop_state in [LOW, HIGH, FREE] {
            let states = [brake_state, stop_state];
            // A bound at infinity holds nothing; a brake of no capacity is held at zero.
            if (0..2).any(|k| states[k] != FREE && !bounds[k][states[k]].is_finite())
                || limits.brake == 0.0 && brake_state != LOW
            {
                continue;
            }
            let mut x = [0.0; 4];
            let mut free = [0usize; 2];
            let mut free_count = 0;
            for k in 0..2 {
                if states[k] == FREE {
                    free[free_count] = 2 + k;
                    free_count += 1;
                } else {
                    x[2 + k] = bounds[k][states[k]];
                }
            }
            // The linear term with the bound rows in place.
            let shifted: [f64; 4] = std::array::from_fn(|i| {
                q[i] + (2..4).filter(|j| !free[..free_count].contains(j)).map(|j| a[i][j] * x[j]).sum::<f64>()
            });
            // The free rows' inverse, 0, 1 or 2 of them.
            let inverse: [[f64; 2]; 2] = match free_count {
                0 => [[0.0; 2]; 2],
                1 => {
                    let f = free[0];
                    if a[f][f] <= 0.0 {
                        return Err(Failure::SingularBlock);
                    }
                    [[1.0 / a[f][f], 0.0], [0.0, 0.0]]
                }
                _ => {
                    let (f, g) = (free[0], free[1]);
                    let det = a[f][f] * a[g][g] - a[f][g] * a[g][f];
                    if a[f][f] <= 0.0 || det <= 0.0 || !det.is_finite() {
                        return Err(Failure::SingularBlock);
                    }
                    [[a[g][g] / det, -a[f][g] / det], [-a[g][f] / det, a[f][f] / det]]
                }
            };
            let free = &free[..free_count];
            // Schur complement onto the tyre: C = A_TT - A_TF M^-1 A_FT, d = q_T - A_TF M^-1 q_F.
            let through = |i: usize, column: &dyn Fn(usize) -> f64| -> f64 {
                let mut sum = 0.0;
                for (m, &fm) in free.iter().enumerate() {
                    for (n, &fn_) in free.iter().enumerate() {
                        sum += a[i][fm] * inverse[m][n] * column(fn_);
                    }
                }
                sum
            };
            let c = [
                [a[0][0] - through(0, &|f| a[f][0]), a[0][1] - through(0, &|f| a[f][1])],
                [a[1][0] - through(1, &|f| a[f][0]), a[1][1] - through(1, &|f| a[f][1])],
            ];
            let d = [shifted[0] - through(0, &|f| shifted[f]), shifted[1] - through(1, &|f| shifted[f])];
            let tire = disc(c, d, limits.tire)?;
            x[0] = tire[0];
            x[1] = tire[1];
            for (m, &fm) in free.iter().enumerate() {
                x[fm] = -free
                    .iter()
                    .enumerate()
                    .map(|(n, &fn_)| {
                        inverse[m][n] * (shifted[fn_] + a[fn_][0] * tire[0] + a[fn_][1] * tire[1])
                    })
                    .sum::<f64>();
            }
            if (0..2).all(|k| bounds[k][0] <= x[2 + k] && x[2 + k] <= bounds[k][1]) {
                let value = joint_objective(a, q, x);
                if value < best_objective {
                    best = x;
                    best_objective = value;
                }
            }
        }
    }
    if !best_objective.is_finite() || !best.iter().all(|x| x.is_finite()) {
        return Err(Failure::InvalidInput);
    }
    Ok(best)
}

/// A row whose Cholesky pivot falls under this share of its diagonal depends on the rows before
/// it. Three holding tyres over-constrain the airframe's motion in the ground plane (the two
/// mains' lateral rows alike to 1e-12), so some do.
const DEPENDENT_PIVOT: f64 = 1e-9;

/// The exact minimum of the solve's objective with every row that has room to act held to its
/// target: each tyre's pair with a nonzero disc, each brake with a nonzero interval and the
/// stop, the others at zero. Cholesky in row order; a dependent row ([`DEPENDENT_PIVOT`]) takes
/// no impulse. None when the result leaves a disc or an interval, the minimum then lying on a
/// bound. With a caster locked on its stop and every tyre holding, the rows are singular and
/// the sweeps alone converge too slowly; from this start they confirm it.
fn interior(a: &Matrix, velocity: [f64; ROWS], limits: [Limits; WHEELS], stop: Stop) -> Option<[f64; ROWS]> {
    let mut rows = [0; ROWS];
    let mut count = 0;
    for (wheel, limit) in limits.iter().enumerate() {
        for (row, room) in [limit.tire, limit.tire, limit.brake].iter().enumerate() {
            if *room > 0.0 {
                rows[count] = 3 * wheel + row;
                count += 1;
            }
        }
    }
    rows[count] = STOP_ROW;
    count += 1;
    let rows = &rows[..count];
    let mut lower = [[0.0; ROWS]; ROWS];
    let mut independent = [false; ROWS];
    for i in 0..count {
        for j in 0..i {
            if independent[j] {
                let sum: f64 = (0..j).filter(|&k| independent[k]).map(|k| lower[i][k] * lower[j][k]).sum();
                lower[i][j] = (a[rows[i]][rows[j]] - sum) / lower[j][j];
            }
        }
        let pivot = a[rows[i]][rows[i]]
            - (0..i).filter(|&k| independent[k]).map(|k| lower[i][k] * lower[i][k]).sum::<f64>();
        if pivot > DEPENDENT_PIVOT * a[rows[i]][rows[i]] {
            lower[i][i] = libm::sqrt(pivot);
            independent[i] = true;
        }
    }
    let target = |row: usize| if row == STOP_ROW { stop.target_mps } else { 0.0 };
    let mut y = [0.0; ROWS];
    for i in (0..count).filter(|&i| independent[i]) {
        let sum: f64 = (0..i).filter(|&k| independent[k]).map(|k| lower[i][k] * y[k]).sum();
        y[i] = (target(rows[i]) - velocity[rows[i]] - sum) / lower[i][i];
    }
    let mut x = [0.0; ROWS];
    for i in (0..count).rev().filter(|&i| independent[i]) {
        let sum: f64 = (i + 1..count).filter(|&k| independent[k]).map(|k| lower[k][i] * x[k]).sum();
        x[i] = (y[i] - sum) / lower[i][i];
    }
    let mut impulses = [0.0; ROWS];
    for (i, &row) in rows.iter().enumerate() {
        impulses[row] = x[i];
    }
    let inside = impulses.iter().all(|x| x.is_finite())
        && limits.iter().enumerate().all(|(wheel, limit)| {
            hypot(&impulses[3 * wheel..3 * wheel + 2]) <= limit.tire
                && impulses[3 * wheel + 2].abs() <= limit.brake
        })
        && stop.minimum_impulse <= impulses[STOP_ROW]
        && impulses[STOP_ROW] <= stop.maximum_impulse;
    inside.then_some(impulses)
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
    // `solve` comes through here, so this one clock times both (m7-adapter-step6.md, G).
    #[cfg(feature = "timing")]
    let _clock = crate::timing::Clock::start();
    let outcome = sweep(a, velocity, limits, stop, available_energy_j, true);
    #[cfg(test)]
    capture::record(a, velocity, limits, stop, available_energy_j, &outcome);
    outcome
}

/// Test-only: what a captured solve was doing (m7-ground-pauses.md).
#[cfg(test)]
pub(crate) mod pauses;

/// Test-only: the solves' inputs and outcomes, kept on this thread while a [`capture::Capture`]
/// lives, for the convergence diagnosis (m7-solver-convergence.md). It only records: no solve
/// reads it, and without a live `Capture` it keeps nothing.
#[cfg(test)]
pub(crate) mod capture {
    use super::{Failure, Limits, Matrix, ROWS, Solution, Stop, WHEELS};
    use std::{cell::RefCell, collections::VecDeque, fmt::Write};

    /// How many of the latest solves are kept whatever their residual: more than one tick's
    /// worst case (four substeps of seven mode passes, each a free and a stop solve).
    pub(crate) const RECENT: usize = 64;

    /// One solve, exactly as `solve_with_stop` was called, and what it returned.
    #[derive(Clone, Debug)]
    pub(crate) struct Captured {
        /// The thread's count of solves before this one.
        pub index: usize,
        pub a: Matrix,
        pub velocity: [f64; ROWS],
        pub limits: [Limits; WHEELS],
        pub stop: Option<Stop>,
        pub available_energy_j: f64,
        pub outcome: Result<Solution, Failure>,
        /// The integrator's note for this solve, where it left one.
        pub note: Option<Note>,
    }

    /// What the integrator was solving: its mode pass (from 1) and the mode bits it tried.
    #[derive(Clone, Copy, Debug)]
    pub(crate) struct Note {
        pub mode_pass: usize,
        pub tyre_static: [bool; WHEELS],
        pub brake_static: [bool; WHEELS],
        /// The rows' Jacobian (ECEF linear, body angular, the wheels' and the caster's rates)
        /// and the free prediction they act on, so the system's origin can be read back.
        pub rows: [[f64; 10]; ROWS],
        pub predicted: [f64; 10],
        /// Each wheel's strut compression, m; NaN for a wheel with no surface.
        pub depth_m: [f64; WHEELS],
    }

    /// The integrator's context for the solves that follow, until it leaves another.
    pub(crate) fn note(note: Note) {
        LAST_NOTE.with(|n| n.set(Some(note)));
        LOG.with(|log| {
            if let Some(log) = log.borrow_mut().as_mut() {
                log.note = Some(note);
            }
        });
    }

    #[derive(Default)]
    struct Log {
        note: Option<Note>,
        keep_from_mps: f64,
        solves: usize,
        recent: VecDeque<Captured>,
        kept: Vec<Captured>,
        residuals: Vec<f64>,
    }

    thread_local! {
        static LOG: RefCell<Option<Log>> = const { RefCell::new(None) };
    }

    /// The residual a solve returned, or the one it failed with; None for a failure that has none.
    pub(crate) fn residual(outcome: &Result<Solution, Failure>) -> Option<f64> {
        match outcome {
            Ok(solution) => Some(solution.residual_mps),
            Err(Failure::NotConverged { residual_mps }) => Some(*residual_mps),
            Err(_) => None,
        }
    }

    pub(super) fn record(
        a: &Matrix,
        velocity: [f64; ROWS],
        limits: [Limits; WHEELS],
        stop: Option<Stop>,
        available_energy_j: f64,
        outcome: &Result<Solution, Failure>,
    ) {
        if let Some(dir) = std::env::var_os("VFS_SOLVER_STATS") {
            STATS.with(|stats| {
                let mut stats = stats.borrow_mut();
                let stats = stats.get_or_insert_with(|| Stats::new(dir));
                let (index, before) = (stats.solves, stats.largest_residual_mps);
                stats.add(a, velocity, limits, stop.is_some(), outcome);
                let captured = || Captured {
                    index,
                    a: *a,
                    velocity,
                    limits,
                    stop,
                    available_energy_j,
                    outcome: *outcome,
                    note: LAST_NOTE.with(std::cell::Cell::get),
                };
                if residual(outcome).is_some_and(|r| r > before) {
                    stats.largest_system = Some(captured());
                }
                if stats.at == Some(index) {
                    stats.at_system = Some(captured());
                }
            });
        }
        LOG.with(|log| {
            let mut log = log.borrow_mut();
            let Some(log) = log.as_mut() else { return };
            let captured = Captured {
                index: log.solves,
                a: *a,
                velocity,
                limits,
                stop,
                available_energy_j,
                outcome: *outcome,
                note: log.note,
            };
            log.solves += 1;
            let residual = residual(outcome);
            log.residuals.push(residual.unwrap_or(f64::NAN));
            let went_on = super::pauses::LAST_ROUND.with(std::cell::Cell::get) > 1;
            if outcome.is_err() || went_on || residual.is_some_and(|r| r >= log.keep_from_mps) {
                log.kept.push(captured.clone());
            }
            if log.recent.len() == RECENT {
                log.recent.pop_front();
            }
            log.recent.push_back(captured);
        });
    }

    /// With `VFS_SOLVER_STATS` naming a directory, every test thread's solves summarized, and
    /// written there as one JSON file when the thread ends: the residuals by decade, and for the
    /// most alike pair of tyre lateral rows (effective-mass correlation past 1 - 1e-6) the
    /// difference of their free speeds, `mismatch`, where both tyres end inside their discs.
    /// That difference is what the sweeps can't remove from two such rows
    /// (m7-solver-convergence.md).
    struct Stats {
        dir: std::ffi::OsString,
        solves: usize,
        failures: usize,
        largest_residual_mps: f64,
        decades: std::collections::BTreeMap<i32, usize>,
        /// Solves with an alike pair whose tyres both had room.
        paired: usize,
        /// Of those, the ones whose two tyres ended inside their discs, by mismatch decade.
        inside: usize,
        inside_decades: std::collections::BTreeMap<i32, usize>,
        /// And by their residual's decade.
        inside_residual_decades: std::collections::BTreeMap<i32, usize>,
        /// The largest mismatches with both inside (or failed): (mismatch, residual, solve).
        worst: Vec<(f64, f64, usize)>,
        /// The largest residuals: (residual, solve, kind), the kind 0 with no alike pair, 1 with
        /// one not both inside, 2 with both inside, plus 10 with a stop row.
        largest: Vec<(f64, usize, u8)>,
        /// The solve with the largest residual, whole, for the replica.
        largest_system: Option<Captured>,
        /// `VFS_SOLVER_STATS_AT`: one solve's index on each thread, kept whatever its residual,
        /// so a solve found in one run can be read back from another.
        at: Option<usize>,
        at_system: Option<Captured>,
    }

    fn decade(x: f64) -> i32 {
        if x > 0.0 { libm::floor(libm::log10(x)) as i32 } else { -99 }
    }

    impl Stats {
        fn new(dir: std::ffi::OsString) -> Self {
            Self {
                dir,
                solves: 0,
                failures: 0,
                largest_residual_mps: 0.0,
                decades: Default::default(),
                paired: 0,
                inside: 0,
                inside_decades: Default::default(),
                inside_residual_decades: Default::default(),
                worst: Vec::new(),
                largest: Vec::new(),
                largest_system: None,
                at: std::env::var("VFS_SOLVER_STATS_AT").ok().and_then(|v| v.parse().ok()),
                at_system: None,
            }
        }

        fn add(
            &mut self,
            a: &Matrix,
            velocity: [f64; ROWS],
            limits: [Limits; WHEELS],
            stop: bool,
            outcome: &Result<Solution, Failure>,
        ) {
            let index = self.solves;
            self.solves += 1;
            self.failures += usize::from(outcome.is_err());
            let residual = residual(outcome).unwrap_or(f64::NAN);
            if residual.is_finite() {
                self.largest_residual_mps = self.largest_residual_mps.max(residual);
                *self.decades.entry(decade(residual)).or_default() += 1;
            }
            let kind = self.pair(a, velocity, limits, outcome, residual, index);
            if residual.is_finite() {
                self.largest.push((residual, index, kind + if stop { 10 } else { 0 }));
                self.largest.sort_by(|x, y| y.0.total_cmp(&x.0));
                self.largest.truncate(5);
            }
        }

        /// Counts the solve's alike pair, if any; returns its kind (see `largest`).
        fn pair(
            &mut self,
            a: &Matrix,
            velocity: [f64; ROWS],
            limits: [Limits; WHEELS],
            outcome: &Result<Solution, Failure>,
            residual: f64,
            index: usize,
        ) -> u8 {
            let mut pair = None;
            let mut alike = 1.0 - 1e-6;
            for i in 0..WHEELS {
                for j in i + 1..WHEELS {
                    let (p, q) = (3 * i + 1, 3 * j + 1);
                    let room = limits[i].tire > 0.0 && limits[j].tire > 0.0;
                    let correlation = a[p][q] / libm::sqrt(a[p][p] * a[q][q]);
                    if room && correlation > alike {
                        alike = correlation;
                        pair = Some((i, j));
                    }
                }
            }
            let Some((i, j)) = pair else { return 0 };
            self.paired += 1;
            let inside = |w: usize| match outcome {
                Ok(s) => super::hypot(&s.impulses[3 * w..3 * w + 2]) < limits[w].tire * (1.0 - 1e-9),
                Err(_) => true,
            };
            if !(inside(i) && inside(j)) {
                return 1;
            }
            self.inside += 1;
            let mismatch = (velocity[3 * i + 1] - velocity[3 * j + 1]).abs();
            *self.inside_decades.entry(decade(mismatch)).or_default() += 1;
            if residual.is_finite() {
                *self.inside_residual_decades.entry(decade(residual)).or_default() += 1;
            }
            self.worst.push((mismatch, residual, index));
            self.worst.sort_by(|x, y| y.0.total_cmp(&x.0));
            self.worst.truncate(5);
            2
        }
    }

    fn pairs(decades: &std::collections::BTreeMap<i32, usize>) -> Vec<[i64; 2]> {
        decades.iter().map(|(k, v)| [i64::from(*k), *v as i64]).collect()
    }

    impl Drop for Stats {
        fn drop(&mut self) {
            let thread = std::thread::current();
            let name = thread.name().unwrap_or("unnamed").replace([':', '/', ' '], "_");
            let json = format!(
                "{{\"test\":{:?},\"solves\":{},\"failures\":{},\"largest_residual_mps\":{:?},\"decades\":{:?},\"paired\":{},\"inside\":{},\"inside_mismatch_decades\":{:?},\"inside_residual_decades\":{:?},\"worst\":{:?},\"largest\":{:?},\"largest_row_move_m\":{:?}}}\n",
                thread.name().unwrap_or("unnamed"),
                self.solves,
                self.failures,
                self.largest_residual_mps,
                pairs(&self.decades),
                self.paired,
                self.inside,
                pairs(&self.inside_decades),
                pairs(&self.inside_residual_decades),
                self.worst
                    .iter()
                    .map(|(m, r, i)| [*m, if r.is_finite() { *r } else { -1.0 }, *i as f64])
                    .collect::<Vec<_>>(),
                self.largest.iter().map(|(r, i, k)| [*r, *i as f64, f64::from(*k)]).collect::<Vec<_>>(),
                MOVED.with(std::cell::Cell::get)
            );
            let path = std::path::Path::new(&self.dir).join(format!("{name}.json"));
            let _ = std::fs::create_dir_all(&self.dir);
            let _ = std::fs::write(path, json);
            if let Some(system) = &self.largest_system {
                let path = std::path::Path::new(&self.dir).join(format!("{name}.largest.json"));
                let _ = std::fs::write(path, system.json());
            }
            if let Some(system) = &self.at_system {
                let path = std::path::Path::new(&self.dir).join(format!("{name}.at.json"));
                let _ = std::fs::write(path, system.json());
            }
        }
    }

    thread_local! {
        static STATS: RefCell<Option<Stats>> = const { RefCell::new(None) };
        static MOVED: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
        static LAST_NOTE: std::cell::Cell<Option<Note>> = const { std::cell::Cell::new(None) };
    }

    /// The trial moved a loaded tyre's rows this far, m ([`crate::ground::assembly::rows_moved`]);
    /// the thread keeps the largest, and the stats report it.
    pub(crate) fn moved(metres: f64) {
        MOVED.with(|m| m.set(m.get().max(metres.abs())));
    }

    /// Whether `VFS_SOLVER_STATS` names a directory for this test run, read once: the bindings
    /// measure how far (f) moved the rows ([`moved`]) only then.
    pub(crate) fn stats_on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("VFS_SOLVER_STATS").is_some())
    }

    /// Keeps this thread's solves while it lives: the latest [`RECENT`], every failure, and every
    /// solve whose residual reaches `keep_from_mps`; and every solve's residual.
    pub(crate) struct Capture;

    impl Capture {
        pub fn new(keep_from_mps: f64) -> Self {
            LOG.with(|log| *log.borrow_mut() = Some(Log { keep_from_mps, ..Log::default() }));
            Self
        }

        /// How many solves this thread has made since the capture began.
        pub fn solves(&self) -> usize {
            LOG.with(|log| log.borrow().as_ref().map_or(0, |log| log.solves))
        }

        /// The latest solves, oldest first.
        pub fn recent(&self) -> Vec<Captured> {
            LOG.with(|log| {
                log.borrow().as_ref().map_or_else(Vec::new, |log| log.recent.iter().cloned().collect())
            })
        }

        /// The failures and the solves at or past the threshold, in order.
        pub fn kept(&self) -> Vec<Captured> {
            LOG.with(|log| log.borrow().as_ref().map_or_else(Vec::new, |log| log.kept.clone()))
        }

        /// Every solve's residual in order (NaN where a failure has none).
        pub fn residuals(&self) -> Vec<f64> {
            LOG.with(|log| log.borrow().as_ref().map_or_else(Vec::new, |log| log.residuals.clone()))
        }
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            LOG.with(|log| *log.borrow_mut() = None);
        }
    }

    /// A number as Rust's shortest round-trip text, quoted, so `inf` and `-inf` survive JSON and
    /// Python's `float` reads every value back exactly.
    fn number(x: f64) -> String {
        format!("\"{x:?}\"")
    }

    fn list(xs: impl IntoIterator<Item = f64>) -> String {
        format!("[{}]", xs.into_iter().map(number).collect::<Vec<_>>().join(","))
    }

    impl Captured {
        /// One JSON object: the solve's whole input and its outcome.
        pub fn json(&self) -> String {
            let mut out = String::new();
            let a = format!("[{}]", self.a.iter().map(|row| list(*row)).collect::<Vec<_>>().join(","));
            let limits = format!(
                "[{}]",
                self.limits.iter().map(|l| list([l.tire, l.brake])).collect::<Vec<_>>().join(",")
            );
            let stop = self.stop.map_or_else(
                || "null".to_owned(),
                |s| {
                    format!(
                        "{{\"wheel\":{},\"target_mps\":{},\"minimum_impulse\":{},\"maximum_impulse\":{}}}",
                        s.wheel,
                        number(s.target_mps),
                        number(s.minimum_impulse),
                        number(s.maximum_impulse)
                    )
                },
            );
            let outcome = match self.outcome {
                Ok(s) => format!(
                    "{{\"ok\":true,\"impulses\":{},\"residual_mps\":{},\"work_j\":{}}}",
                    list(s.impulses),
                    number(s.residual_mps),
                    number(s.work_j)
                ),
                Err(failure) => format!(
                    "{{\"ok\":false,\"failure\":\"{failure:?}\",\"residual_mps\":{}}}",
                    residual(&self.outcome).map_or_else(|| "null".to_owned(), number)
                ),
            };
            let note = self.note.map_or_else(
                || "null".to_owned(),
                |n| {
                    format!(
                        "{{\"mode_pass\":{},\"tyre_static\":{:?},\"brake_static\":{:?},\"rows\":[{}],\"predicted\":{},\"depth_m\":{}}}",
                        n.mode_pass,
                        n.tyre_static,
                        n.brake_static,
                        n.rows.iter().map(|row| list(*row)).collect::<Vec<_>>().join(","),
                        list(n.predicted),
                        list(n.depth_m)
                    )
                },
            );
            write!(
                out,
                "{{\"index\":{},\"a\":{a},\"velocity\":{},\"limits\":{limits},\"stop\":{stop},\"available_energy_j\":{},\"outcome\":{outcome},\"note\":{note}}}",
                self.index,
                list(self.velocity),
                number(self.available_energy_j)
            )
            .expect("a string takes any write");
            out
        }
    }
}

/// How long a solve may take, and what it must meet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rule {
    /// The sweeps in a round, and the most rounds.
    pub sweeps: usize,
    pub rounds: usize,
    pub limit_mps: f64,
}

impl Rule {
    pub(crate) const FLOWN: Rule = Rule { sweeps: SWEEPS, rounds: ROUNDS, limit_mps: RESIDUAL_LIMIT_MPS };
}

/// The rule: [`Rule::FLOWN`] outside the unit tests.
fn rule() -> Rule {
    #[cfg(test)]
    {
        pauses::RULE.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        Rule::FLOWN
    }
}

/// The solve; `interior_start` lets a stop's solve begin from [`interior`] (the tests turn it
/// off to show what the sweeps alone leave).
fn sweep(
    a: &Matrix,
    velocity: [f64; ROWS],
    limits: [Limits; WHEELS],
    stop: Option<Stop>,
    available_energy_j: f64,
    interior_start: bool,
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
            || stop.wheel >= WHEELS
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
    // The caster's wheel with the stop row, solved together while a stop is active.
    let joint = stop.map(|stop| {
        let rows = [3 * stop.wheel, 3 * stop.wheel + 1, 3 * stop.wheel + 2, STOP_ROW];
        let block: JointMatrix = std::array::from_fn(|i| std::array::from_fn(|j| a[rows[i]][rows[j]]));
        (stop, rows, block)
    });
    // One joint update: the change in its impulses and the stop's re-solved values.
    let joint_step = |impulses: &[f64; ROWS], speed: &[f64; ROWS]| -> Result<([f64; 4], [f64; 4]), Failure> {
        let (stop, rows, block) = joint.expect("a joint block");
        let previous = rows.map(|r| impulses[r]);
        let q = std::array::from_fn(|i| {
            speed[rows[i]] - dot4(block[i], previous) - if i == 3 { stop.target_mps } else { 0.0 }
        });
        let next = local_with_stop(&block, q, limits[stop.wheel], stop)?;
        Ok((next, std::array::from_fn(|i| next[i] - previous[i])))
    };
    // With a stop acting, the sweeps start from the exact interior minimum when there is one;
    // every other solve starts from zero, as it always has.
    let mut impulses = [0.0; ROWS];
    let mut speed = velocity;
    if let Some(start) = stop.filter(|_| interior_start).and_then(|stop| interior(a, velocity, limits, stop))
    {
        impulses = start;
        for (row, speed) in speed.iter_mut().enumerate() {
            *speed += (0..ROWS).map(|column| a[row][column] * start[column]).sum::<f64>();
        }
    }
    let rule = rule();
    let mut round = 1;
    let residual_mps = loop {
        for _ in 0..rule.sweeps {
            for wheel in 0..WHEELS {
                let start = 3 * wheel;
                if let Some((stop, rows, _)) = joint
                    && stop.wheel == wheel
                {
                    let (next, change) = joint_step(&impulses, &speed)?;
                    for row in 0..ROWS {
                        speed[row] += dot4(rows.map(|column| a[row][column]), change);
                    }
                    for (k, &row) in rows.iter().enumerate() {
                        impulses[row] = next[k];
                    }
                    continue;
                }
                let previous = [impulses[start], impulses[start + 1], impulses[start + 2]];
                let q = std::array::from_fn(|row| speed[start + row] - dot3(blocks[wheel][row], previous));
                let next = local(&blocks[wheel], q, limits[wheel])?;
                let change = std::array::from_fn(|i| next[i] - previous[i]);
                for row in 0..ROWS {
                    speed[row] += dot3([a[row][start], a[row][start + 1], a[row][start + 2]], change);
                }
                impulses[start..start + 3].copy_from_slice(&next);
            }
        }
        // Projected optimality: saturated sliding may have nonzero slip, but a further feasible
        // local minimization must not change any contact speed by more than the frozen gate.
        let mut residual_mps = 0.0f64;
        for wheel in 0..WHEELS {
            let start = 3 * wheel;
            if let Some((stop, _, block)) = joint
                && stop.wheel == wheel
            {
                let (_, change) = joint_step(&impulses, &speed)?;
                for row in &block {
                    residual_mps = residual_mps.max(dot4(*row, change).abs());
                }
                continue;
            }
            let previous = [impulses[start], impulses[start + 1], impulses[start + 2]];
            let q = std::array::from_fn(|row| speed[start + row] - dot3(blocks[wheel][row], previous));
            let next = local(&blocks[wheel], q, limits[wheel])?;
            let change = std::array::from_fn(|i| next[i] - previous[i]);
            for row in &blocks[wheel] {
                residual_mps = residual_mps.max(dot3(*row, change).abs());
            }
        }
        let met = residual_mps.is_finite() && residual_mps <= rule.limit_mps;
        if met || !residual_mps.is_finite() || round >= rule.rounds {
            #[cfg(test)]
            pauses::ended(round, residual_mps);
            if met {
                break residual_mps;
            }
            return Err(Failure::NotConverged { residual_mps });
        }
        round += 1;
    };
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
                wheel: 0,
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
    fn the_joint_stop_minimum_beats_an_independent_dense_feasible_grid() {
        use vfs_core::fdlibm::oracle as math;
        let a = [[2.0, 0.3, -0.8, 0.5], [0.3, 1.4, 0.2, 1.1], [-0.8, 0.2, 1.2, 0.1], [0.5, 1.1, 0.1, 1.0]];
        for (q, brake) in [
            ([0.1, -0.2, 0.3, 0.4], 0.7),
            ([3.0, -2.0, 0.1, 2.5], 0.7),
            ([-4.0, 1.0, 3.0, -1.0], 0.7),
            ([2.0, 3.0, -5.0, 4.0], 0.0),
        ] {
            for upper in [true, false] {
                let stop = Stop {
                    wheel: 0,
                    target_mps: 0.0,
                    minimum_impulse: if upper { f64::NEG_INFINITY } else { 0.0 },
                    maximum_impulse: if upper { 0.0 } else { f64::INFINITY },
                };
                let limits = Limits { tire: 1.2, brake };
                let best = local_with_stop(&a, q, limits, stop).unwrap();
                assert!(hypot(&best[..2]) <= limits.tire * (1.0 + 1e-14));
                assert!(best[2].abs() <= limits.brake);
                assert!(stop.minimum_impulse <= best[3] && best[3] <= stop.maximum_impulse);
                for radial in 0..=4 {
                    for angle in 0..48 {
                        let theta = angle as f64 * std::f64::consts::TAU / 48.0;
                        let r = limits.tire * radial as f64 / 4.0;
                        for brake in -6..=6 {
                            for step in 0..=24 {
                                let push = if upper { -0.25 } else { 0.25 } * step as f64;
                                let sample = [
                                    r * math::cos(theta),
                                    r * math::sin(theta),
                                    limits.brake * brake as f64 / 6.0,
                                    push,
                                ];
                                assert!(
                                    joint_objective(&a, q, best) <= joint_objective(&a, q, sample) + 1e-12,
                                    "{q:?} {upper}: {best:?} vs {sample:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// The stop solved in turn after the wheels each sweep, as before the joint block: the
    /// residual it leaves.
    fn separate_stop_residual(
        a: &Matrix,
        velocity: [f64; ROWS],
        limits: [Limits; WHEELS],
        stop: Stop,
    ) -> Result<f64, Failure> {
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
            let q = speed[STOP_ROW] - a[STOP_ROW][STOP_ROW] * impulses[STOP_ROW] - stop.target_mps;
            let next = (-q / a[STOP_ROW][STOP_ROW]).clamp(stop.minimum_impulse, stop.maximum_impulse);
            let change = next - impulses[STOP_ROW];
            for row in 0..ROWS {
                speed[row] += a[row][STOP_ROW] * change;
            }
            impulses[STOP_ROW] = next;
        }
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
        let q = speed[STOP_ROW] - a[STOP_ROW][STOP_ROW] * impulses[STOP_ROW] - stop.target_mps;
        let next = (-q / a[STOP_ROW][STOP_ROW]).clamp(stop.minimum_impulse, stop.maximum_impulse);
        residual_mps = residual_mps.max((a[STOP_ROW][STOP_ROW] * (next - impulses[STOP_ROW])).abs());
        Ok(residual_mps)
    }

    /// The trainer braked on its left main at 5 kt with the engine off, its nosewheel sliding
    /// into its stop: the system taxi.rs's energy gate met. The stop row and the nose tyre's
    /// lateral row are 0.93 alike (their correlation in the effective-mass metric); solved in turn after the wheels,
    /// 48 sweeps left 2.1e-5 m/s, against the 1e-6 gate. As one block they meet it.
    #[test]
    fn a_caster_sliding_into_its_stop_converges() {
        let a: Matrix = [
            [
                0.13385716233576217,
                -0.0004873468344177743,
                -0.132123329903421,
                0.0010051430040972859,
                -0.0006962749856944287,
                0.00014979656376371494,
                0.0014894510272612654,
                -0.0006962776019903951,
                0.00014979656376371494,
                0.0003543997118018292,
            ],
            [
                -0.0004873468344177743,
                0.01633254380786931,
                1.0373687951801026e-5,
                0.0011894754671631712,
                0.0013478007583040729,
                0.00010498117161239224,
                0.00037150627873983207,
                0.0013478063865382307,
                0.00010498117161239224,
                -0.01686355260674985,
            ],
            [
                -0.132123329903421,
                1.0373687951801026e-5,
                0.13227820735239115,
                0.0001144835428695811,
                -7.815098208942412e-5,
                3.2254104958125795e-5,
                0.00010008483192208969,
                -7.815159240467377e-5,
                3.2254104958125795e-5,
                -1.1674955971828003e-7,
            ],
            [
                0.0010051430040972859,
                0.0011894754671631712,
                0.0001144835428695811,
                0.11435227313637444,
                -0.00016043314672857772,
                -0.11233828330207324,
                0.0009522388102622598,
                -0.00016043350662397956,
                0.00016171669792677717,
                -2.919288819689425e-5,
            ],
            [
                -0.0006962749856944287,
                0.0013478007583040729,
                -7.815098208942412e-5,
                -0.00016043314672857772,
                0.00177679970371422,
                -5.504358795993335e-8,
                0.00016005891771442285,
                0.0017768066732002667,
                -5.504358795993335e-8,
                6.505270267469817e-6,
            ],
            [
                0.00014979656376371494,
                0.00010498117161239224,
                3.2254104958125795e-5,
                -0.11233828330207324,
                -5.504358795993335e-8,
                0.1125485764173707,
                0.000161434280540253,
                -5.504373677637495e-8,
                4.85764173707318e-5,
                -2.8467671495854364e-11,
            ],
            [
                0.0014894510272612654,
                0.00037150627873983207,
                0.00010008483192208969,
                0.0009522388102622598,
                0.00016005891771442285,
                0.000161434280540253,
                0.11435034917893212,
                0.00016005927660176763,
                -0.11233856571945976,
                2.9191231313382073e-5,
            ],
            [
                -0.0006962776019903951,
                0.0013478063865382307,
                -7.815159240467377e-5,
                -0.00016043350662397956,
                0.0017768066732002667,
                -5.504373677637495e-8,
                0.00016005927660176763,
                0.0017768136427413204,
                -5.504373677637495e-8,
                6.50526240517431e-6,
            ],
            [
                0.00014979656376371494,
                0.00010498117161239224,
                3.2254104958125795e-5,
                0.00016171669792677717,
                -5.504358795993335e-8,
                4.85764173707318e-5,
                -0.11233856571945976,
                -5.504373677637495e-8,
                0.1125485764173707,
                -2.8467671495854364e-11,
            ],
            [
                0.0003543997118018292,
                -0.01686355260674985,
                -1.1674955971828003e-7,
                -2.919288819689425e-5,
                6.505270267469817e-6,
                -2.8467671495854364e-11,
                2.9191231313382073e-5,
                6.50526240517431e-6,
                -2.8467671495854364e-11,
                0.01992719367002987,
            ],
        ];
        let velocity = [
            0.014409419113413202,
            -0.032700668924439694,
            0.7725049373272527,
            0.018073384780473378,
            0.0006748233439793083,
            0.3517287022135491,
            0.019646207304506613,
            0.0006748427227277198,
            0.9453044864467193,
            0.023871795732831,
        ];
        let limits = [
            Limits { tire: 3.695002959520995, brake: 0.0 },
            Limits { tire: 7.123182965627606, brake: 1.5972222222222223 },
            Limits { tire: 7.364571608339047, brake: 0.0 },
        ];
        let stop = Stop {
            wheel: 0,
            target_mps: -0.015023815798187247,
            minimum_impulse: 0.0,
            maximum_impulse: f64::INFINITY,
        };
        let energy = 354.54654803030127;
        let before = separate_stop_residual(&a, velocity, limits, stop).unwrap();
        assert!(before > 2e-5, "{before}");
        let out = solve_with_stop(&a, velocity, limits, Some(stop), energy).unwrap();
        assert!(out.residual_mps <= RESIDUAL_LIMIT_MPS, "{}", out.residual_mps);
        assert!(out.impulses[STOP_ROW] >= 0.0);
        for (wheel, limit) in limits.iter().enumerate() {
            assert!(hypot(&out.impulses[3 * wheel..3 * wheel + 2]) <= limit.tire * (1.0 + 1e-14));
            assert!(out.impulses[3 * wheel + 2].abs() <= limit.brake);
        }
        assert!(out.work_j <= 0.0);
    }

    /// Its next failure, 1.4 s later: the same brake held, the aircraft almost stopped, every
    /// tyre holding and the caster locked on its stop. The rows are singular (the mains' lateral
    /// rows alike to 1e-12, rank 7 of 10) and the sweeps contract about 0.93 a sweep, leaving
    /// 6.4e-6 m/s after 48; from the interior start they meet the gate.
    #[test]
    fn a_caster_locked_on_its_stop_with_every_tyre_holding_converges() {
        let a: Matrix = [
            [
                0.13385666586076925,
                -0.0004388358052196124,
                -0.1321231668586199,
                0.0010033272558095329,
                -0.0006971422878744827,
                0.00014983677479239805,
                0.001490955289817707,
                -0.0006971461767896355,
                0.00014983677479239805,
                0.0002928322191301142,
            ],
            [
                -0.0004388358052196124,
                0.016434279170181126,
                1.0009494925744058e-05,
                0.0011902371013413143,
                0.0013491463329838242,
                0.0001047538355705865,
                0.00036897487242381705,
                0.001349154693204472,
                0.0001047538355705865,
                -0.016922058527081483,
            ],
            [
                -0.1321231668586199,
                1.0009494925744058e-05,
                0.13227820735239115,
                0.00011402969366633995,
                -7.802409461815805e-05,
                3.2254104958125795e-05,
                0.00010042643821509532,
                -7.802500041232181e-05,
                3.2254104958125795e-05,
                -1.1674955971828003e-07,
            ],
            [
                0.0010033272558095329,
                0.0011902371013413143,
                0.00011402969366633995,
                0.11434995363021588,
                -0.00015761199887846724,
                -0.11233858220871096,
                0.0009519759069802072,
                -0.00015761251886573278,
                0.00016141779128902637,
                -2.9194864821862434e-05,
            ],
            [
                -0.0006971422878744827,
                0.0013491463329838242,
                -7.802409461815805e-05,
                -0.00015761199887846724,
                0.0017748511981782302,
                -2.678431386217189e-10,
                0.00015761455459975364,
                0.001774861533028615,
                -2.678431386217189e-10,
                6.528223759293568e-06,
            ],
            [
                0.00014983677479239805,
                0.0001047538355705865,
                3.2254104958125795e-05,
                -0.11233858220871096,
                -2.678431386217189e-10,
                0.1125485764173707,
                0.0001615649651527966,
                -2.6806400327217005e-10,
                4.85764173707318e-05,
                -2.8467671495854364e-11,
            ],
            [
                0.001490955289817707,
                0.00036897487242381705,
                0.00010042643821509532,
                0.0009519759069802072,
                0.00015761455459975364,
                0.0001615649651527966,
                0.11435095690457048,
                0.0001576150731327855,
                -0.11233843503484718,
                2.919547882262278e-05,
            ],
            [
                -0.0006971461767896355,
                0.001349154693204472,
                -7.802500041232181e-05,
                -0.00015761251886573278,
                0.001774861533028615,
                -2.6806400327217005e-10,
                0.0001576150731327855,
                0.0017748718680001274,
                -2.680640032721674e-10,
                6.5282134053439494e-06,
            ],
            [
                0.00014983677479239805,
                0.0001047538355705865,
                3.2254104958125795e-05,
                0.00016141779128902637,
                -2.678431386217189e-10,
                4.85764173707318e-05,
                -0.11233843503484718,
                -2.680640032721674e-10,
                0.1125485764173707,
                -2.8467671495854364e-11,
            ],
            [
                0.0002928322191301142,
                -0.016922058527081483,
                -1.1674955971828003e-07,
                -2.9194864821862434e-05,
                6.528223759293568e-06,
                -2.8467671495854364e-11,
                2.919547882262278e-05,
                6.5282134053439494e-06,
                -2.8467671495854364e-11,
                0.01992719367002987,
            ],
        ];
        let velocity = [
            0.0006347757211951422,
            -0.008216073230645401,
            0.0007865187590652238,
            0.00048460648520026826,
            -3.770524266807129e-05,
            0.0004637602488002932,
            0.0005597965460499853,
            -3.7706134010667134e-05,
            0.000953100782517069,
            0.009989966474872899,
        ];
        let limits = [
            Limits { tire: 3.943126769639716, brake: 0.0 },
            Limits { tire: 7.55545512604074, brake: 2.236111111111111 },
            Limits { tire: 7.401281427259484, brake: 0.0 },
        ];
        let stop = Stop { wheel: 0, target_mps: 0.0, minimum_impulse: 0.0, maximum_impulse: f64::INFINITY };
        let energy = 0.012211914059148288;
        assert_eq!(
            pauses::under(pauses::ONE_ROUND, || sweep(&a, velocity, limits, Some(stop), energy, false))
                .unwrap_err(),
            Failure::NotConverged { residual_mps: 6.420697801255441e-6 }
        );
        let out = solve_with_stop(&a, velocity, limits, Some(stop), energy).unwrap();
        assert!(out.residual_mps <= RESIDUAL_LIMIT_MPS, "{}", out.residual_mps);
        assert!(out.impulses[STOP_ROW] >= 0.0);
        for (wheel, limit) in limits.iter().enumerate() {
            assert!(hypot(&out.impulses[3 * wheel..3 * wheel + 2]) <= limit.tire);
            assert!(out.impulses[3 * wheel + 2].abs() <= limit.brake);
        }
        assert!(out.work_j <= 0.0, "{}", out.work_j);
    }

    /// The circuit's landing at seed 172, its failing solve as the engine made it
    /// (m7-solver-convergence.md): the nose clear, the mains' tyres both inside their discs, and
    /// their sideways rows alike to 1 - 1e-11 with free speeds 1.92e-6 m/s apart. That difference
    /// lies along the rows' near-null direction, so no impulse the discs allow removes it: the
    /// sweeps leave it on one main from the second sweep on, and more of them don't move it.
    pub(super) fn the_stall() -> (Matrix, [f64; ROWS], [Limits; WHEELS], f64) {
        let a: Matrix = [
            [
                0.13358340351217649,
                5.8016912929313195e-6,
                -0.1321343205115271,
                0.001380093779527252,
                2.16398177745161e-5,
                0.00015086968909724455,
                0.0013706128216404959,
                2.1639733866648766e-5,
                0.00015086968909724455,
                -5.209289716031689e-7,
            ],
            [
                5.8016912929313195e-6,
                0.02811338475446106,
                -1.1188035063206714e-6,
                0.000534581118026833,
                0.0015589811168201198,
                -4.222470485989864e-6,
                -0.0005894014236209279,
                0.001558974156856224,
                -4.222470485989864e-6,
                -0.022728831255534793,
            ],
            [
                -0.1321343205115271,
                -1.1188035063206714e-6,
                0.13227855352337758,
                0.00012525086287808006,
                2.4620977197780514e-6,
                3.723993172036491e-5,
                0.00012694255166885584,
                2.462076862096257e-6,
                3.723993172036491e-5,
                3.5092599230711963e-9,
            ],
            [
                0.001380093779527252,
                0.000534581118026833,
                0.00012525086287808006,
                0.11435756066213318,
                -6.990540537639195e-5,
                -0.11233667742527441,
                0.0009774370929629425,
                -6.990537252457594e-5,
                0.00016332257472554591,
                -2.90923198871631e-5,
            ],
            [
                2.16398177745161e-5,
                0.0015589811168201198,
                2.4620977197780514e-6,
                -6.990540537639195e-5,
                0.0017667804388442378,
                1.76872782191265e-7,
                7.114135393925165e-5,
                0.0017667724737400999,
                1.7687278219125483e-7,
                7.234990776026764e-6,
            ],
            [
                0.00015086968909724455,
                -4.222470485989864e-6,
                3.723993172036491e-5,
                -0.11233667742527441,
                1.76872782191265e-7,
                0.11254857929278167,
                0.00016566242865649936,
                1.7687277631926255e-7,
                4.8579292781699936e-5,
                9.879500224583913e-13,
            ],
            [
                0.0013706128216404959,
                -0.0005894014236209279,
                0.00012694255166885584,
                0.0009774370929629425,
                7.114135393925165e-5,
                0.00016566242865649936,
                0.11437388689140737,
                7.114132102988459e-5,
                -0.11233433757134346,
                2.9108067006600314e-5,
            ],
            [
                2.1639733866648766e-5,
                0.001558974156856224,
                2.462076862096257e-6,
                -6.990537252457594e-5,
                0.0017667724737400999,
                1.7687277631926255e-7,
                7.114132102988459e-5,
                0.0017667645087070766,
                1.768727763192727e-7,
                7.234965265923493e-6,
            ],
            [
                0.00015086968909724455,
                -4.222470485989864e-6,
                3.723993172036491e-5,
                0.00016332257472554591,
                1.7687278219125483e-7,
                4.8579292781699936e-5,
                -0.11233433757134346,
                1.768727763192727e-7,
                0.11254857929278167,
                9.879500224583913e-13,
            ],
            [
                -5.209289716031689e-7,
                -0.022728831255534793,
                3.5092599230711963e-9,
                -2.90923198871631e-5,
                7.234990776026764e-6,
                9.879500224583913e-13,
                2.9108067006600314e-5,
                7.234965265923493e-6,
                9.879500224583913e-13,
                0.01992719463054363,
            ],
        ];
        let velocity = [
            26.133700216111,
            -0.47170193368415414,
            0.0891054268144498,
            0.04055785454427152,
            -0.01608621815004129,
            26.11158252126458,
            0.03068029767272762,
            -0.01608813955704655,
            26.17181371040186,
            0.002960331153571156,
        ];
        let limits = [
            Limits { tire: 0.0, brake: 0.0 },
            Limits { tire: 15.501464908300719, brake: 0.0 },
            Limits { tire: 11.838986298280702, brake: 0.0 },
        ];
        (a, velocity, limits, 415573.3793984789)
    }

    #[test]
    fn the_mains_sideways_rows_stall_at_their_free_speeds_difference() {
        let (a, velocity, limits, energy) = the_stall();
        let residual = |sweeps: usize, rounds: usize| {
            let rule = Rule { sweeps, rounds, ..Rule::FLOWN };
            match pauses::under(rule, || solve(&a, velocity, limits, energy)) {
                Err(Failure::NotConverged { residual_mps }) => residual_mps,
                other => panic!("{other:?}"),
            }
        };
        let once = residual(SWEEPS, 1);
        assert_eq!(once, 1.993916918873622e-6);
        assert!((velocity[4] - velocity[7]).abs() > RESIDUAL_LIMIT_MPS);
        for budget in [2, 400] {
            let r = residual(budget, 1);
            assert!((r / once - 1.0).abs() < 1e-7, "{budget}: {r}");
        }
        // Nor does going on help it (m7-ground-pauses.md, G and gate GG5): a stall still fails, with
        // every round used.
        pauses::WENT_ON.with(|w| w.borrow_mut().clear());
        let r = residual(SWEEPS, ROUNDS);
        assert!((r / once - 1.0).abs() < 1e-5, "{r}");
        assert_eq!(pauses::WENT_ON.with(|w| w.take()), [(21, r)]);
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
