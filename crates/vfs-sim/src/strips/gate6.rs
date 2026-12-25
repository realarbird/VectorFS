//! Slice gate 6, trim and envelope (docs/design/m7-strip-step4.md, "Slice gate 6", with the
//! lead's answers 3 and 4 and findings 1 to 3). Written and committed before step 4's code, and
//! run once, in release.
//!
//! The grid comes from the definition's authored speeds and the legacy, not from any strip
//! result: two loadings, both gated; flaps 0 from 1.2 × `stall_clean` to 125 kt, flaps 10 and 30
//! from 1.2 × `stall_landing` to `flaps_max`, every 5 kt; level, but flaps 0 at 120 and 125 kt on a
//! −2° path. Below the gated range, and the level trims at 120 and 125 kt clean, are reported.
use vfs_core::math::DEG;

use super::flight::{Harness, trim_strips, trim_with};
use super::gate_h::{FULL_FUEL, KT, LIGHT_FUEL, condition, env, the_harness};
use super::solve::Status;
use crate::aircraft::trainer;
use crate::dynamics::derivatives;

/// `trim_aircraft`'s bounds on its seven unknowns, as the gate states them: α, the elevator,
/// throttle, aileron and rudder, β, and the RPM.
const LOWER: [f64; 7] = [-8.0 * DEG, -0.98, 0.001, -0.8, -0.8, -0.2, 700.0];
const UPPER: [f64; 7] = [20.0 * DEG, 0.98, 1.0, 0.8, 0.8, 0.2, 3300.0];

#[derive(Clone, Copy, Debug)]
struct Point {
    fuel: f64,
    /// The flaps' command: 0, 1/3 (10°) or 1 (30°).
    flaps: f64,
    kt: f64,
    path_deg: f64,
    gated: bool,
}

/// lo < x < hi, false for a NaN.
fn inside(x: f64, lo: f64, hi: f64) -> bool {
    lo < x && x < hi
}

/// lo <= x <= hi, false for a NaN.
fn within(x: f64, lo: f64, hi: f64) -> bool {
    lo <= x && x <= hi
}

/// `x` rounded up to a multiple of 5.
fn up_to_five(x: f64) -> f64 {
    (x / 5.0).ceil() * 5.0
}

fn grid() -> Vec<Point> {
    let a = trainer();
    let v = &a.v_speeds;
    let clean = up_to_five(1.2 * (v.stall_clean / KT));
    let landing = up_to_five(1.2 * (v.stall_landing / KT));
    let flaps_max = (v.flaps_max / KT).round();
    assert_eq!((clean, landing, flaps_max), (65.0, 60.0, 85.0), "the plan's ends, from the definition");
    let mut points = vec![];
    for fuel in [FULL_FUEL, LIGHT_FUEL] {
        for (flaps, low, high) in
            [(0.0, clean, 125.0), (1.0 / 3.0, landing, flaps_max), (1.0, landing, flaps_max)]
        {
            let mut kt = 50.0;
            while kt <= high {
                let gated = kt >= low;
                let descending = flaps == 0.0 && kt >= 120.0;
                points.push(Point { fuel, flaps, kt, path_deg: if descending { -2.0 } else { 0.0 }, gated });
                if descending {
                    points.push(Point { fuel, flaps, kt, path_deg: 0.0, gated: false });
                }
                kt += 5.0;
            }
        }
    }
    points
}

#[test]
#[ignore = "slice gate 6: 50 gated trims and 18 reported, each of the strips and the legacy; run once, in release"]
fn slice_gate_6_the_strips_trim_across_the_envelope() {
    gate_6_on(&the_harness());
}

/// The legacy beside it is always the trainer's, whatever `h` is.
pub(super) fn gate_6_on(h: &Harness) {
    let a = trainer();
    let env = env();
    let mut scratch = h.scratch();
    let points = grid();
    assert_eq!(points.iter().filter(|p| p.gated).count(), 50, "25 gated trims a loading");
    let mut failures = vec![];
    println!(
        "fuel kg | flaps° | kt | path° | gated | model | α° | elevator | throttle | aileron | rudder | β° | rpm | \
         residual | iterations | result"
    );
    for p in &points {
        let ic = condition(p.kt, p.fuel, p.path_deg);
        let head = format!("{} | {:.0} | {} | {} | {}", p.fuel, p.flaps * 30.0, p.kt, p.path_deg, p.gated);
        let legacy = trim_with(&a, &env, &ic, p.flaps, |s, c, e| derivatives(s, c, e, &a));
        match &legacy {
            Ok(t) => println!(
                "{head} | legacy | {:.4} | {:.5} | {:.5} | {:.5} | {:.5} | {:.4} | {:.1} | {:.3e} | {} | trimmed",
                t.x[0] / DEG,
                t.x[1],
                t.x[2],
                t.x[3],
                t.x[4],
                t.x[5] / DEG,
                t.x[6],
                t.residual,
                t.iterations
            ),
            Err(e) => println!("{head} | legacy | | | | | | | | | | failed: {e}"),
        }
        let strips = trim_strips(h, &env, &ic, p.flaps, &mut scratch);
        let mut why = vec![];
        match &strips {
            Ok((flight, controls, t)) => {
                for i in 0..7 {
                    if !inside(t.x[i], LOWER[i], UPPER[i]) {
                        why.push(format!("unknown {i} at or past its bound: {}", t.x[i]));
                    }
                }
                if !within(t.residual, 0.0, 1e-3) {
                    why.push(format!("residual {}", t.residual));
                }
                if !within(controls.elevator, -0.98, 0.98) {
                    why.push(format!("elevator {}", controls.elevator));
                }
                if !(inside(controls.throttle, 0.001, f64::INFINITY) && within(controls.throttle, 0.0, 1.0)) {
                    why.push(format!("throttle {}", controls.throttle));
                }
                if !(within(controls.aileron, -0.8, 0.8) && within(controls.rudder, -0.8, 0.8)) {
                    why.push(format!("aileron {} rudder {}", controls.aileron, controls.rudder));
                }
                match h.evaluate(&env, &flight.state, controls, &flight.memory, &mut scratch) {
                    Ok(out) => {
                        for (k, r) in out.solves.iter().enumerate() {
                            if r.status != Status::Settled {
                                why.push(format!("solve {k} ends {:?}", r.status));
                            }
                        }
                    }
                    Err(e) => why.push(format!("the trimmed state doesn't evaluate: {e:?}")),
                }
                println!(
                    "{head} | strips | {:.4} | {:.5} | {:.5} | {:.5} | {:.5} | {:.4} | {:.1} | {:.3e} | {} | {}",
                    t.x[0] / DEG,
                    t.x[1],
                    t.x[2],
                    t.x[3],
                    t.x[4],
                    t.x[5] / DEG,
                    t.x[6],
                    t.residual,
                    t.iterations,
                    if why.is_empty() { "passes".to_owned() } else { why.join("; ") }
                );
            }
            Err(e) => {
                why.push(format!("no trim: {e:?}"));
                println!("{head} | strips | | | | | | | | | | failed: {e:?}");
            }
        }
        if p.gated && !why.is_empty() {
            failures.push(format!("{head}: {}", why.join("; ")));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
