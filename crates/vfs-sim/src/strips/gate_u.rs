//! The gates of ρ's speed U (m7-strip-r4-residual.md, "Fix (a)'s gates"). Test-only.
//!
//! U2's digest and U5's cost are one ignored test, run by hand in release before the fix and
//! after it, each output committed before it's read.
use super::cases::{gate_4, input as case_input};
use super::cost::{EVALUATIONS, cost, sets};
use super::evaluate::{Input, Settings, try_evaluate};
use super::explore_r4::{RPM, at_the_ground, input as parked_input, parked};
use super::fade::record_bits;
use super::flight::Harness;
use super::gate_h::the_harness;
use super::geometry::TAIL;
use super::solve::{B_RESIDUAL, Formulation, Status};
use vfs_core::math::{DEG, cross, norm, sub};

/// FNV-1a over the words' bytes.
fn fnv(hash: &mut u64, words: &[u64]) {
    for b in words.iter().flat_map(|w| w.to_le_bytes()) {
        *hash = (*hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
}

/// Gate 4's speed is 40 m/s; a slower case scales its velocity and its rates with it, so its
/// angles and its p̂, q̂ and r̂ stay.
fn at_speed(i: Input, v: f64) -> Input {
    let f = v / super::cases::SPEED;
    Input { velocity: i.velocity.map(|x| x * f), rates: i.rates.map(|x| x * f), ..i }
}

#[test]
#[ignore = "U2's digest and U5's cost (m7-strip-r4-residual.md): run by hand, in release, before the fix and after it"]
fn u2_the_digest_and_u5_the_cost() {
    let h = the_harness();
    let mut scratch = h.scratch();
    let (mut all, mut evaluations) = (0xcbf2_9ce4_8422_2325u64, 0);
    for v in [40.0, 20.0, 5.0, 1.0] {
        for thrust_n in [0.0, 500.0, 1500.0] {
            let (mut hash, mut failed) = (0xcbf2_9ce4_8422_2325u64, vec![]);
            for case in gate_4() {
                let i = Input { thrust_n, ..at_speed(case_input(&h.p, &case), v) };
                match try_evaluate(&h.p, &h.settings, &i, &mut scratch) {
                    Ok(out) => fnv(&mut hash, &record_bits(&out, &scratch)),
                    Err(e) => {
                        fnv(&mut hash, &[u64::MAX]);
                        failed.push(format!("{}: {e}", case.name));
                    }
                }
                evaluations += 1;
            }
            fnv(&mut all, &[hash]);
            println!("U2 {v:>4} m/s, {thrust_n:>6} N: {hash:016x}, {} fail {failed:?}", failed.len());
        }
    }
    println!("U2 over {evaluations} evaluations: {all:016x}");
    // Three passes: the spread between them says what a difference between two runs is worth.
    for pass in 1..=3 {
        for (name, cases) in sets() {
            let inputs: Vec<Input> =
                cases.iter().map(|c| Input { thrust_n: 1500.0, ..case_input(&h.p, c) }).collect();
            let c = cost(&h.p, &h.settings, &inputs, EVALUATIONS);
            println!("U5 pass {pass}, {name}: median {:.2} µs, p99 {:.2} µs", c.time_us[0], c.time_us[1]);
        }
    }
}

/// U1: B as admitted converges at rest with the propeller turning, at any datum speed from 0 up,
/// with ρ at rounding size.
#[test]
fn u1_the_solves_converge_at_rest_with_the_propeller_turning() {
    u1_on(&the_harness());
}

pub(super) fn u1_on(h: &Harness) {
    let env = at_the_ground();
    let mut scratch = h.scratch();
    let mut failures = vec![];
    let mut check = |what: String, i: &Input| match try_evaluate(&h.p, &h.settings, i, &mut scratch) {
        Ok(out) => {
            for (k, r) in out.solves.iter().enumerate() {
                if r.residual.is_nan() || r.residual > 1e-12 {
                    failures.push(format!("{what}: system {k}'s ρ is {:e}", r.residual));
                }
            }
        }
        Err(e) => failures.push(format!("{what}: {e}")),
    };
    let base = Input { rates: [0.0; 3], ..parked_input(h, &env, &parked(h, &env, 0.0, 0.0, RPM)) };
    assert!(base.thrust_n > 0.0, "the propeller pulls");
    for u in std::iter::once(0.0).chain((-21..=1).map(|e| 10f64.powi(e))) {
        check(format!("{u:e} m/s"), &Input { velocity: [u, 0.0, 0.0], ..base });
    }
    let mut rounding = 0;
    for pitch in [0.0, 1.0, 2.0, 3.0, 4.0, 4.504906863607022, 5.0, 6.0] {
        for heading in [0.0, 45.0, 90.0, 144.0, 200.0, 270.0, 333.0] {
            let i = parked_input(h, &env, &parked(h, &env, pitch * DEG, heading * DEG, RPM));
            rounding += u32::from(norm(sub(i.velocity, cross(i.rates, i.point))) != 0.0);
            check(format!("pitch {pitch}°, heading {heading}°"), &i);
        }
    }
    // The states still hold what the fix is for: a datum speed of rounding size.
    assert!(rounding > 0, "no parked state has a datum speed other than 0");
    assert!(failures.is_empty(), "{failures:#?}");
}

/// U3: a solve that hasn't settled still shows it at a rounding-size datum speed: the tail's cycle
/// at 15° of pitch, with B's updates and without the fallback that settles it. It was at 6° until the
/// stabilizer moved from −1.5° to −3.5° (m7-strip-profile-revision.md), and the cycles that are over
/// the limit from 5.5° up to 14.1° up.
#[test]
fn u3_an_unsettled_solve_at_rest_is_still_over_the_limit() {
    let h = the_harness();
    let env = at_the_ground();
    let i = parked_input(&h, &env, &parked(&h, &env, 15.0 * DEG, 45.0 * DEG, RPM));
    let u = norm(sub(i.velocity, cross(i.rates, i.point)));
    assert!(u > 0.0 && u < 1e-15, "a datum speed of rounding size: {u:e}");
    let no_fallback = Settings { formulation: Formulation::Bounded { updates: 24 }, ..Settings::bounded() };
    let tail = try_evaluate(&h.p, &no_fallback, &i, &mut h.scratch()).expect("it reports").solves[TAIL];
    assert_eq!(tail.status, Status::Cycle);
    assert!(tail.residual > B_RESIDUAL, "ρ is {:e}", tail.residual);
    assert!(tail.residual < 1.0, "and it's a residual, not a ratio of roundings: {:e}", tail.residual);
}
