//! Step 4's reported runs (docs/design/m7-strip-step4.md, "Reported, not gated"): the harness's
//! tick cost, and hands-off flights' phugoid and short period against the legacy's. Not gated.
//! Written and committed before they run, and run once, in release.
//!
//! The hands-off flights start from each model's own trim, at full fuel: 90 kt clean, and 80 kt
//! at flaps 10 and 30. A trim alone excites nothing, so both models get the same disturbance:
//! the body pitch rate raised by 0.05 rad/s and the velocity by 5%. The controls are then held
//! at the trim's for 60 s.
use std::time::Instant;

use vfs_core::geodesy::{from_ecef, ned_quaternion};
use vfs_core::math::{DEG, add, euler, qconj, qmul, scale};
use vfs_core::types::SimulationState;

use super::flight::{Flight, timing_strips, trim_strips, trim_with};
use super::gate_h::{FULL_FUEL, condition, env, the_harness};
use crate::aircraft::trainer;
use crate::dynamics::{PHYSICS_DT, advance, derivatives};

/// The roll, pitch and heading, rad, in the local NED frame.
pub(super) fn attitude(s: &SimulationState) -> [f64; 3] {
    let g = from_ecef(s.position);
    euler(qmul(qconj(ned_quaternion(g.lat, g.lon).expect("the NED frame")), s.attitude))
}

fn pitch(s: &SimulationState) -> f64 {
    attitude(s)[1]
}

/// The body pitch rate less the earth's share is near enough q for a report: the earth's rate
/// is 7.3 × 10⁻⁵ rad/s.
fn body_q(s: &SimulationState) -> f64 {
    s.omega[1]
}

/// The median and p99 of `v`.
fn percentiles(v: &mut [f64]) -> (f64, f64) {
    v.sort_by(f64::total_cmp);
    (v[v.len() / 2], v[(v.len() * 99) / 100])
}

#[test]
#[ignore = "step 4's reported run: the harness's tick cost; run once, in release"]
fn report_4_the_harness_s_tick_cost() {
    let h = the_harness();
    let env = env();
    for (name, flaps, kt) in [("cruise, 90 kt", 0.0, 90.0), ("flaps 30, 80 kt", 1.0, 80.0)] {
        let mut scratch = h.scratch();
        let (mut f, c, _) = trim_strips(&h, &env, &condition(kt, FULL_FUEL, 0.0), flaps, &mut scratch)
            .expect("the strips trim");
        for _ in 0..120 {
            f = h.tick(&env, &f, &c, &mut scratch, PHYSICS_DT).expect("a tick");
        }
        let (mut total, mut strips, mut share) = (vec![], vec![], vec![]);
        for _ in 0..1200 {
            let start = Instant::now();
            let (next, spent) = timing_strips(|| h.tick(&env, &f, &c, &mut scratch, PHYSICS_DT));
            let all = start.elapsed();
            f = next.expect("a tick");
            total.push(all.as_secs_f64() * 1e6);
            strips.push(spent.as_secs_f64() * 1e6);
            share.push(spent.as_secs_f64() / all.as_secs_f64());
        }
        let (t50, t99) = percentiles(&mut total);
        let (s50, s99) = percentiles(&mut strips);
        let (r50, r99) = percentiles(&mut share);
        println!(
            "{name}: 1,200 ticks after 120 to warm up. A tick {t50:.1} µs median, {t99:.1} µs p99; the \
             strips' calls {s50:.1} and {s99:.1} µs; their share {:.1}% and {:.1}%",
            r50 * 100.0,
            r99 * 100.0
        );
    }
}

/// The local extrema of `v` against `t` within `[from, to]`: (time, value, a maximum).
fn extrema(t: &[f64], v: &[f64], from: f64, to: f64) -> Vec<(f64, f64, bool)> {
    let mut out = vec![];
    for i in 1..v.len().saturating_sub(1) {
        if t[i] < from || t[i] > to {
            continue;
        }
        if v[i] > v[i - 1] && v[i] >= v[i + 1] {
            out.push((t[i], v[i], true));
        } else if v[i] < v[i - 1] && v[i] <= v[i + 1] {
            out.push((t[i], v[i], false));
        }
    }
    out
}

/// From alternating extrema: the period, twice the mean spacing, and ζ from the mean of the
/// successive half-cycle amplitude ratios, δ = ln(Hₖ / Hₖ₊₁), ζ = δ / √(π² + δ²).
fn period_and_damping(e: &[(f64, f64, bool)]) -> (Option<f64>, Option<f64>) {
    if e.len() < 2 {
        return (None, None);
    }
    let spacing: Vec<f64> = e.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let period = 2.0 * spacing.iter().sum::<f64>() / spacing.len() as f64;
    let halves: Vec<f64> = e.windows(2).map(|w| (w[1].1 - w[0].1).abs()).collect();
    if halves.len() < 2 {
        return (Some(period), None);
    }
    let deltas: Vec<f64> = halves.windows(2).map(|w| (w[0] / w[1]).ln()).collect();
    let delta = deltas.iter().sum::<f64>() / deltas.len() as f64;
    (Some(period), Some(delta / (std::f64::consts::PI * std::f64::consts::PI + delta * delta).sqrt()))
}

fn describe(name: &str, t: &[f64], theta: &[f64], q: &[f64], ended: &str) {
    let phugoid = extrema(t, theta, 2.0, 60.0);
    let short = extrema(t, q, 0.0, 3.0);
    let (pp, pz) = period_and_damping(&phugoid);
    let (sp, sz) = period_and_damping(&short);
    let list = |e: &[(f64, f64, bool)], unit: f64| -> String {
        e.iter()
            .map(|(t, v, max)| format!("{}{:.2} s {:.3}", if *max { "max " } else { "min " }, t, v / unit))
            .collect::<Vec<_>>()
            .join(", ")
    };
    println!("{name}: {ended}");
    println!("  θ extrema from 2 s, degrees: {}", list(&phugoid, DEG));
    println!("  phugoid: period {pp:.2?} s, ζ {pz:.3?}");
    println!("  q extrema to 3 s, degrees/s: {}", list(&short, DEG));
    println!("  short period: period {sp:.3?} s, ζ {sz:.3?}");
}

/// The disturbance both models get from their trims.
pub(crate) fn disturbed(s: &SimulationState) -> SimulationState {
    let mut s = s.clone();
    s.omega = add(s.omega, [0.0, 0.05, 0.0]);
    s.velocity = scale(s.velocity, 1.05);
    s
}

#[test]
#[ignore = "step 4's reported run: hands-off flights of both models; run once, in release"]
fn report_4_hands_off_phugoid_and_short_period() {
    let a = trainer();
    let h = the_harness();
    let env = env();
    for (name, flaps, kt) in
        [("flaps 0, 90 kt", 0.0, 90.0), ("flaps 10, 80 kt", 1.0 / 3.0, 80.0), ("flaps 30, 80 kt", 1.0, 80.0)]
    {
        let ic = condition(kt, FULL_FUEL, 0.0);
        let ticks = (60.0 / PHYSICS_DT).round() as usize;

        // The strips.
        let mut scratch = h.scratch();
        match trim_strips(&h, &env, &ic, flaps, &mut scratch) {
            Ok((trim, c, _)) => {
                let mut f = Flight { state: disturbed(&trim.state), memory: trim.memory.clone() };
                let (mut t, mut theta, mut q) = (vec![0.0], vec![pitch(&f.state)], vec![body_q(&f.state)]);
                let mut ended = "flew 60 s".to_owned();
                for k in 0..ticks {
                    match h.tick(&env, &f, &c, &mut scratch, PHYSICS_DT) {
                        Ok(next) => f = next,
                        Err(e) => {
                            ended = format!("stopped at tick {k}: {e}");
                            break;
                        }
                    }
                    t.push(f.state.time);
                    theta.push(pitch(&f.state));
                    q.push(body_q(&f.state));
                }
                describe(&format!("{name}, the strips"), &t, &theta, &q, &ended);
            }
            Err(e) => println!("{name}, the strips: no trim: {e}"),
        }

        // The legacy, from its own trim with the flaps an input (finding 3).
        match trim_with(&a, &env, &ic, flaps, |s, c, e| derivatives(s, c, e, &a)) {
            Ok(trim) => {
                let c = trim.controls;
                let mut s = disturbed(&trim.state);
                let (mut t, mut theta, mut q) = (vec![0.0], vec![pitch(&s)], vec![body_q(&s)]);
                let mut ended = "flew 60 s".to_owned();
                for k in 0..ticks {
                    match advance(&s, &c, &env, &a, PHYSICS_DT) {
                        Ok(next) => s = next,
                        Err(e) => {
                            ended = format!("stopped at tick {k}: {e}");
                            break;
                        }
                    }
                    t.push(s.time);
                    theta.push(pitch(&s));
                    q.push(body_q(&s));
                }
                describe(&format!("{name}, the legacy"), &t, &theta, &q, &ended);
            }
            Err(e) => println!("{name}, the legacy: no trim: {e}"),
        }
    }
}
