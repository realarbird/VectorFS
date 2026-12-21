//! The gates of ρ's speed U (m7-strip-r4-residual.md, "Fix (a)'s gates"). Test-only.
//!
//! U2's digest and U5's cost are one ignored test, run by hand in release before the fix and
//! after it, each output committed before it's read.
use super::cases::{gate_4, input as case_input};
use super::cost::{EVALUATIONS, cost, sets};
use super::evaluate::{Input, try_evaluate};
use super::fade::record_bits;
use super::gate_h::the_harness;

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
