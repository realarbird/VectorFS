//! Test-only: what a solve that ran out of sweeps was doing (m7-ground-pauses.md). It works on
//! captured solves, with the solver's own local steps, and changes no solve.
use super::capture::Captured;
use super::*;
use std::fmt::Write;

/// The mains' sideways rows.
const MAINS: [usize; 2] = [4, 7];
/// "On its limit": to a part in 1e9.
const EDGE: f64 = 1.0 - 1e-9;

/// The residual the solver itself leaves after `sweeps`.
fn left(c: &Captured, sweeps: usize) -> f64 {
    SWEEP_BUDGET.with(|b| b.set(sweeps));
    let outcome = sweep(&c.a, c.velocity, c.limits, c.stop, c.available_energy_j, true);
    SWEEP_BUDGET.with(|b| b.set(SWEEPS));
    super::capture::residual(&outcome).unwrap_or_else(|| panic!("{outcome:?}"))
}

thread_local! {
    /// The trial (m7-ground-pauses.md): how many more rounds of [`SWEEPS`] a solve that misses its
    /// limit may take. None, unless a test asks.
    pub(crate) static MORE_ROUNDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The solves that went on: the rounds each took in all, and what it left, m/s.
    pub(crate) static WENT_ON: std::cell::RefCell<Vec<(usize, f64)>> = const { std::cell::RefCell::new(vec![]) };
}

/// The trial: a solve that `failed` its limit goes on for whole rounds until it meets it or runs
/// out of them. It's flown again from its start with the longer budget, which is the same sweeps.
pub(super) fn gone_on(
    a: &Matrix,
    velocity: [f64; ROWS],
    limits: [Limits; WHEELS],
    stop: Option<Stop>,
    energy: f64,
    failed: Result<Solution, Failure>,
) -> Result<Solution, Failure> {
    let more = MORE_ROUNDS.with(std::cell::Cell::get);
    if more == 0 || !matches!(failed, Err(Failure::NotConverged { .. })) {
        return failed;
    }
    let mut outcome = failed;
    for rounds in 2..=1 + more {
        SWEEP_BUDGET.with(|b| b.set(rounds * SWEEPS));
        outcome = sweep(a, velocity, limits, stop, energy, true);
        SWEEP_BUDGET.with(|b| b.set(SWEEPS));
        if !matches!(outcome, Err(Failure::NotConverged { .. })) || rounds == 1 + more {
            let left = super::capture::residual(&outcome).unwrap_or(f64::NAN);
            WENT_ON.with(|w| w.borrow_mut().push((rounds, left)));
            break;
        }
    }
    outcome
}

/// What the test's copy of the sweeps may do that the solver doesn't.
#[derive(Clone, Copy, PartialEq)]
enum Try {
    Nothing,
    Interior,
    Handover,
}

/// Every row that can act held still, by [`interior`]'s Cholesky, without a stop's row. None where
/// that leaves a limit.
fn held(c: &Captured) -> Option<[f64; ROWS]> {
    let room = |row: usize| {
        let l = c.limits[row / 3];
        if row % 3 == 2 { l.brake } else { l.tire }
    };
    let rows: Vec<usize> = (0..STOP_ROW).filter(|&row| room(row) > 0.0).collect();
    let n = rows.len();
    let at = |i: usize, j: usize| c.a[rows[i]][rows[j]];
    let mut lower = vec![vec![0.0; n]; n];
    let mut independent = vec![false; n];
    for i in 0..n {
        for j in (0..i).filter(|&j| independent[j]).collect::<Vec<_>>() {
            let sum: f64 = (0..j).map(|k| lower[i][k] * lower[j][k]).sum();
            lower[i][j] = (at(i, j) - sum) / lower[j][j];
        }
        let pivot = at(i, i) - (0..i).map(|k| lower[i][k] * lower[i][k]).sum::<f64>();
        if pivot > DEPENDENT_PIVOT * at(i, i) {
            lower[i][i] = libm::sqrt(pivot);
            independent[i] = true;
        }
    }
    let mut y = vec![0.0; n];
    for i in (0..n).filter(|&i| independent[i]) {
        let sum: f64 = (0..i).map(|k| lower[i][k] * y[k]).sum();
        y[i] = (-c.velocity[rows[i]] - sum) / lower[i][i];
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev().filter(|&i| independent[i]) {
        let sum: f64 = (i + 1..n).map(|k| lower[k][i] * x[k]).sum();
        x[i] = (y[i] - sum) / lower[i][i];
    }
    let mut impulses = [0.0; ROWS];
    for (i, &row) in rows.iter().enumerate() {
        impulses[row] = x[i];
    }
    let inside =
        c.limits.iter().enumerate().all(|(w, l)| {
            hypot(&impulses[3 * w..3 * w + 2]) <= l.tire && impulses[3 * w + 2].abs() <= l.brake
        });
    inside.then_some(impulses)
}

/// The sweeps by hand: the impulses after each, and the residual at the end. With
/// [`Try::Nothing`] it's the solver's own arithmetic.
fn by_hand(c: &Captured, sweeps: usize, attempt: Try) -> (Vec<[f64; ROWS]>, f64) {
    let block = |wheel: usize| -> LocalMatrix {
        std::array::from_fn(|i| std::array::from_fn(|j| c.a[3 * wheel + i][3 * wheel + j]))
    };
    let blocks: [LocalMatrix; WHEELS] = std::array::from_fn(block);
    // One wheel's step: the rows it moves, and their next impulses.
    let step = |wheel: usize, x: &[f64; ROWS], speed: &[f64; ROWS]| -> (Vec<usize>, Vec<f64>) {
        let start = 3 * wheel;
        if let Some(stop) = c.stop.filter(|s| s.wheel == wheel) {
            let rows = [start, start + 1, start + 2, STOP_ROW];
            let a: JointMatrix = std::array::from_fn(|i| std::array::from_fn(|j| c.a[rows[i]][rows[j]]));
            let before = rows.map(|r| x[r]);
            let q = std::array::from_fn(|i| {
                speed[rows[i]] - dot4(a[i], before) - if i == 3 { stop.target_mps } else { 0.0 }
            });
            return (rows.to_vec(), local_with_stop(&a, q, c.limits[wheel], stop).unwrap().to_vec());
        }
        let before = [x[start], x[start + 1], x[start + 2]];
        let q = std::array::from_fn(|row| speed[start + row] - dot3(blocks[wheel][row], before));
        (vec![start, start + 1, start + 2], local(&blocks[wheel], q, c.limits[wheel]).unwrap().to_vec())
    };
    let change = |rows: &[usize], next: &[f64], x: &[f64; ROWS], row: usize| -> f64 {
        let d: Vec<f64> = rows.iter().zip(next).map(|(&r, n)| n - x[r]).collect();
        let first = c.a[row][rows[0]] * d[0] + c.a[row][rows[1]] * d[1] + c.a[row][rows[2]] * d[2];
        if rows.len() == 4 { first + c.a[row][rows[3]] * d[3] } else { first }
    };
    let start = match (attempt, c.stop) {
        (Try::Interior, _) => held(c),
        (_, Some(stop)) => interior(&c.a, c.velocity, c.limits, stop),
        _ => None,
    };
    let mut x = start.unwrap_or([0.0; ROWS]);
    let mut speed = c.velocity;
    if start.is_some() {
        for (row, speed) in speed.iter_mut().enumerate() {
            *speed += (0..ROWS).map(|k| c.a[row][k] * x[k]).sum::<f64>();
        }
    }
    let mut after = Vec::with_capacity(sweeps);
    for _ in 0..sweeps {
        for wheel in 0..WHEELS {
            let (rows, next) = step(wheel, &x, &speed);
            let moved: [f64; ROWS] = std::array::from_fn(|row| change(&rows, &next, &x, row));
            for row in 0..ROWS {
                speed[row] += moved[row];
            }
            for (&row, n) in rows.iter().zip(&next) {
                x[row] = *n;
            }
        }
        if attempt == Try::Handover {
            hand_over(c, &mut x, &mut speed);
        }
        after.push(x);
    }
    let mut residual = 0.0f64;
    for wheel in 0..WHEELS {
        let (rows, next) = step(wheel, &x, &speed);
        for &row in &rows {
            residual = residual.max(change(&rows, &next, &x, row).abs());
        }
    }
    (after, residual)
}

/// Candidate (e): a main on its limit gives its sideways impulse to the other, as far as the
/// other's limit allows.
fn hand_over(c: &Captured, x: &mut [f64; ROWS], speed: &mut [f64; ROWS]) {
    if alike(c) > 1e-6 {
        return;
    }
    let force = |x: &[f64; ROWS], side: usize| hypot(&x[side - 1..=side]);
    let limit = |side: usize| c.limits[side / 3].tire;
    let on = MAINS.map(|side| force(x, side) >= limit(side) * EDGE);
    let (from, to) = match on {
        [true, false] => (MAINS[0], MAINS[1]),
        [false, true] => (MAINS[1], MAINS[0]),
        _ => return,
    };
    let room = libm::sqrt((limit(to) * limit(to) - x[to - 1] * x[to - 1]).max(0.0));
    let given = (x[to] + x[from]).clamp(-room, room) - x[to];
    // Only what it carries, and only away from it.
    let given = if given * x[from] <= 0.0 { 0.0 } else { given };
    x[from] -= given;
    x[to] += given;
    for (row, speed) in speed.iter_mut().enumerate() {
        *speed += (c.a[row][to] - c.a[row][from]) * given;
    }
}

/// How far the mains' sideways rows are from being one row: 1 less their correlation.
fn alike(c: &Captured) -> f64 {
    let [i, j] = MAINS;
    1.0 - c.a[i][j] / libm::sqrt(c.a[i][i] * c.a[j][j])
}

fn where_it_is(force: f64, limit: f64) -> String {
    match force / limit {
        _ if limit == 0.0 => "clear".to_owned(),
        share if share >= EDGE => "ON ITS LIMIT".to_owned(),
        share => format!("inside, {:.1}%", 100.0 * share),
    }
}

/// What a captured solve was doing, in m7-ground-pauses.md's words. The first is its verdict.
pub(crate) fn report(c: &Captured) -> (String, String) {
    let at = [2, 16, 40, 48, 100, 400, 2000].map(|n| left(c, n));
    let [_, _, r40, r48, _, r400, r2000] = at;
    let near: Vec<f64> = (40..=48).map(|n| left(c, n)).collect();
    let (after, mine) = by_hand(c, SWEEPS, Try::Nothing);
    assert_eq!(mine.to_bits(), r48.to_bits(), "the copy of the sweeps isn't the solver's");
    let kind = if r400 >= 0.9 * r48 {
        "stall"
    } else if near.windows(2).any(|w| w[1] > 1.01 * w[0]) {
        "cycle"
    } else if r2000 < RESIDUAL_LIMIT_MPS {
        "slow"
    } else {
        "other"
    };
    let (end, end_residual) = by_hand(c, 20_000, Try::Nothing);
    let end = end.last().unwrap();
    let tire = |w: usize| hypot(&end[3 * w..3 * w + 2]);
    let on = |w: usize| tire(w) >= c.limits[w].tire * EDGE;
    let loaded = |w: usize| c.limits[w].tire > 0.0;
    let what = if (0..WHEELS).all(|w| !loaded(w) || !on(w)) {
        "held"
    } else if loaded(1) && loaded(2) && on(1) != on(2) && alike(c) < 1e-6 {
        "handover"
    } else {
        "sliding"
    };
    let verdict = format!("{kind}, {what}{}", if c.stop.is_some() { ", stop" } else { "" });
    let mut out = String::new();
    let mut line = |text: String| writeln!(out, "        {text}").unwrap();
    line(format!(
        "left after 2, 16, 40, 48, 100, 400, 2000 sweeps: {}; rate {:.4} a sweep; after 20000, {end_residual:.1e}",
        at.map(|r| format!("{r:.2e}")).join(", "),
        libm::pow(r48 / r40, 1.0 / 8.0)
    ));
    let modes = c.note.map_or_else(String::new, |n| {
        format!(
            "; pass {}, tires static {:?}, brakes static {:?}",
            n.mode_pass, n.tyre_static, n.brake_static
        )
    });
    line(format!(
        "at the end: {}{modes}",
        [(0, "nose"), (1, "left"), (2, "right")]
            .map(|(w, name)| {
                let l = c.limits[w];
                let brake = where_it_is(end[3 * w + 2].abs(), l.brake);
                format!("{name} tire {} of {:.4} N s, brake {brake}", where_it_is(tire(w), l.tire), l.tire)
            })
            .join("; ")
    ));
    let (last, before) = (after[SWEEPS - 1], after[SWEEPS - 2]);
    let d: [f64; ROWS] = std::array::from_fn(|i| last[i] - before[i]);
    let most = d.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let names = ["nF", "nS", "nB", "lF", "lS", "lB", "rF", "rS", "rB", "stop"];
    let parts: Vec<String> = names
        .iter()
        .zip(d)
        .filter(|(_, v)| v.abs() >= 0.001 * most)
        .map(|(n, v)| format!("{n} {:+.3}", v / most))
        .collect();
    line(format!("the slow motion, over {most:.1e} N s: {}", parts.join(", ")));
    line(format!(
        "the mains' sideways rows are alike to {:.1e}, their free speeds {:.1e} m/s apart; free speeds {}",
        alike(c),
        (c.velocity[MAINS[0]] - c.velocity[MAINS[1]]).abs(),
        c.velocity.map(|v| format!("{v:.2e}")).join(" ")
    ));
    line(format!(
        "tried: I leaves {:.1e} ({}), H leaves {:.1e}",
        by_hand(c, SWEEPS, Try::Interior).1,
        if held(c).is_some() { "it starts inside" } else { "no such start" },
        by_hand(c, SWEEPS, Try::Handover).1
    ));
    (verdict, out)
}
