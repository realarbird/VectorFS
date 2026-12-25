//! Slice gate 2, the lifting line against theory, as m7-strip-profile.md freezes it ("Gate 2")
//! with its amendments (m7-strip-step2.md, approved on 1218ae1; committed in d90800b before
//! this code):
//! - the wings are strip sets, built as the reference script's `planar()` builds them;
//! - CL and CDi come from the strips' section forces, the total force perpendicular and
//!   parallel to the freestream over q S;
//! - it runs for B and for D (ω 0.2, K 83), and each must pass on its own.
use std::f64::consts::PI;
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::math::{DEG, Vec3, add, dot, scale, sub};

use super::evaluate::{Commands, Input, Scratch, Settings, evaluate};
use super::geometry::{Body, Prepared, Reference, Strip, System, WING};
use super::section::tests::thin_airfoil;
use super::solve::{Formulation, SolveReport};

const SPAN: f64 = 11.0;
const ALPHA: f64 = 1.0 * DEG;
const SPEED: f64 = 40.0;
const DENSITY: f64 = 1.225;
const COUNTS: [usize; 4] = [12, 16, 32, 64];

/// A planar wing of span 11 m, quarter chord on the y-axis, no dihedral, sweep or twist, with
/// `n_half` equal-span strips per half and the chord at each strip's mid-span: the reference's
/// `planar()`, its strips ordered from the left tip to the right tip, each bound segment +y.
fn planar(n_half: usize, chord_at: impl Fn(f64) -> f64) -> Prepared {
    let semi = SPAN / 2.0;
    let width = semi / n_half as f64;
    let mut strips = Vec::new();
    for side in [-1.0, 1.0] {
        let ks: Vec<usize> = if side < 0.0 { (0..n_half).rev().collect() } else { (0..n_half).collect() };
        for k in ks {
            let (y0, y1) = (k as f64 * width, (k + 1) as f64 * width);
            let (ya, yb) = if side < 0.0 { (-y1, -y0) } else { (y0, y1) };
            let (a, b): (Vec3, Vec3) = ([0.0, ya, 0.0], [0.0, yb, 0.0]);
            strips.push(Strip::new(
                a,
                b,
                scale(add(a, b), 0.5),
                sub(b, a),
                chord_at(0.5 * (y0 + y1)),
                0.0,
                0,
            ));
        }
    }
    let area: f64 = strips.iter().map(|s| s.chord * s.length).sum();
    let n = strips.len();
    let wing = System::new(strips, Vec::new(), false, None);
    let reference = Reference { area, span: SPAN, mac: area / SPAN, mean_point: [0.0; 3] };
    Prepared::new(
        [wing, System::empty(), System::empty()],
        vec![(WING, 0..n)],
        vec![thin_airfoil()],
        reference,
        Body::default(),
        1.0,
        None,
    )
}

/// CL_α = CL / α and k = π AR CDi / CL² at α 1°, β 0, no rotation, in free air, with
/// AR = b² / S of the strips evaluated; and the wing's solve report.
fn measure(p: &Prepared, settings: &Settings) -> (f64, f64, f64, SolveReport) {
    let input = Input {
        point: [0.0; 3],
        velocity: [SPEED * fdlibm::cos(ALPHA), 0.0, SPEED * fdlibm::sin(ALPHA)],
        rates: [0.0; 3],
        density: DENSITY,
        commands: Commands::default(),
        ground: None,
        thrust_n: 0.0,
        gradient: None,
    };
    let mut scratch = Scratch::new(p);
    let out = evaluate(p, settings, &input, &mut scratch);
    let qs = 0.5 * DENSITY * SPEED * SPEED * p.reference.area;
    let lift_axis = [fdlibm::sin(ALPHA), 0.0, -fdlibm::cos(ALPHA)];
    let stream = [-fdlibm::cos(ALPHA), 0.0, -fdlibm::sin(ALPHA)];
    let cl = dot(out.force, lift_axis) / qs;
    let cdi = dot(out.force, stream) / qs;
    let ar = SPAN * SPAN / p.reference.area;
    (cl / ALPHA, PI * ar * cdi / (cl * cl), ar, out.solves[WING])
}

/// Prandtl's lifting line for the untwisted rectangular wing by Glauert's series, computed
/// apart from the strip code: odd terms n = 1, 3, …, collocated at θ_k = k π / (2 terms),
/// k = 1 to `terms`, with a0 = 2π. Returns CL_α and 1/e.
fn glauert_rectangular(ar: f64, terms: usize) -> (f64, f64) {
    let mu = 2.0 * PI / (4.0 * ar);
    let ns: Vec<f64> = (0..terms).map(|k| (2 * k + 1) as f64).collect();
    let thetas: Vec<f64> = (1..=terms).map(|k| k as f64 * (PI / 2.0) / terms as f64).collect();
    let mut m: Vec<Vec<f64>> = thetas
        .iter()
        .map(|&th| {
            let mut row: Vec<f64> =
                ns.iter().map(|&n| fdlibm::sin(n * th) * (mu * n + fdlibm::sin(th))).collect();
            row.push(mu * fdlibm::sin(th));
            row
        })
        .collect();
    // Gaussian elimination with partial pivoting on the augmented rows.
    for k in 0..terms {
        let p = (k..terms).max_by(|&i, &j| m[i][k].abs().total_cmp(&m[j][k].abs())).unwrap();
        m.swap(k, p);
        let pivot = m[k].clone();
        for row in m.iter_mut().skip(k + 1) {
            let f = row[k] / pivot[k];
            for (x, &y) in row[k..].iter_mut().zip(&pivot[k..]) {
                *x -= f * y;
            }
        }
    }
    let mut a = vec![0.0; terms];
    for i in (0..terms).rev() {
        let s: f64 = (i + 1..terms).map(|j| m[i][j] * a[j]).sum();
        a[i] = (m[i][terms] - s) / m[i][i];
    }
    let inv_e = ns.iter().zip(&a).map(|(&n, &an)| n * (an / a[0]) * (an / a[0])).sum();
    (PI * ar * a[0], inv_e)
}

/// The gate's tolerances, (T16, T32, T∞), for CL_α and k.
struct Tolerances {
    lift: (f64, f64, f64),
    k: (f64, f64, f64),
}
const ELLIPTIC: Tolerances = Tolerances { lift: (0.015, 0.008, 0.002), k: (0.04, 0.02, 0.002) };
const RECTANGULAR: Tolerances = Tolerances { lift: (0.025, 0.013, 0.003), k: (0.05, 0.025, 0.003) };

/// The three pass legs on one quantity's errors at 12, 16, 32 and 64 per half.
fn legs(name: &str, err: [f64; 4], (t16, t32, tinf): (f64, f64, f64), failures: &mut Vec<String>) {
    let extrapolated = 2.0 * err[3] - err[2];
    println!(
        "  {name}: 12 {:+.3}%  16 {:+.3}%  32 {:+.3}%  64 {:+.3}%  extrapolated {:+.3}%",
        100.0 * err[0],
        100.0 * err[1],
        100.0 * err[2],
        100.0 * err[3],
        100.0 * extrapolated
    );
    if err[1].abs() > t16 {
        failures.push(format!("{name}: |err(16)| {:.4}% over T16 {}%", 100.0 * err[1].abs(), 100.0 * t16));
    }
    if err[2].abs() > t32 {
        failures.push(format!("{name}: |err(32)| {:.4}% over T32 {}%", 100.0 * err[2].abs(), 100.0 * t32));
    }
    if extrapolated.abs() > tinf {
        failures.push(format!(
            "{name}: extrapolated {:.4}% over T∞ {}%",
            100.0 * extrapolated.abs(),
            100.0 * tinf
        ));
    }
    if !(err[0].abs() > err[1].abs() && err[1].abs() > err[2].abs() && err[2].abs() > err[3].abs()) {
        failures.push(format!("{name}: |err| doesn't strictly fall from 12 to 64: {err:?}"));
    }
}

fn gate_2(label: &str, settings: Settings) {
    println!("== Gate 2, {label} ==");
    let mut failures = Vec::new();
    for ar in [4.0, 7.483, 10.0] {
        let c0 = 4.0 * SPAN / (PI * ar);
        let chord = |y: f64| c0 * fdlibm::sqrt((1.0 - (2.0 * y / SPAN) * (2.0 * y / SPAN)).max(0.0));
        let (mut lift, mut k) = ([0.0; 4], [0.0; 4]);
        println!("elliptic, A {ar}:");
        for (c, &n) in COUNTS.iter().enumerate() {
            let (cla, kk, ar_d, report) = measure(&planar(n, chord), &settings);
            lift[c] = cla / (2.0 * PI / (1.0 + 2.0 / ar_d)) - 1.0;
            k[c] = kk - 1.0;
            println!("  {n} per half: AR {ar_d:.5}, CL_α {cla:.6}/rad, k {kk:.6}; {report:?}");
        }
        legs(&format!("elliptic A {ar} CL_α"), lift, ELLIPTIC.lift, &mut failures);
        legs(&format!("elliptic A {ar} k"), k, ELLIPTIC.k, &mut failures);
    }
    for (ar, frozen) in [(6.0, (4.53042, 1.04829)), (7.483, (4.77014, 1.06270))] {
        let (cla_ref, k_ref) = glauert_rectangular(ar, 80);
        let (cla_160, k_160) = glauert_rectangular(ar, 160);
        println!(
            "rectangular, A {ar}: Glauert CL_α {cla_ref:.6}/rad, k {k_ref:.6} (160 terms {cla_160:.6}, {k_160:.6})"
        );
        // The test's own theory against the numbers the gate states.
        assert!((cla_ref - frozen.0).abs() <= 5e-6 && (k_ref - frozen.1).abs() <= 5e-6, "Glauert at A {ar}");
        let (mut lift, mut k) = ([0.0; 4], [0.0; 4]);
        for (c, &n) in COUNTS.iter().enumerate() {
            let (cla, kk, ar_d, report) = measure(&planar(n, |_| SPAN / ar), &settings);
            lift[c] = cla / cla_ref - 1.0;
            k[c] = kk / k_ref - 1.0;
            println!("  {n} per half: AR {ar_d:.5}, CL_α {cla:.6}/rad, k {kk:.6}; {report:?}");
        }
        legs(&format!("rectangular A {ar} CL_α"), lift, RECTANGULAR.lift, &mut failures);
        legs(&format!("rectangular A {ar} k"), k, RECTANGULAR.k, &mut failures);
    }
    assert!(failures.is_empty(), "gate 2, {label}:\n{}", failures.join("\n"));
}

/// B as proposed (m7-strip-b.md, section 5, B5): the pin moved from frozen B's settings, which
/// are pinned beside it.
#[test]
fn gate_2_the_lifting_line_against_theory_b() {
    let settings = Settings::bounded();
    assert_eq!(settings.formulation, Formulation::Checked { updates: 24, sweeps: 50, runs: 4 });
    assert!(settings.fin_own_floor);
    let frozen = Settings::frozen_bounded();
    assert_eq!(frozen.formulation, Formulation::Bounded { updates: 16 });
    assert!(!frozen.fin_own_floor);
    gate_2("B", settings);
}

#[test]
fn gate_2_the_lifting_line_against_theory_d() {
    let settings = Settings::damped(0.2);
    assert_eq!(settings.formulation, Formulation::Damped { omega: 0.2, iterations: 83 });
    gate_2("D at ω 0.2", settings);
}
