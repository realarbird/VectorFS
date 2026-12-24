//! Step 3's reported runs (m7-strip-step3.md, "Reported, not gated"), on the trainer's profile
//! at 16, 8 and 8 with B as proposed, run once by hand in release:
//!
//! - the lag's pitch damping: the effective Cm_α̇ in a slow α ramp at 40 and 60 m/s, beside the
//!   textbook −2 a_t η V_H (l_t / c̄) dε/dα from the evaluator's own numbers;
//! - the tail in the slipstream against the legacy, at full power static and at 30 m/s, and the
//!   elevator's pitching moment per unit command from 0 to 20 m/s with and without thrust;
//! - the edge band's choice: the tail's mean s Δu and the elevator's moment at 0.1, 0.2 and
//!   0.4 m;
//! - the propwash's own loads at full power static, beside the legacy's;
//! - the cost, with thrust and in `Lagged` mode, `targets` timed separately.
//!
//! Moments are about the legacy's dry CG, coefficients over the legacy's q S c̄.
use std::hint::black_box;
use std::time::Instant;
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::{StripAerodynamicsDefinition, StripAerodynamicsState};
use vfs_core::math::{DEG, Vec3, cross, sub};

use super::cases::{at_counts, input as case_input};
use super::cost::{EVALUATIONS, sets};
use super::evaluate::{Commands, Downwash, Input, Output, Scratch, Settings, evaluate, evaluate_with};
use super::gate5::{H, as_memory};
use super::geometry::{Prepared, TAIL, prepare};
use super::lag::{advance, targets};
use super::legacy::Legacy;
use super::profile;
use crate::aircraft::trainer;

const DENSITY: f64 = 1.225;
const FULL_RPM: f64 = 2700.0;

fn prepared(d: &StripAerodynamicsDefinition) -> Prepared {
    let a = trainer();
    prepare(&at_counts(d, 16, 8, 8), a.wing_area, a.prop_diameter).expect("the profile prepares")
}

/// Level flight at `speed` and α, no rotation, with thrust and an elevator command.
fn level(speed: f64, alpha: f64, thrust: f64, elevator: f64) -> Input {
    Input {
        point: [0.0; 3],
        velocity: [speed * fdlibm::cos(alpha), 0.0, speed * fdlibm::sin(alpha)],
        rates: [0.0; 3],
        density: DENSITY,
        commands: Commands { elevator, ..Commands::default() },
        ground: None,
        thrust_n: thrust,
        gradient: None,
    }
}

/// The moment about `cg`.
fn about(out: &Output, cg: Vec3) -> Vec3 {
    sub(out.moment, cross(cg, out.force))
}

/// The mean aft-going speed of the half-tails' and the fin's onsets, from the last evaluation.
fn tail_speeds(s: &Scratch) -> [f64; 2] {
    let mean = |k: usize| {
        let r = &s.work[k].records;
        r.iter().map(|r| -r.onset[0]).sum::<f64>() / r.len() as f64
    };
    [mean(TAIL), mean(2)]
}

/// The tail's mean s Δu, from the last evaluation.
fn tail_wash(s: &Scratch) -> f64 {
    let n = s.share[TAIL].len();
    (0..n).map(|i| s.share[TAIL][i] * s.increment[TAIL][i]).sum::<f64>() / n as f64
}

/// The strips' pitching moment about `cg` per unit elevator command, ±0.1.
fn elevator_moment(p: &Prepared, input: &Input, cg: Vec3) -> f64 {
    let settings = Settings::bounded();
    let mut s = Scratch::new(p);
    let at = |e: f64, s: &mut Scratch| {
        let x = Input { commands: Commands { elevator: e, ..input.commands }, ..*input };
        about(&evaluate(p, &settings, &x, s), cg)[1]
    };
    (at(0.1, &mut s) - at(-0.1, &mut s)) / 0.2
}

/// The legacy's per unit elevator command, ±0.1.
fn legacy_elevator_moment(legacy: &Legacy, speed: f64, rpm: f64) -> f64 {
    let m = |e: f64| legacy.loads([speed, 0.0, 0.0], rpm, e).1[1];
    (m(0.1) - m(-0.1)) / 0.2
}

#[test]
#[ignore = "step 3's reported runs, once by hand in release"]
fn step_3_reported() {
    let (d, _) = profile::strip_profile();
    let p = prepared(&d);
    let legacy = Legacy::new();
    let cg = legacy.cg();
    let a = &legacy.a;
    let settings = Settings::bounded();
    let full = legacy.static_thrust();
    let radius = 0.5 * a.prop_diameter;
    let disk = std::f64::consts::PI * radius * radius;
    println!("The legacy's static thrust at {FULL_RPM} RPM: {full:.3} N; CG {cg:?}");

    // ---- The lag's pitch damping. ----
    println!("\n== The lag's pitch damping (thrust 0, α ramp at 2°/s from 0°, no pitch rate) ==");
    let rate = 2.0 * DEG;
    let tail_arm = {
        let lag = p.lag.as_ref().expect("the profile's lags");
        lag.tail_distance.iter().sum::<f64>() / lag.tail_distance.len() as f64
    };
    for speed in [40.0, 60.0] {
        let q_s_c = 0.5 * DENSITY * speed * speed * a.wing_area * a.chord;
        let mut s = Scratch::new(&p);
        let mut memory = as_memory(&targets(&p, &settings, &level(speed, 0.0, 0.0, 0.0), &mut s));
        for k in 1..=360 {
            let alpha = rate * (k as f64 * H);
            let x = level(speed, alpha, 0.0, 0.0);
            let t = targets(&p, &settings, &x, &mut s);
            memory = advance(&memory, &t, H);
            if k % 120 != 0 {
                continue;
            }
            // After the acceptance at α: Lagged at that memory against Instant.
            let lagged = about(&evaluate_with(&p, &settings, &x, Downwash::Lagged(&memory), &mut s), cg)[1];
            let instant = about(&evaluate(&p, &settings, &x, &mut s), cg)[1];
            let effective = (lagged - instant) / q_s_c / (rate * a.chord / (2.0 * speed));
            // The textbook's numbers from the evaluator: ∂Cm/∂w by the tail's memory ±0.01 m/s,
            // and dε/dα by the targets' mean at α ± 0.5°.
            let shifted = |dw: f64, s: &mut Scratch| {
                let m = StripAerodynamicsState {
                    tail_downwash_mps: t.tail.iter().map(|w| w + dw).collect(),
                    fin_sidewash_mps: t.fin.clone(),
                };
                about(&evaluate_with(&p, &settings, &x, Downwash::Lagged(&m), s), cg)[1] / q_s_c
            };
            let dcm_dw = (shifted(0.01, &mut s) - shifted(-0.01, &mut s)) / 0.02;
            let mean_w = |alpha: f64, s: &mut Scratch| {
                let t = targets(&p, &settings, &level(speed, alpha, 0.0, 0.0), s);
                t.tail.iter().sum::<f64>() / t.tail.len() as f64
            };
            let de_da =
                (mean_w(alpha + 0.5 * DEG, &mut s) - mean_w(alpha - 0.5 * DEG, &mut s)) / (speed * DEG);
            let textbook = -2.0 * speed * dcm_dw * (tail_arm / a.chord) * de_da;
            let tau = t.tail_tau.iter().sum::<f64>() / t.tail_tau.len() as f64;
            println!(
                "V {speed} m/s, α {:.1}°: Cm_α̇ effective {effective:+.4}, textbook {textbook:+.4} (∂Cm/∂w {dcm_dw:+.5} per m/s, dε/dα {de_da:.4}, l_t {tail_arm:.3} m, mean τ {tau:.4} s)",
                alpha / DEG
            );
        }
    }

    // ---- The tail in the slipstream, against the legacy. ----
    println!("\n== The tail in the slipstream (α 0, no rotation, full throttle at {FULL_RPM} RPM) ==");
    for speed in [0.0, 30.0] {
        let (_, _, thrust) = legacy.loads([speed, 0.0, 0.0], FULL_RPM, 0.0);
        let mut s = Scratch::new(&p);
        let out = evaluate(&p, &settings, &level(speed, 0.0, thrust, 0.0), &mut s);
        let [tail, fin] = tail_speeds(&s);
        let wash = fdlibm::sqrt(speed * speed + 2.0 * thrust.max(0.0) / (DENSITY * disk));
        let blended = speed + 0.42 * (wash - speed);
        println!(
            "V {speed} m/s, thrust {thrust:.1} N (v_i {:.3}, V₀ {:.1}): strips' mean axial speed, half-tails {tail:.3}, fin {fin:.3} m/s; the legacy's 0.42 blend {blended:.3} m/s (far wake {wash:.3})",
            out.induced, out.forward
        );
    }
    println!("The elevator's pitching moment per unit command, N·m (α 0):");
    for speed in [0.0, 5.0, 10.0, 15.0, 20.0] {
        let (_, _, thrust) = legacy.loads([speed, 0.0, 0.0], FULL_RPM, 0.0);
        let with = elevator_moment(&p, &level(speed, 0.0, thrust, 0.0), cg);
        let without = elevator_moment(&p, &level(speed, 0.0, 0.0, 0.0), cg);
        let (l_with, l_without) =
            (legacy_elevator_moment(&legacy, speed, FULL_RPM), legacy_elevator_moment(&legacy, speed, 0.0));
        println!(
            "V {speed:>4} m/s: strips {with:+10.2} with thrust ({thrust:.0} N), {without:+10.2} without; legacy {l_with:+10.2} with, {l_without:+10.2} without"
        );
    }

    // ---- The edge band. ----
    println!("\n== The edge band at full power static ==");
    for band in [0.1, 0.2, 0.4] {
        let mut e = d.clone();
        e.propwash.edge_band_m = band;
        let q = prepared(&e);
        let mut s = Scratch::new(&q);
        evaluate(&q, &settings, &level(0.0, 0.0, full, 0.0), &mut s);
        let wash = tail_wash(&s);
        let moment = elevator_moment(&q, &level(0.0, 0.0, full, 0.0), cg);
        println!(
            "band {band} m: the tail's mean s Δu {wash:.4} m/s; the elevator's moment {moment:+.3} N·m per unit command"
        );
    }

    // ---- The propwash's own loads at full power static. ----
    println!("\n== The propwash's own loads at full power static (at rest, α 0) ==");
    let mut s = Scratch::new(&p);
    let out = evaluate(&p, &settings, &level(0.0, 0.0, full, 0.0), &mut s);
    let m = about(&out, cg);
    println!(
        "strips: lift {:+.3} N (−Z), drag {:+.3} N (−X), side {:+.3} N; pitching moment {:+.3} N·m about the CG (at thrust 0 all are 0)",
        -out.force[2], -out.force[0], out.force[1], m[1]
    );
    let (f, lm, thrust) = legacy.loads([0.0; 3], FULL_RPM, 0.0);
    println!(
        "legacy: lift {:+.3} N, drag {:+.3} N, side {:+.3} N (its force less the thrust {thrust:.3} N); pitching moment {:+.3} N·m",
        -f[2],
        -(f[0] - thrust),
        f[1],
        lm[1]
    );

    // ---- The cost. ----
    println!("\n== The cost, B, 10^4 evaluations a set, µs (median, p99, largest) ==");
    for (name, cases) in sets() {
        let inputs: Vec<Input> =
            cases.iter().map(|c| Input { thrust_n: 1600.0, ..case_input(&p, c) }).collect();
        let step_2: Vec<Input> = cases.iter().map(|c| case_input(&p, c)).collect();
        let mut s = Scratch::new(&p);
        let memories: Vec<StripAerodynamicsState> =
            inputs.iter().map(|x| as_memory(&targets(&p, &settings, x, &mut s))).collect();
        let mut times: [Vec<f64>; 3] = Default::default();
        let mut done = 0;
        while done < EVALUATIONS {
            for (i, x) in inputs.iter().enumerate().take(EVALUATIONS - done) {
                let start = Instant::now();
                black_box(evaluate(&p, &settings, black_box(&step_2[i]), &mut s));
                times[0].push(start.elapsed().as_secs_f64() * 1e6);
                let start = Instant::now();
                black_box(evaluate_with(&p, &settings, black_box(x), Downwash::Lagged(&memories[i]), &mut s));
                times[1].push(start.elapsed().as_secs_f64() * 1e6);
                let start = Instant::now();
                black_box(targets(&p, &settings, black_box(x), &mut s));
                times[2].push(start.elapsed().as_secs_f64() * 1e6);
            }
            done += inputs.len().min(EVALUATIONS - done);
        }
        for (what, mut t) in
            ["Instant, thrust 0 (step 2's path)", "Lagged, thrust 1,600 N", "targets, thrust 1,600 N"]
                .into_iter()
                .zip(times)
        {
            t.sort_by(f64::total_cmp);
            let n = t.len();
            let p99 = t[((0.99 * n as f64).ceil() as usize).max(1) - 1];
            println!("{name}, {what}: {:.1}, {p99:.1}, {:.1} ({n})", t[n / 2], t[n - 1]);
        }
    }
}
