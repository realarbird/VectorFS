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
    let outcome = under(Rule { sweeps, rounds: 1, ..Rule::FLOWN }, || {
        sweep(&c.a, c.velocity, c.limits, c.stop, c.available_energy_j, true)
    });
    super::capture::residual(&outcome).unwrap_or_else(|| panic!("{outcome:?}"))
}

thread_local! {
    /// This thread's rule, [`Rule::FLOWN`] but [`under`] another.
    pub(crate) static RULE: std::cell::Cell<Rule> = const { std::cell::Cell::new(Rule::FLOWN) };
    /// The solves that went on past their first round: the rounds each took in all, and what it left,
    /// m/s.
    pub(crate) static WENT_ON: std::cell::RefCell<Vec<(usize, f64)>> = const { std::cell::RefCell::new(vec![]) };
    /// The round the last solve ended in.
    pub(super) static LAST_ROUND: std::cell::Cell<usize> = const { std::cell::Cell::new(1) };
    /// The discs solved, and those that bisected, while it's Some.
    pub(super) static DISCS: std::cell::Cell<Option<[usize; 2]>> = const { std::cell::Cell::new(None) };
}

/// As it was before G: 48 sweeps, once.
pub(crate) const ONE_ROUND: Rule = Rule { rounds: 1, ..Rule::FLOWN };

/// `run` with `rule` on this thread.
pub(crate) fn under<R>(rule: Rule, run: impl FnOnce() -> R) -> R {
    struct Back(Rule);
    impl Drop for Back {
        fn drop(&mut self) {
            RULE.with(|r| r.set(self.0));
        }
    }
    let _back = Back(RULE.with(|r| r.replace(rule)));
    run()
}

/// How a solve ended: kept if it went on past its first round.
pub(super) fn ended(round: usize, left: f64) {
    LAST_ROUND.with(|l| l.set(round));
    if round > 1 {
        WENT_ON.with(|w| w.borrow_mut().push((round, left)));
        // Gate GG1's list of the tests in which a solve goes on.
        if let Some(out) = std::env::var_os("VFS_WENT_ON_OUT") {
            let mut out = std::fs::OpenOptions::new().create(true).append(true).open(out).unwrap();
            let thread = std::thread::current();
            std::io::Write::write_all(
                &mut out,
                format!("{} round {round}\n", thread.name().unwrap_or("a test's own thread")).as_bytes(),
            )
            .unwrap();
        }
    }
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

/// Three real solves.
mod solves;

/// G's gates on single solves (m7-ground-pauses.md, GG5 to GG7). Its flights are in
/// strips/gate_gg.rs.
mod gates {
    use super::super::tests::the_stall;
    use super::*;

    /// A captured solve, again.
    fn again(c: &Captured) -> Result<Solution, Failure> {
        solve_with_stop(&c.a, c.velocity, c.limits, c.stop, c.available_energy_j)
    }

    fn bits(x: &[f64; ROWS]) -> [u64; ROWS] {
        x.map(f64::to_bits)
    }

    /// What G promises of a solve, on real ones: whole rounds of 48, only for a solve that misses
    /// 1e-6 m/s, and 8 at most. The numbers are written out, not the solver's constants.
    fn as_promised() -> Result<(), String> {
        let rounds = || WENT_ON.with(|w| w.take()).iter().map(|w| w.0).collect::<Vec<_>>();
        rounds();
        for (name, c, sweeps, went_on) in [
            ("a held solve", solves::held(), 96, vec![2]),
            ("a handover", solves::handover(), 96, vec![2]),
            ("a solve that passes", solves::passing(), 48, vec![]),
        ] {
            let got = again(&c).map_err(|e| format!("{name} fails: {e:?}"))?;
            let took = rounds();
            if took != went_on {
                return Err(format!("{name} goes on for {took:?} rounds, not {went_on:?}"));
            }
            if got.residual_mps > 1e-6 {
                return Err(format!("{name} leaves {:e} m/s", got.residual_mps));
            }
            let by_hand = by_hand(&c, sweeps, Try::Nothing).0;
            if bits(&got.impulses) != bits(&by_hand[sweeps - 1]) {
                return Err(format!("{name} isn't {sweeps} sweeps"));
            }
        }
        let (a, velocity, limits, energy) = the_stall();
        match solve(&a, velocity, limits, energy) {
            Err(Failure::NotConverged { residual_mps }) if (1.9e-6..2.1e-6).contains(&residual_mps) => {}
            other => {
                let left = other.map(|s| s.residual_mps);
                return Err(format!("the stall ends in round {:?} with {left:?}", rounds()));
            }
        }
        let took = rounds();
        if took != [8] { Err(format!("the stall takes {took:?} rounds")) } else { Ok(()) }
    }

    #[test]
    fn gg7_g_is_tested() {
        as_promised().unwrap();
        // One more sweep would show in the solve that passes, or the check of it would be empty.
        let c = solves::passing();
        let after = by_hand(&c, 49, Try::Nothing).0;
        assert_ne!(bits(&after[47]), bits(&after[48]));
        for (what, rule, caught) in [
            ("one round only", ONE_ROUND, "a held solve fails"),
            ("1e-5 for the limit", Rule { limit_mps: 1e-5, ..Rule::FLOWN }, "a held solve goes on for []"),
            ("one sweep more", Rule { sweeps: 49, ..Rule::FLOWN }, "a held solve isn't 96 sweeps"),
            ("the first cap, 21", Rule { rounds: 21, ..Rule::FLOWN }, "the stall takes [21] rounds"),
            ("no cap", Rule { rounds: 10_000, ..Rule::FLOWN }, "the stall ends in round ["),
        ] {
            let why = under(rule, as_promised).expect_err(what);
            println!("{what}: {why}");
            assert!(why.starts_with(caught), "{what}: {why}");
        }
    }

    /// GG6's made-up solve: real rows with every tire sliding fast on its limit, so that every disc
    /// bisects in every sweep, and a limit that no solve meets, so that it takes every round.
    #[test]
    #[ignore = "gate GG6, the made-up solve's time: by hand, in release, alone"]
    fn gg6_the_longest_solve_there_can_be() {
        let mut worst = 0.0f64;
        for (name, c, stop) in [
            ("without a stop", solves::passing(), None),
            ("with the nose wheel on its stop", solves::held(), solves::held().stop),
        ] {
            let velocity = [20.0, 6.0, 12.0, 21.0, 5.0, 13.0, 19.0, 7.0, 11.0, 0.5];
            let limits = [Limits { tire: 4.0, brake: 1.6 }; WHEELS];
            let rule = Rule { limit_mps: -1.0, ..Rule::FLOWN };
            let run = || under(rule, || solve_with_stop(&c.a, velocity, limits, stop, 1e6));
            WENT_ON.with(|w| w.borrow_mut().clear());
            DISCS.with(|d| d.set(Some([0; 2])));
            assert!(matches!(run(), Err(Failure::NotConverged { .. })));
            let [discs, bisected] = DISCS.with(|d| d.take()).unwrap();
            assert_eq!(WENT_ON.with(|w| w.take())[0].0, 8);
            let mut ms: Vec<f64> = (0..201)
                .map(|_| {
                    let start = std::time::Instant::now();
                    let _ = std::hint::black_box(run());
                    1e3 * start.elapsed().as_secs_f64()
                })
                .collect();
            ms.sort_by(f64::total_cmp);
            println!(
                "GG6, {name}: {bisected} of {discs} discs bisect; the median of 201 is {:.2} ms, the slowest \
                 {:.2} ms",
                ms[100], ms[200]
            );
            assert_eq!(discs, bisected, "every disc bisects");
            worst = worst.max(ms[100]);
        }
        assert!(worst < 8.3, "GG6 fails: {worst:.2} ms");
    }
}
