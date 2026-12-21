//! The ground harness's R4 (m7-calibration-ground-harness.md): why the wing's solve fails on its
//! residual at the handbook start, at rest with the propeller turning. An exploration, not a
//! gate: test-only, ignored, run once by hand in release, its output committed before it's read.
//! It changes nothing in the evaluator. Its design and predictions are in
//! docs/design/m7-strip-r4-residual.md.
//!
//! Run 49 is before the fix. The suspect was ρ's denominator, ½ U c. U was the datum's air speed, or the fastest strip's onset
//! when that speed is exactly 0 (evaluate.rs, `wing_stage`). At rest with the propeller turning, a
//! speed of rounding size isn't 0, and it divides a circulation the propwash sets.
use std::sync::Arc;

use vfs_core::geodesy::EARTH_RATE;
use vfs_core::math::{DEG, cross, norm, qnormalize, scale, sub, unrotate};
use vfs_core::types::{EnvironmentSnapshot, SimulationState, neutral_controls};

use super::evaluate::{Input, Scratch, Settings, try_evaluate};
use super::flight::Harness;
use super::gate_h::{condition, env, the_harness};
use super::solve::{B_UPDATES_MAX, Formulation};
use crate::aerodynamics::evaluate_forces_without_airframe;
use crate::terrain::AnalyticTerrain;
use crate::trim::create_state;

pub(super) const RPM: f64 = 700.0;
/// The CG's height at rest, m, about R4's (1.339) and check 7's (1.320).
const HEIGHT: f64 = 1.33;

/// Sea level, with the ground at 0 in place of gate H's −10,000 m.
pub(super) fn at_the_ground() -> EnvironmentSnapshot {
    let c = condition(0.0, 0.0, 0.0);
    EnvironmentSnapshot { terrain: Arc::new(AnalyticTerrain::new(c.lat, c.lon, 0.0)), ..env() }
}

/// At rest, `HEIGHT` above the ground, at `pitch` and `heading`, rad.
pub(super) fn parked(
    h: &Harness,
    env: &EnvironmentSnapshot,
    pitch: f64,
    heading: f64,
    rpm: f64,
) -> SimulationState {
    let mut p = condition(0.0, 72.0, 0.0);
    (p.altitude_msl, p.heading) = (HEIGHT, heading);
    let mut s = create_state(&h.a, env, &p, pitch).expect("the parked state");
    s.rpm = rpm;
    s
}

/// The strips' input as `Harness::targets` makes it: the attitude normalized first.
pub(super) fn input(h: &Harness, env: &EnvironmentSnapshot, s: &SimulationState) -> Input {
    let s = SimulationState { attitude: qnormalize(s.attitude).expect("an attitude"), ..s.clone() };
    let c = neutral_controls();
    let f = evaluate_forces_without_airframe(&s, &c, env, &h.a).expect("the legacy evaluates");
    h.input(env, &s, &c, &f)
}

struct Row {
    /// The datum's air speed: U, unless it's exactly 0.
    datum: f64,
    /// The fastest strip's onset, the propwash and the wake included.
    fastest: f64,
    /// Whether B as admitted passes, or why it fails.
    admitted: String,
    /// The largest ρ of the three solves, reported and not failed, and the same residual over
    /// the fastest onset in place of U.
    rho: f64,
    rho_fastest: f64,
    force: [f64; 3],
}

/// Both evaluations at `i`: as admitted, and with B's updates reporting ρ instead of failing on
/// it (`Formulation::Bounded`, the same updates and settings but no fallback and no check).
fn row(h: &Harness, i: &Input, scratch: &mut Scratch) -> Row {
    let admitted = match try_evaluate(&h.p, &h.settings, i, scratch) {
        Ok(_) => "converges".to_owned(),
        Err(e) => format!("{e}"),
    };
    let reports = Settings {
        formulation: Formulation::Bounded { updates: B_UPDATES_MAX as u32 },
        ..Settings::bounded()
    };
    let out = try_evaluate(&h.p, &reports, i, scratch).expect("frozen B never fails");
    let datum = norm(sub(i.velocity, cross(i.rates, i.point)));
    let fastest = scratch.work.iter().flat_map(|w| &w.onset).map(|v| norm(*v)).fold(0.0, f64::max);
    let rho = out.solves.iter().map(|r| r.residual).fold(0.0, f64::max);
    let u = if datum == 0.0 { fastest } else { datum };
    Row { datum, fastest, admitted, rho, rho_fastest: rho * u / fastest, force: out.force }
}

const HEADER: &str = "datum m/s   fastest m/s   ρ           ρ over fastest   force N                               as admitted";

fn line(r: &Row) -> String {
    format!(
        "{:<11.3e} {:<13.4} {:<11.3e} {:<16.3e} [{:+.6}, {:+.6}, {:+.6}]  {}",
        r.datum, r.fastest, r.rho, r.rho_fastest, r.force[0], r.force[1], r.force[2], r.admitted
    )
}

#[test]
#[ignore = "an exploration (m7-strip-r4-residual.md): run once by hand, in release, its output committed before it's read"]
fn explore_r4_the_residual_at_rest() {
    let h = the_harness();
    let env = at_the_ground();
    let mut scratch = h.scratch();

    println!("1. One parked input, level, at {RPM} rpm: only the datum's forward speed set, the rates 0");
    println!("{HEADER}");
    let base = Input { rates: [0.0; 3], ..input(&h, &env, &parked(&h, &env, 0.0, 0.0, RPM)) };
    println!("   (thrust {:.1} N, ground {:?})", base.thrust_n, base.ground);
    for u in std::iter::once(0.0).chain((-21..=1).map(|e| 10f64.powi(e))) {
        println!("{}", line(&row(&h, &Input { velocity: [u, 0.0, 0.0], ..base }, &mut scratch)));
    }

    println!("\n2. The same at 0 rpm");
    println!("{HEADER}");
    let still = Input { rates: [0.0; 3], ..input(&h, &env, &parked(&h, &env, 0.0, 0.0, 0.0)) };
    println!("   (thrust {:.1} N)", still.thrust_n);
    for u in [0.0, 1e-20, 1e-15, 1e-12, 1e-9, 1e-6, 1e-3] {
        println!("{}", line(&row(&h, &Input { velocity: [u, 0.0, 0.0], ..still }, &mut scratch)));
    }

    println!("\n3. Parked states as `create_state` makes them, at {RPM} rpm: pitch by heading");
    println!("pitch° heading° |rates| rad/s  attitude moved by its normalization  {HEADER}");
    let (mut table, mut worst) = ([[0u32; 2]; 2], [0.0f64; 2]);
    for pitch in [0.0, 1.0, 2.0, 3.0, 4.0, 4.504906863607022, 5.0, 6.0] {
        for heading in [0.0, 45.0, 90.0, 144.0, 200.0, 270.0, 333.0] {
            let s = parked(&h, &env, pitch * DEG, heading * DEG, RPM);
            let moved = qnormalize(s.attitude).unwrap() != s.attitude;
            let i = input(&h, &env, &s);
            let r = row(&h, &i, &mut scratch);
            let failed = r.admitted != "converges";
            table[usize::from(r.datum != 0.0)][usize::from(failed)] += 1;
            worst = [worst[0].max(r.rho), worst[1].max(r.rho_fastest)];
            println!("{pitch:<6.2} {heading:<8} {:<14.3e} {moved:<5} {}", norm(i.rates), line(&r));
            // The same input with the rounding's motion taken out.
            let rest = row(&h, &Input { velocity: [0.0; 3], rates: [0.0; 3], ..i }, &mut scratch);
            if failed {
                println!("       the same with the motion exactly 0: {}", line(&rest));
            }
        }
    }
    println!("datum speed exactly 0: {} converge, {} fail", table[0][0], table[0][1]);
    println!("datum speed not 0:     {} converge, {} fail", table[1][0], table[1][1]);
    println!("the largest ρ {:.3e}; the largest over the fastest onset {:.3e}", worst[0], worst[1]);

    println!("\n4. The rates left by the attitude's normalization, at R4's pitch and heading 0");
    let s = parked(&h, &env, 4.504906863607022 * DEG, 0.0, RPM);
    println!("as stored:  {:?}", sub(s.omega, unrotate(s.attitude, EARTH_RATE)));
    println!("normalized: {:?}", sub(s.omega, unrotate(qnormalize(s.attitude).unwrap(), EARTH_RATE)));
    println!("against ε |Ω|: {:?}", scale(EARTH_RATE, f64::EPSILON));
}
