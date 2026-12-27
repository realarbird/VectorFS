//! The stall and spin diagnosis, D1 to D7 (docs/design/m7-stall-spin-diagnosis.md, part 1).
//! Test-only and reported only: nothing is gated on them, and every copy lives here. Each is run
//! once by hand, in release, after its review, its output committed before it's read.
//!
//! What the note leaves open, fixed here before the first run:
//! - **The static sweeps (D1 to D3)** have the elevator, the aileron and the rudder at 0 and the
//!   propeller at its windmilling RPM. The lag's memory is its settled value at the same α with
//!   no roll rate and no aileron, and it's held there.
//! - **D1's two real drops** are swept over the same α, since the flights' own isn't known. The
//!   memory settles with their sideslip, aileron and turn. Their reading takes it held.
//! - **D1's worst α** is where C_l per p b/2V is greatest at ±0.01 with the memory held.
//! - **D3's lost damping** is a strip's share of C_l per p b/2V at that α, less its share at 8°.
//! - **D4 sets the bank** by turning the airplane and its velocity together, so α, β, the
//!   airspeed, q and r stay as flown. The path tilts with it. Both travels start from the same
//!   state, flown at 16°10'.
//! - **D4's flip bank** is between two of its banks. It's under 2° if the rudder loses at 2° or
//!   at any smaller bank against it.
use std::io::Write;

use vfs_core::flight_model::{LiftingSurfaceKind, StripAerodynamicsState, StripControl};
use vfs_core::geodesy::{EARTH_RATE, from_ecef, ned_quaternion};
use vfs_core::math::{
    DEG, Vec3, add, cross, euler, mat_vec, q_euler, qconj, qmul, qnormalize, rotate, unrotate,
};
use vfs_core::types::{Controls, EnvironmentSnapshot, SimulationState};

use super::evaluate::{Downwash, Scratch};
use super::explore7::{StripsRead, qs, sides_read, strips_read, with_air, with_rates};
use super::flight::{Flight, FlightError, Harness, trim_strips};
use super::gate_h::{FULL_FUEL, KT, LIGHT_FUEL, condition, env, the_harness};
use super::gate7::{Model, Sample, flights};
use super::gate7r1::{Engine, T_E, ramps, t_r};
use super::geometry::{FIN, TAIL, WING};
use super::revision2::{harness, without_them};
use super::spin_entries::{self, ENTRIES, Pair, Phase, State, the_copy};
use crate::aerodynamics::evaluate_forces_without_airframe;
use crate::dynamics::PHYSICS_DT;
use crate::trim::InitialCondition;

// The static sweeps.
const EAS_KT: f64 = 50.0;
const P_HATS: [f64; 3] = [0.01, 0.03, 0.06];
const AILERONS: [f64; 3] = [0.1, 0.5, 1.0];
/// The 172S's ailerons go up 20° and down 15°; the model's go 20° each way.
const DOWN_TO_UP: f64 = 15.0 / 20.0;

/// α from 8 to 26° by 0.5°, degrees.
fn alphas() -> impl Iterator<Item = f64> {
    (0..=36).map(|i| 8.0 + 0.5 * f64::from(i))
}

/// Gate 7's two loadings and the F 172N's copy: a name, the harness and the fuel.
fn loadings() -> Vec<(&'static str, Harness, f64)> {
    let (copy, _) = the_copy(&the_harness()).expect("the copy builds");
    vec![
        ("gate 7's full", the_harness(), FULL_FUEL),
        ("gate 7's light", the_harness(), LIGHT_FUEL),
        ("the F 172N's copy", copy, spin_entries::FUEL_KG),
    ]
}

/// One static condition: the state with no added roll, its commands and its settled memory.
pub(super) struct Still {
    pub(super) s: SimulationState,
    pub(super) c: Controls,
    pub(super) memory: StripAerodynamicsState,
    tas: f64,
    rates: Vec3,
}

/// What a sweep holds while α moves. Angles in rad, a positive β from the right.
#[derive(Clone, Copy)]
pub(super) struct Air {
    pub(super) eas_kt: f64,
    pub(super) altitude_ft: f64,
    pub(super) throttle: f64,
    pub(super) beta: f64,
    /// The command: positive rolls right.
    pub(super) aileron: f64,
    /// The body rates with no added roll.
    pub(super) rates: Vec3,
}

/// The diagnosis's own sweeps: wings level, β 0, idle, the surfaces at 0, at EAS_KT.
pub(super) const STEADY: Air =
    Air { eas_kt: EAS_KT, altitude_ft: 0.0, throttle: 0.0, beta: 0.0, aileron: 0.0, rates: [0.0; 3] };

/// `air` at `alpha`, from `base`'s state, with the propeller and the memory settled.
pub(super) fn still(
    h: &Harness,
    env: &EnvironmentSnapshot,
    base: &Flight,
    air: &Air,
    alpha: f64,
) -> Result<Still, FlightError> {
    let c = Controls {
        elevator: 0.0,
        aileron: air.aileron,
        rudder: 0.0,
        trim: 0.0,
        throttle: air.throttle,
        flaps: 0.0,
        ..vfs_core::types::neutral_controls()
    };
    let density = evaluate_forces_without_airframe(&base.state, &c, env, &h.a)?.atmosphere.density;
    let tas = air.eas_kt * KT * (1.225 / density).sqrt();
    let s = SimulationState {
        surfaces: [0.0, air.aileron * h.a.limits.aileron, 0.0, 0.0],
        ..with_air(&base.state, tas, alpha, air.beta, air.rates)
    };
    let rate = |rpm: f64| -> Result<f64, FlightError> {
        let s = SimulationState { rpm, ..s.clone() };
        Ok(evaluate_forces_without_airframe(&s, &c, env, &h.a)?.rpm_derivative)
    };
    // The RPM also balances near a stop, unstably, so it's sought from above.
    let mut lo = 3000.0;
    while rate(lo)? <= 0.0 {
        lo -= 25.0;
        if lo <= 0.0 {
            return Err(FlightError::Refused("the propeller doesn't windmill"));
        }
    }
    let mut hi = lo + 25.0;
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if rate(mid)? > 0.0 { lo = mid } else { hi = mid }
    }
    let s = SimulationState { rpm: 0.5 * (lo + hi), ..s };
    let memory = h.initial_memory(env, &s, &c, &mut h.scratch())?;
    Ok(Still { s, c, memory, tas, rates: air.rates })
}

fn base(h: &Harness, env: &EnvironmentSnapshot, fuel: f64, altitude_ft: f64) -> Flight {
    let at = InitialCondition { altitude_msl: altitude_ft * 0.3048, ..condition(70.0, fuel, 0.0) };
    trim_strips(h, env, &at, 0.0, &mut h.scratch()).expect("it trims").0
}

/// `x` rolling at a further p b/2V of `p_hat`, read with its memory held or the downwash instant.
fn rolling(
    h: &Harness,
    env: &EnvironmentSnapshot,
    x: &Still,
    p_hat: f64,
    held: bool,
    sc: &mut Scratch,
) -> Result<StripsRead, FlightError> {
    let s = with_rates(&x.s, add(x.rates, [p_hat * 2.0 * x.tas / h.a.wing_span, 0.0, 0.0]));
    let downwash = if held { Downwash::Lagged(&x.memory) } else { Downwash::Instant };
    strips_read(h, env, &s, &x.c, downwash, sc)
}

/// Where `y` first changes sign along `rows`' (x, y), interpolated, with `of` the row's third
/// value there.
fn crossing(rows: &[[f64; 3]]) -> Option<(f64, f64)> {
    rows.windows(2).find(|w| (w[0][1] < 0.0) != (w[1][1] < 0.0)).map(|w| {
        let t = w[0][1] / (w[0][1] - w[1][1]);
        (w[0][0] + t * (w[1][0] - w[0][0]), w[0][2] + t * (w[1][2] - w[0][2]))
    })
}

/// D1's slopes at one α: the wings' mean α_e with no roll rate, then C_l per p b/2V and the
/// growth rate L_p / I_xx, 1/s, by P_HATS, with the memory held and then instant.
struct Damping {
    alpha_e: f64,
    slope: [[f64; 3]; 2],
    growth: [[f64; 3]; 2],
}

fn damping(
    h: &Harness,
    env: &EnvironmentSnapshot,
    x: &Still,
    sc: &mut Scratch,
) -> Result<Damping, FlightError> {
    let alpha_e = rolling(h, env, x, 0.0, true, sc)?.alpha_e[WING];
    let (mut slope, mut growth) = ([[0.0; 3]; 2], [[0.0; 3]; 2]);
    for (k, held) in [true, false].into_iter().enumerate() {
        for (i, p_hat) in P_HATS.into_iter().enumerate() {
            let one = rolling(h, env, x, p_hat, held, sc)?;
            let two = rolling(h, env, x, -p_hat, held, sc)?;
            let per_p_hat = (one.f.moment[0] - two.f.moment[0]) / (2.0 * p_hat);
            slope[k][i] = per_p_hat / (qs(&h.a, &one.f) * h.a.wing_span);
            growth[k][i] = per_p_hat * h.a.wing_span / (2.0 * x.tas) / one.f.inertia[0];
        }
    }
    Ok(Damping { alpha_e, slope, growth })
}

/// D1's sweep: α in degrees and its slopes, an α that doesn't evaluate printed and left out.
fn damping_sweep(h: &Harness, env: &EnvironmentSnapshot, fuel: f64, air: &Air) -> Vec<(f64, Damping)> {
    let (base, mut sc) = (base(h, env, fuel, air.altitude_ft), h.scratch());
    alphas()
        .filter_map(|deg| {
            match still(h, env, &base, air, deg * DEG).and_then(|x| damping(h, env, &x, &mut sc)) {
                Ok(d) => Some((deg, d)),
                Err(e) => {
                    println!("α {deg:.1}°: no result: {e}");
                    None
                }
            }
        })
        .collect()
}

/// D1's worst α, degrees.
fn worst(sweep: &[(f64, Damping)]) -> f64 {
    sweep.iter().max_by(|a, b| a.1.slope[0][0].total_cmp(&b.1.slope[0][0])).expect("the sweep has a result").0
}

/// A sweep's table, then for each memory and roll rate where it crosses zero and its worst.
fn print_sweep(sweep: &[(f64, Damping)]) {
    println!("               the memory held, at p b/2V ±          the downwash instant");
    println!("   α   α_e   {0}   {0}", "   0.01    0.03    0.06");
    for (deg, d) in sweep {
        let row = |v: [f64; 3]| v.map(|x| format!("{x:+7.3}")).join(" ");
        println!("{deg:5.1} {:5.2}   {}   {}", d.alpha_e / DEG, row(d.slope[0]), row(d.slope[1]));
    }
    for (k, memory) in ["held", "instant"].into_iter().enumerate() {
        for (i, p_hat) in P_HATS.into_iter().enumerate() {
            let rows: Vec<[f64; 3]> =
                sweep.iter().map(|(deg, d)| [*deg, d.slope[k][i], d.alpha_e / DEG]).collect();
            let zero = crossing(&rows).map_or("it doesn't cross zero".into(), |(alpha, alpha_e)| {
                format!("it crosses zero at α {alpha:.2}°, α_e {alpha_e:.2}°")
            });
            let Some((deg, d)) = sweep.iter().max_by(|a, b| a.1.slope[k][i].total_cmp(&b.1.slope[k][i]))
            else {
                println!("no α has a result");
                return;
            };
            println!(
                "{memory}, ±{p_hat}: {zero}; the worst {:+.3} at α {deg:.1}°, growing at {:+.2} per second",
                d.slope[k][i], d.growth[k][i]
            );
        }
    }
}

/// The two flights of EASA.2008/03 that drop a wing with no rudder held, as plotted at 8.75 s and
/// 36.5 s (pages 127 and 128), the IAS taken as EAS and the power lever as the throttle.
fn dropped() -> [(&'static str, Air); 2] {
    // 13b's 15°/s of turn at 46° of bank and 26° of pitch, in body axes.
    let (turn, phi, theta) = (15.0 * DEG, 46.0 * DEG, 26.0 * DEG);
    let rates = [-turn * theta.sin(), turn * theta.cos() * phi.sin(), turn * theta.cos() * phi.cos()];
    let five = Air { eas_kt: 45.0, altitude_ft: 4900.0, throttle: 0.47, beta: 9.0 * DEG, ..STEADY };
    let thirteen_b = Air {
        eas_kt: 51.0,
        altitude_ft: 5100.0,
        throttle: 0.60,
        beta: 12.0 * DEG,
        // 6° of 20°, to the left.
        aileron: -0.3,
        rates,
    };
    [("flight 5", five), ("flight 13b", thirteen_b)]
}

#[test]
#[ignore = "the diagnosis's D1, reported only: by hand, in release, once, after its review"]
fn d1_the_roll_damping_against_alpha() {
    let env = env();
    println!("D1: wings level, β 0, idle, {EAS_KT} kt EAS; C_l per p b/2V, positive is undamped");
    for (name, h, fuel) in loadings() {
        println!("\n== {name}, fuel {fuel} kg ==");
        print_sweep(&damping_sweep(&h, &env, fuel, &STEADY));
    }
    println!(
        "\nD1 at the two real wing drops' conditions, the F 172N's copy; the note reads the worst growth"
    );
    println!(
        "at ±0.03 with the memory held, as flown: over 3.2 per second in either may be too fast, and D7 settles it"
    );
    let (copy, _) = the_copy(&the_harness()).expect("the copy builds");
    for (name, flown) in dropped() {
        for (how, air) in [
            ("as flown", flown),
            ("as flown but at idle", Air { throttle: 0.0, ..flown }),
            ("with no sideslip, aileron or turn", Air { beta: 0.0, aileron: 0.0, rates: [0.0; 3], ..flown }),
        ] {
            println!("\n== {name}, {how} ==");
            print_sweep(&damping_sweep(&copy, &env, spin_entries::FUEL_KG, &air));
        }
    }
}

/// `h` with the down-going aileron's travel cut to 15°, for commands of `sign`. The definition's
/// wings must mirror each other, so it's the prepared model that's changed, and one copy serves
/// one sign.
fn with_differential(h: &Harness, sign: f64) -> Harness {
    let mut copy = Harness::new(h.a.clone(), h.d.clone()).expect("the copy builds");
    (copy.settings, copy.propeller) = (h.settings, h.propeller);
    let mut changed = 0;
    for control in &mut copy.p.systems[WING].controls {
        // A positive deflection is trailing edge down.
        if control.kind == StripControl::Aileron && control.deflection_per_command * sign > 0.0 {
            control.deflection_per_command *= DOWN_TO_UP;
            control.angle_per_command *= DOWN_TO_UP;
            changed += 1;
        }
    }
    assert_eq!(changed, 1, "one aileron goes down");
    copy
}

#[test]
#[ignore = "the diagnosis's D2, reported only: by hand, in release, once, after its review"]
fn d2_the_ailerons_at_both_travels() {
    let env = env();
    println!("D2: D1's sweep with no roll rate; each aileron's C_l and C_n less the neutral aileron's.");
    println!("A command that works rolls its own way: + is right. The memory is held.");
    for (name, h, fuel) in loadings() {
        let travels = [
            ("20°/20°", [with_same(&h), with_same(&h)]),
            ("20°/15°", [with_differential(&h, -1.0), with_differential(&h, 1.0)]),
        ];
        let (base, mut sc) = (base(&h, &env, fuel, 0.0), h.scratch());
        println!("\n== {name}, fuel {fuel} kg ==");
        println!("   α   α_e  travel   C_l, C_n at −1, −0.5, −0.1, +0.1, +0.5, +1");
        // By travel, then command: (α, C_l by the command's sign, α_e).
        let commands: Vec<f64> = AILERONS.iter().rev().map(|a| -a).chain(AILERONS.iter().copied()).collect();
        let mut rows = vec![vec![Vec::<[f64; 3]>::new(); commands.len()]; travels.len()];
        for deg in alphas() {
            let mut one = || -> Result<Vec<Vec<[f64; 2]>>, FlightError> {
                let x = still(&h, &env, &base, &STEADY, deg * DEG)?;
                let neutral = rolling(&h, &env, &x, 0.0, true, &mut sc)?;
                let k = qs(&h.a, &neutral.f) * h.a.wing_span;
                let mut all = vec![];
                for (t, (_, copies)) in travels.iter().enumerate() {
                    let mut line = vec![];
                    for (i, &a) in commands.iter().enumerate() {
                        let copy = &copies[usize::from(a > 0.0)];
                        let mut s = x.s.clone();
                        s.surfaces[1] = a * h.a.limits.aileron;
                        let c = Controls { aileron: a, ..x.c };
                        let f = strips_read(copy, &env, &s, &c, Downwash::Lagged(&x.memory), &mut sc)?.f;
                        let d = [0, 2].map(|axis| (f.moment[axis] - neutral.f.moment[axis]) / k);
                        rows[t][i].push([deg, a.signum() * d[0], neutral.alpha_e[WING] / DEG]);
                        line.push(d);
                    }
                    all.push(line);
                }
                println!("{deg:5.1} {:5.2}", neutral.alpha_e[WING] / DEG);
                Ok(all)
            };
            match one() {
                Ok(all) => {
                    for ((travel, _), line) in travels.iter().zip(all) {
                        let text: Vec<String> =
                            line.iter().map(|[l, n]| format!("{l:+.5} {n:+.5}")).collect();
                        println!("             {travel}  {}", text.join(" | "));
                    }
                }
                Err(e) => println!("α {deg:.1}°: no result: {e}"),
            }
        }
        for (t, (travel, _)) in travels.iter().enumerate() {
            for (i, a) in commands.iter().enumerate() {
                let zero = crossing(&rows[t][i]).map_or("its roll doesn't reverse".into(), |(alpha, e)| {
                    format!("its roll reverses at α {alpha:.2}°, α_e {e:.2}°")
                });
                println!("{travel}, aileron {a:+.1}: {zero}");
            }
        }
    }
}

/// The same model, built again.
fn with_same(h: &Harness) -> Harness {
    let mut copy = Harness::new(h.a.clone(), h.d.clone()).expect("the copy builds");
    (copy.settings, copy.propeller) = (h.settings, h.propeller);
    copy
}

/// Each wing strip's α_e with no roll rate, and its C_l per p b/2V at ±0.01, the memory held.
fn by_strip(
    h: &Harness,
    env: &EnvironmentSnapshot,
    x: &Still,
    sc: &mut Scratch,
) -> Result<Vec<(f64, f64)>, FlightError> {
    let mut read = |p_hat: f64| -> Result<Vec<(f64, f64)>, FlightError> {
        let r = rolling(h, env, x, p_hat, true, sc)?;
        let k = qs(&h.a, &r.f) * h.a.wing_span;
        let strips = h.p.systems[WING].strips.iter().zip(&sc.work[WING].records);
        Ok(strips
            .map(|(strip, w)| {
                let arm = std::array::from_fn(|i| strip.reference[i] - r.f.cg[i]);
                let m = add(cross(arm, add(w.lift, w.drag)), w.moment);
                (w.alpha_e, m[0] / k)
            })
            .collect())
    };
    let (none, one, two) = (read(0.0)?, read(P_HATS[0])?, read(-P_HATS[0])?);
    Ok((0..none.len()).map(|i| (none[i].0, (one[i].1 - two[i].1) / (2.0 * P_HATS[0]))).collect())
}

#[test]
#[ignore = "the diagnosis's D3, reported only: by hand, in release, once, after its review"]
fn d3_the_strips_that_lose_it() {
    let env = env();
    println!("D3: at D1's worst α, by strip, left tip to right; C_l per p b/2V at ±0.01, the memory held");
    for (name, h, fuel) in loadings() {
        let deg = worst(&damping_sweep(&h, &env, fuel, &STEADY));
        println!("\n== {name}, fuel {fuel} kg: the worst α {deg:.1}° ==");
        let (base, mut sc) = (base(&h, &env, fuel, 0.0), h.scratch());
        let mut at = |deg: f64| {
            still(&h, &env, &base, &STEADY, deg * DEG).and_then(|x| by_strip(&h, &env, &x, &mut sc))
        };
        let (low, high) = match (at(8.0), at(deg)) {
            (Ok(low), Ok(high)) => (low, high),
            (Err(e), _) | (_, Err(e)) => {
                println!("no result: {e}");
                continue;
            }
        };
        let strips = &h.p.systems[WING].strips;
        let peak = |i: usize| h.p.polars[strips[i].polar].alpha_max;
        // The body α at which each strip first passes its section's peak.
        let sweep: Vec<(f64, Vec<(f64, f64)>)> =
            alphas().filter_map(|deg| at(deg).ok().map(|v| (deg, v))).collect();
        let passes: Vec<Option<f64>> = (0..strips.len())
            .map(|i| {
                let rows: Vec<[f64; 3]> = sweep.iter().map(|(a, v)| [*a, v[i].0 - peak(i), 0.0]).collect();
                crossing(&rows).map(|c| c.0)
            })
            .collect();
        let mut order: Vec<usize> = (0..strips.len()).collect();
        order.sort_by(|&a, &b| strips[a].reference[1].total_cmp(&strips[b].reference[1]));
        println!("     y    α_e   peak  past its peak at α   C_l per p b/2V at 8°, here, the change");
        for &i in &order {
            println!(
                "{:+6.2} {:6.2} {:6.2}  {:>8}   {:+.5} {:+.5} {:+.5}",
                strips[i].reference[1],
                high[i].0 / DEG,
                peak(i) / DEG,
                passes[i].map_or("never".into(), |a| format!("{a:.2}°")),
                low[i].1,
                high[i].1,
                high[i].1 - low[i].1
            );
        }
        let half = 0.25 * h.a.wing_span;
        let change = |outer: bool| -> f64 {
            (0..strips.len())
                .filter(|&i| !outer || strips[i].reference[1].abs() > half)
                .map(|i| high[i].1 - low[i].1)
                .sum()
        };
        println!(
            "the outer halves (|y| over {half:.2} m): {:+.4} of the wing's {:+.4}, {:.0}%",
            change(true),
            change(false),
            100.0 * change(true) / change(false)
        );
        let passed: Vec<f64> = passes.iter().flatten().copied().collect();
        let (first, last) = (
            passed.iter().copied().fold(f64::INFINITY, f64::min),
            passed.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        );
        println!(
            "{} of {} strips pass their peak, the first at α {first:.2}° and the last at {last:.2}°",
            passed.len(),
            strips.len()
        );
    }
}

// Gate 7's pilot, which a test holds to gate7.rs's lines.
const K_PHI: f64 = 1.5;
const K_P: f64 = 0.3;
const K_BETA: f64 = 3.0;
const RAMP_PER_S: f64 = 0.015;
const SETTLE_S: f64 = 2.0;

/// P1's or P3's entry replayed.
struct Replay {
    /// The trim's commands, and the warning's onset: its time and the elevator's command there.
    trim: Controls,
    onset: f64,
    e0: f64,
    /// Every tick from the onset to the rudder's start: t, the flight and the commands in effect.
    ticks: Vec<(f64, Flight, Controls)>,
}

/// Gate 7 revision 1's spin entry at `fuel`, to the tick where the rudder starts in. No side has
/// been chosen by then, so P1 and P2 share it, and P3 and P4.
fn replay(h: &Harness, env: &EnvironmentSnapshot, fuel: f64) -> Replay {
    let spec = flights()
        .into_iter()
        .find(|s| s.fuel == fuel && matches!(s.script, super::gate7::Script::Spin { .. }))
        .expect("a spin at this fuel");
    let start = condition(spec.start_kt, fuel, 0.0);
    let (flight, trim, _) = trim_strips(h, env, &start, 0.0, &mut h.scratch()).expect("it trims");
    let mut engine = Engine { h, model: Model::Strips, flight, tick: h.scratch(), look: h.scratch() };
    let mut c = trim;
    let (mut entry, mut onset) = (None::<f64>, None::<(f64, f64)>);
    let mut ticks = vec![];
    for k in 0u64.. {
        let t = k as f64 * PHYSICS_DT;
        let x = engine.observe(env, &c, t).expect("observes");
        if entry.is_some() && onset.is_none() && x.warning > 0.0 {
            onset = Some((t, c.elevator));
        }
        if entry.is_none() && t >= SETTLE_S - 1e-9 {
            entry = Some(t);
        }
        if let Some((from, e0)) = onset {
            ticks.push((t, engine.flight.clone(), c));
            if t - from >= T_E - t_r(T_E) - 1e-9 {
                return Replay { trim, onset: from, e0, ticks };
            }
        }
        let aileron = (-K_PHI * x.phi - K_P * x.p).clamp(-1.0, 1.0);
        let rudder = (K_BETA * x.beta).clamp(-1.0, 1.0);
        c = match (entry, onset) {
            (_, Some((from, e0))) => ramped(&trim, t - from, e0, 0.0),
            (Some(from), None) => {
                assert!(c.elevator < 1.0, "the slow entry reached the stop with no warning");
                let elevator = (trim.elevator + RAMP_PER_S * (t - from)).min(1.0);
                Controls { elevator, aileron, rudder, throttle: 0.0, ..trim }
            }
            (None, None) => Controls { aileron, rudder, ..trim },
        };
        engine.tick(env, &c).expect("ticks");
    }
    unreachable!("the loop returns")
}

/// Revision 1's commands `tau` s after the onset, through its ramps and its pro-spin.
fn ramped(trim: &Controls, tau: f64, e0: f64, side: f64) -> Controls {
    let (elevator, rudder) =
        if tau >= T_E - 1e-9 { (1.0, side) } else { ramps(tau, e0, side, T_E, t_r(T_E)) };
    Controls { elevator, aileron: 0.0, rudder, throttle: 0.0, ..*trim }
}

/// `h` with the rudder's travel at 25° each way, as it was before 16°10'.
fn with_25_degrees(h: &Harness) -> Harness {
    let mut d = h.d.clone();
    let fin = d.surfaces.iter_mut().filter(|s| s.kind == LiftingSurfaceKind::Fin);
    let mut changed = 0;
    for control in fin.flat_map(|s| &mut s.controls).filter(|c| c.control == StripControl::Rudder) {
        let travel = (25.0 * DEG).copysign(control.deflection_per_command_rad);
        control.angle_per_command_rad *= travel / control.deflection_per_command_rad;
        control.deflection_per_command_rad = travel;
        control.large_deflection = vec![[-25.0 * DEG, 1.0], [0.0, 1.0], [25.0 * DEG, 1.0]];
        changed += 1;
    }
    assert_eq!(changed, 1, "one rudder");
    let mut copy = Harness::new(h.a.clone(), d).expect("the copy builds");
    (copy.settings, copy.propeller) = (h.settings, h.propeller);
    copy
}

/// `flight` banked to `phi` and rolling at `p`: its α, β, speed, pitch, heading, q and r stay.
fn banked(flight: &Flight, phi: f64, p: f64) -> Flight {
    let s = &flight.state;
    let attitude = qnormalize(s.attitude).expect("normalizes");
    let g = from_ecef(s.position);
    let ned = ned_quaternion(g.lat, g.lon).expect("the NED frame");
    let [_, theta, psi] = euler(qmul(qconj(ned), attitude));
    let turned = qnormalize(qmul(ned, q_euler(phi, theta, psi))).expect("normalizes");
    let own = std::array::from_fn::<f64, 3, _>(|i| s.omega[i] - unrotate(attitude, EARTH_RATE)[i]);
    let state = SimulationState {
        attitude: turned,
        velocity: rotate(turned, unrotate(attitude, s.velocity)),
        omega: add([p, own[1], own[2]], unrotate(turned, EARTH_RATE)),
        ..s.clone()
    };
    Flight { state, memory: flight.memory.clone() }
}

const BANKS_DEG: [f64; 11] = [-4.0, -2.0, -1.0, -0.5, -0.25, 0.0, 0.25, 0.5, 1.0, 2.0, 4.0];
const ROLLS_DEG_S: [f64; 3] = [-2.0, 0.0, 2.0];
const GONE: f64 = 45.0 * DEG;
const WATCHED_S: f64 = 8.0;

/// Flies on from the rudder's start with `side`'s rudder until the bank passes 45° or 8 s: every
/// sample, the first at the start.
fn fly_on(
    h: &Harness,
    env: &EnvironmentSnapshot,
    r: &Replay,
    from: Flight,
    side: f64,
) -> Result<Vec<Sample>, FlightError> {
    let (t0, _, mut c) = r.ticks.last().expect("the replay has ticks").clone();
    let first = (t0 / PHYSICS_DT).round() as u64;
    let mut engine = Engine { h, model: Model::Strips, flight: from, tick: h.scratch(), look: h.scratch() };
    let mut out = vec![];
    for k in first.. {
        let t = k as f64 * PHYSICS_DT;
        let x = engine.observe(env, &c, t)?;
        out.push(x);
        if x.phi.abs() >= GONE || t - t0 >= WATCHED_S - 1e-9 {
            break;
        }
        c = ramped(&r.trim, t - r.onset, r.e0, side);
        engine.tick(env, &c)?;
    }
    Ok(out)
}

/// Which way a flight went: +1 right, −1 left, 0 if its bank never passed 45°.
fn went(x: &Sample) -> f64 {
    if x.phi.abs() >= GONE { x.phi.signum() } else { 0.0 }
}

/// The flip bank in words, from each bank against the rudder, rising, and the way it went as
/// seen from the rudder: +1 with it, −1 against it, 0 neither.
fn flip(rows: &[(f64, f64)]) -> String {
    let lost = rows.iter().position(|r| r.1 < 0.0);
    let held = rows.iter().rposition(|r| r.1 >= 0.0);
    match (lost, held) {
        (None, _) => format!("over {}°: the rudder never loses", rows[rows.len() - 1].0),
        (Some(0), None) => format!("under {}°: the rudder always loses", rows[0].0),
        (Some(l), Some(h)) if h + 1 == l => format!("between {}° and {}°", rows[h].0, rows[l].0),
        (Some(l), _) => {
            format!("not one bank: it first loses at {}°, and not at every bank past it", rows[l].0)
        }
    }
}

/// Whether the flip bank is under 2°: the rudder loses at 2° or at a smaller bank against it.
fn under_two(rows: &[(f64, f64)]) -> bool {
    rows.iter().any(|(bank, way)| *bank <= 2.0 && *way < 0.0)
}

#[test]
#[ignore = "the diagnosis's D4, reported only: by hand, in release, once, after its review"]
fn d4_how_close_the_entry_is_to_a_coin_flip() {
    let (h, env) = (the_harness(), env());
    let wide = with_25_degrees(&h);
    println!("D4: gate 7 revision 1's entry, its bank and roll rate set where the rudder starts in");
    println!("a bank against the rudder is positive below; a flight stops at 45° of bank or after 8 s");
    let mut flown = 0;
    for (name, fuel) in [("light (P3)", LIGHT_FUEL), ("full (P1)", FULL_FUEL)] {
        let r = replay(&h, &env, fuel);
        let (t0, start, c0) = r.ticks.last().expect("the replay has ticks");
        let mut look = Engine {
            h: &h,
            model: Model::Strips,
            flight: start.clone(),
            tick: h.scratch(),
            look: h.scratch(),
        };
        let x = look.observe(&env, c0, *t0).expect("observes");
        println!(
            "\n== {name}: the rudder starts at {t0:.2} s; as flown the bank is {:+.3}° and p {:+.3}°/s ==",
            x.phi / DEG,
            x.p / DEG
        );
        for (side, rolls) in [(-1.0, &ROLLS_DEG_S[..]), (1.0, &ROLLS_DEG_S[1..2])] {
            let hand = if side < 0.0 { "left" } else { "right" };
            for &p in rolls {
                let mut under = vec![];
                for (travel, model) in [("16°10'", &h), ("25°", &wide)] {
                    println!("{hand} rudder, {travel}, p {p:+.0}°/s:");
                    let mut rows = vec![];
                    // Against the rudder: right bank for left rudder, left for right.
                    for against in BANKS_DEG {
                        let bank = -side * against;
                        flown += 1;
                        match fly_on(model, &env, &r, banked(start, bank * DEG, p * DEG), side) {
                            Ok(all) => {
                                let x = all[all.len() - 1];
                                let way = side * went(&x);
                                let word = match way as i32 {
                                    1 => "with the rudder",
                                    -1 => "AGAINST the rudder",
                                    _ => "neither way",
                                };
                                println!(
                                    "  {against:+5.2}° against: {word}, bank {:+6.1}° after {:.2} s, turn \
                                     {:+.1}°/s, α {:.1}°",
                                    x.phi / DEG,
                                    x.t - t0,
                                    x.turn / DEG,
                                    x.alpha / DEG
                                );
                                rows.push((against, way));
                            }
                            Err(e) => println!("  {against:+5.2}° against: no result: {e}"),
                        }
                    }
                    if rows.len() == BANKS_DEG.len() {
                        println!("  the flip bank: {}", flip(&rows));
                        under.push(under_two(&rows));
                    } else {
                        println!("  the flip bank: not read, since a flight has no result");
                    }
                }
                if let [certified, wide] = under[..] {
                    let reading = match (certified, wide) {
                        (true, true) => "under 2° at both: the model departs too easily",
                        (true, false) => "under 2° at 16°10' only: too little rudder is the larger part",
                        (false, true) => "under 2° at 25° only: the harness is at fault; read nothing",
                        (false, false) => "2° or more at both: neither",
                    };
                    println!("{hand} rudder, p {p:+.0}°/s: {reading}");
                }
            }
        }
    }
    assert_eq!(flown, 132 + 44, "the note's flights");
}

#[test]
#[ignore = "the diagnosis's D5, reported only: by hand, in release, once, after its review"]
fn d5_where_p3_s_bank_comes_from() {
    let (h, env) = (the_harness(), env());
    let r = replay(&h, &env, LIGHT_FUEL);
    let mut sc = h.scratch();
    println!("D5: P3's entry every 0.25 s from the warning's onset to the rudder's start");
    println!(
        "C_l and C_n about the CG; gyro is the propeller's gyroscopic moment, propeller the rest of its own"
    );
    for (t, flight, c) in r.ticks.iter().step_by((0.25 / PHYSICS_DT).round() as usize) {
        let attitude = qnormalize(flight.state.attitude).expect("normalizes");
        let s = SimulationState { attitude, ..flight.state.clone() };
        let read = sides_read(&h, &env, &s, c, Downwash::Lagged(&flight.memory), &mut sc);
        let stopped =
            evaluate_forces_without_airframe(&with_rates(&s, [0.0; 3]), c, &env, &h.a).expect("evaluates");
        let g = from_ecef(s.position);
        let angles = euler(qmul(qconj(ned_quaternion(g.lat, g.lon).expect("the NED frame")), attitude));
        let rates: Vec3 = std::array::from_fn(|i| s.omega[i] - unrotate(attitude, EARTH_RATE)[i]);
        println!(
            "t {t:6.2} α {:5.2}° β {:+6.3}° φ {:+7.4}° p {:+6.3} q {:+6.3} r {:+6.3}°/s rpm {:4.0} α_e left \
             {:.2}° right {:.2}°",
            read.f.alpha / DEG,
            read.f.beta / DEG,
            angles[0] / DEG,
            rates[0] / DEG,
            rates[1] / DEG,
            rates[2] / DEG,
            s.rpm,
            read.wings[0] / DEG,
            read.wings[1] / DEG
        );
        let k = qs(&h.a, &read.f) * h.a.wing_span;
        for (axis, name) in [(0, "C_l"), (2, "C_n")] {
            let [left, right, tail, fin, body, rest] = read.parts.map(|m| m[axis] / k);
            let propeller = stopped.moment[axis] / k;
            println!(
                "    {name} {:+.6}: wings {:+.6} tail {tail:+.6} fin {fin:+.6} body {body:+.6} propeller \
                 {propeller:+.6} gyro {:+.6}",
                read.f.moment[axis] / k,
                left + right,
                rest - propeller
            );
        }
    }
}

/// The entries D6 replays: in run 01, before the profile's revision, the two that stopped, then the six
/// that didn't.
const REPLAYED: [(u32, bool); 8] =
    [(44, false), (48, false), (44, true), (45, false), (46, false), (46, true), (47, false), (48, true)];

/// Run 13's output: run 01's flights on the revised profile.
const RUN_13: &str =
    include_str!("../../../../docs/design/m7-calibration-gate-runs/13-f172n-entries-revision.txt");

/// A flight's report as run 13 printed it, which its output must hold, so it's the same flight.
fn run_13_s(entry: &Pair, right: bool, flown: Result<State, FlightError>, out: &str) -> String {
    let id = format!("{}{}", entry.number, if right { 'b' } else { 'a' });
    let state = flown.unwrap_or_else(|e| panic!("{id}: {e}"));
    let recorded = entry.recorded[usize::from(right)];
    let text = format!(
        "{id}, {:?}, flaps {}°: {state:?}; the F 172N: {recorded:?}\n{out}",
        entry.power, entry.flaps_deg
    );
    assert!(RUN_13.contains(&text), "{id} isn't run 13's:\n{text}");
    text
}

/// D6's reading of one state in the recovery.
struct Turning {
    t: f64,
    flight: Flight,
    c: Controls,
}

/// C_m and C_n by part, the fin's and the tail's α_e, and the rotation's own pitching moment on
/// C_m's scale. Returns C_n.
fn turning_read(
    h: &Harness,
    env: &EnvironmentSnapshot,
    x: &Turning,
    surfaces: Option<(f64, f64)>,
    sc: &mut Scratch,
) -> Result<f64, FlightError> {
    let (mut s, mut c) = (x.flight.state.clone(), x.c);
    if let Some((elevator, rudder)) = surfaces {
        s.surfaces[0] = elevator * h.a.limits.elevator;
        s.surfaces[2] = rudder * h.a.limits.rudder;
        c = Controls { elevator, rudder, ..c };
    }
    let r = strips_read(h, env, &s, &c, Downwash::Lagged(&x.flight.memory), sc)?;
    let (kc, kb) = (qs(&h.a, &r.f) * h.a.chord, qs(&h.a, &r.f) * h.a.wing_span);
    let omega = s.omega;
    // −ω × (I ω): what the rotation adds to the moments, as `derivatives_from` has it.
    let own = cross(omega, mat_vec(r.f.inertia, omega)).map(|v| -v);
    let row = |axis: usize, k: f64| {
        r.parts.iter().map(|m| format!("{:+.4}", m[axis] / k)).collect::<Vec<_>>().join(" ")
    };
    let label =
        surfaces.map_or("as flown              ".into(), |(e, r)| format!("elevator {e:+.1} rudder {r:+.0}"));
    println!(
        "    {label}: C_m {:+.4} [{}] rotation {:+.4}; C_n {:+.5} [{}] rotation {:+.5}; α_e tail {:.1}° fin \
         {:.1}°",
        r.f.moment[1] / kc,
        row(1, kc),
        own[1] / kc,
        r.f.moment[2] / kb,
        row(2, kb),
        own[2] / kb,
        r.alpha_e[TAIL] / DEG,
        r.alpha_e[FIN] / DEG
    );
    Ok(r.f.moment[2] / kb)
}

#[test]
#[ignore = "the diagnosis's D6, reported only: by hand, in release, once, after its review"]
fn d6_why_six_entries_don_t_stop() {
    let env = env();
    let (h, _) = the_copy(&the_harness()).expect("the copy builds");
    println!(
        "D6: run 13's flights again. Moments split as wing, tail, fin, body, propeller with its gyroscopic"
    );
    println!("moment; C_m on the chord and C_n on the span; the rotation's −ω × I ω on the same scales");
    let mut sc = h.scratch();
    // 44a's rudder at its recovery's start.
    let mut reference = None;
    for (number, right) in REPLAYED {
        let entry = ENTRIES.iter().find(|e| e.number == number).expect("the entry");
        let (mut lines, mut states) = (Vec::new(), Vec::<Turning>::new());
        let (mut tick, mut recovered, mut least, mut stopped) =
            (0u64, None::<f64>, f64::INFINITY, None::<f64>);
        let mut watch = |flight: &Flight, x: &Sample, c: &Controls, phase: Phase| {
            if phase == Phase::Recover {
                let from = *recovered.get_or_insert(x.t);
                least = least.min(x.alpha);
                if x.t >= from + 2.0 * states.len() as f64 - 1e-9 {
                    states.push(Turning { t: x.t, flight: flight.clone(), c: *c });
                }
            }
            if phase == Phase::PullOut {
                stopped.get_or_insert(x.t);
            }
            if matches!(phase, Phase::Hold | Phase::Recover | Phase::PullOut) {
                if tick.is_multiple_of(12) {
                    writeln!(
                        lines,
                        "{:7.2} {phase:?} {:6.1} {:6.1} {:6.1} {:7.1} {:7.1} {:7.1} {:7.1} {:7.1} {:7.1} {:5.2} \
                         {:6.3} {:6.3} {:6.3}",
                        x.t,
                        x.eas / KT,
                        x.alpha / DEG,
                        x.beta / DEG,
                        x.phi / DEG,
                        x.theta / DEG,
                        x.p / DEG,
                        x.q / DEG,
                        x.r / DEG,
                        x.turn / DEG,
                        x.warning,
                        c.elevator,
                        c.aileron,
                        c.rudder
                    )
                    .expect("a vector");
                }
                tick += 1;
            }
        };
        let mut out = String::new();
        let flown = spin_entries::fly(&h, &env, entry, right, &mut out, None, Some(&mut watch));
        let of_run_13 = run_13_s(entry, right, flown, &out);
        println!("\n==== {of_run_13}");
        match stopped {
            Some(t) => println!("  it stopped at {t:.1} s"),
            None => println!("  it didn't stop"),
        }
        println!("  the least α in the recovery {:.1}°", least / DEG);
        for (i, x) in states.iter().enumerate() {
            println!("  {:.1} s into the recovery, t {:.2} s:", 2.0 * i as f64, x.t);
            let result = (|| -> Result<(), FlightError> {
                turning_read(&h, &env, x, None, &mut sc)?;
                for elevator in [-0.2, -1.0] {
                    let one = turning_read(&h, &env, x, Some((elevator, 1.0)), &mut sc)?;
                    let two = turning_read(&h, &env, x, Some((elevator, -1.0)), &mut sc)?;
                    let rudder = 0.5 * (one - two);
                    let first = *reference.get_or_insert(rudder);
                    println!(
                        "    full rudder's C_n at elevator {elevator:+.1}: {rudder:+.5}, {:.2} of 44a's at its \
                         recovery's start",
                        rudder / first
                    );
                }
                Ok(())
            })();
            if let Err(e) = result {
                println!("    no result: {e}");
            }
        }
        println!("     t phase  EAS   α   β   φ   θ   p   q   r   turn   warn   elevator aileron rudder");
        print!("{}", String::from_utf8(lines).expect("text"));
    }
}

// D7: flights 5 and 13b flown.

/// One plotted moment: t s, IAS kt, bank °, sideslip ° from the right, elevator ° (pull
/// negative) and aileron ° (left positive), as the report has them.
type Plotted = [f64; 6];

/// A real wing drop to fly the model through.
struct Drop {
    id: &'static str,
    /// The speed at the drop, kt (the report's V_S1, pages 137 and 138), and the load factor there.
    stall_kt: f64,
    load: f64,
    altitude_ft: f64,
    throttle: f64,
    /// When the pilot's holds let go, and when the real stick goes forward.
    release: f64,
    forward: f64,
    /// The fits' windows: how long, how far the bank goes in it, and the most the real curve's
    /// growth can be with the plot's steps as noise, 1/s. The whole curve, then its early part.
    windows: [Window; 2],
    plotted: &'static [Plotted],
}

#[derive(Clone, Copy)]
struct Window {
    span: f64,
    departs: f64,
    most: f64,
}

const DROPS: [Drop; 2] = [
    Drop {
        id: "flight 5",
        stall_kt: 42.0,
        load: 0.95,
        altitude_ft: 4900.0,
        throttle: 0.47,
        release: 8.0,
        forward: 9.75,
        windows: [
            Window { span: 1.5, departs: 18.6, most: 2.7 },
            Window { span: 1.25, departs: 10.3, most: 3.4 },
        ],
        plotted: &[
            [0.0, 56.4, -5.2, 2.7, -6.5, 0.9],
            [1.0, 54.8, -5.2, 3.3, -7.4, 0.9],
            [2.0, 53.0, -6.7, 3.9, -8.1, 0.9],
            [3.0, 51.6, -6.7, 3.9, -8.4, 0.9],
            [4.0, 50.2, -6.7, 3.9, -9.8, 0.4],
            [5.0, 49.4, -6.7, 5.7, -10.5, -0.2],
            [6.0, 48.1, -8.1, 6.9, -11.7, 0.4],
            [7.0, 46.9, -8.1, 8.2, -12.9, -0.2],
            [8.0, 46.4, -9.8, 9.0, -13.7, -0.2],
            [8.25, 45.7, -10.5, 8.7, -14.6, -0.2],
            [8.5, 45.7, -11.3, 8.7, -15.3, -0.2],
            [8.75, 45.1, -12.7, 8.7, -15.9, 0.1],
            [9.0, 45.1, -15.0, 8.7, -16.5, 0.4],
            [9.25, 44.5, -20.7, 8.2, -18.1, 0.4],
            [9.5, 43.6, -28.1, 5.4, -22.2, -0.2],
            [9.75, 42.9, -37.3, 3.3, -22.7, -1.0],
        ],
    },
    Drop {
        id: "flight 13b",
        stall_kt: 50.0,
        load: 1.3,
        altitude_ft: 5050.0,
        throttle: 0.60,
        release: 36.0,
        forward: 37.75,
        windows: [
            Window { span: 1.75, departs: 22.5, most: 2.4 },
            Window { span: 1.5, departs: 14.0, most: 3.3 },
        ],
        plotted: &[
            [18.0, 61.7, 46.4, 5.6, -11.9, 3.9],
            [20.0, 60.5, 46.4, 7.6, -12.6, 2.8],
            [22.0, 58.6, 47.5, 7.6, -12.7, 5.8],
            [24.0, 59.0, 46.4, 5.7, -13.5, 3.9],
            [26.0, 58.7, 46.4, 8.7, -13.8, 3.4],
            [28.0, 57.9, 47.5, 8.2, -14.6, 5.8],
            [30.0, 58.3, 46.4, 6.9, -15.3, 4.6],
            [32.0, 57.5, 45.4, 8.2, -15.9, 4.6],
            [34.0, 55.1, 47.5, 8.7, -17.6, 5.2],
            [35.0, 53.4, 47.5, 10.6, -17.7, 5.2],
            [36.0, 51.8, 46.7, 11.7, -18.9, 5.2],
            [36.25, 51.6, 46.4, 12.3, -19.2, 5.2],
            [36.5, 51.4, 46.4, 12.4, -20.1, 5.6],
            [36.75, 51.3, 45.4, 12.4, -20.1, 6.0],
            [37.0, 51.1, 43.5, 13.0, -20.3, 6.8],
            [37.25, 50.5, 40.5, 12.6, -20.9, 6.1],
            [37.5, 49.8, 32.5, 12.4, -20.9, 6.6],
            [37.75, 49.4, 23.7, 11.5, -20.5, 5.5],
        ],
    },
];

/// The plot at `t`, straight between its moments and held at its ends.
fn plotted(rows: &[Plotted], t: f64) -> Plotted {
    let after = rows.partition_point(|r| r[0] <= t);
    if after == 0 {
        return rows[0];
    }
    let Some(next) = rows.get(after) else { return rows[rows.len() - 1] };
    let last = rows[after - 1];
    let w = (t - last[0]) / (next[0] - last[0]);
    std::array::from_fn(|i| last[i] + w * (next[i] - last[i]))
}

// The pilot up to the release, beside gate 7's bank hold: the elevator holds the speed through
// the pitch.
const THETA_PER_KT: f64 = 3.0 * DEG;
const THETA_PER_KT_S: f64 = 0.8 * DEG;
const K_THETA: f64 = 2.0;
const K_Q: f64 = 1.0;
/// The bank's and the sideslip's holds also sum their errors, since the plot's aren't 0.
const K_PHI_PER_S: f64 = 0.5;
const K_BETA_PER_S: f64 = 3.0;
/// The holds settle on the plot's first values for this long before its clock starts, and sum their
/// errors over its second half only, once the bank is rolled in.
const LEAD_IN_S: f64 = 8.0;
/// A slow drop is waited for this long after the real stick goes forward, the inputs held.
const WAITED_S: f64 = 3.0;
/// How far the model may be from the plot at the release: kt, and degrees of bank and sideslip.
const NEAR: [f64; 3] = [3.0, 5.0, 5.0];

/// The slowest speed, kt EAS, whose greatest static lift over the sweep's α holds `load` times
/// the weight, at `d`'s power.
fn stall_speed(h: &Harness, env: &EnvironmentSnapshot, d: &Drop) -> Result<f64, FlightError> {
    let (from, mut sc) = (base(h, env, spin_entries::FUEL_KG, d.altitude_ft), h.scratch());
    let mut holds = |eas_kt: f64| -> Result<bool, FlightError> {
        let air = Air { eas_kt, altitude_ft: d.altitude_ft, throttle: d.throttle, ..STEADY };
        let mut most = f64::NEG_INFINITY;
        for deg in alphas() {
            let x = still(h, env, &from, &air, deg * DEG)?;
            let f = rolling(h, env, &x, 0.0, true, &mut sc)?.f;
            let lift = f.force[0] * (deg * DEG).sin() - f.force[2] * (deg * DEG).cos();
            most = most.max(lift / (f.mass * 9.80665));
        }
        Ok(most >= d.load)
    };
    let (mut lo, mut hi) = (30.0, 80.0);
    if holds(lo)? || !holds(hi)? {
        return Err(FlightError::Refused("the stall speed isn't between 30 and 80 kt"));
    }
    while hi - lo > 0.05 {
        let mid = 0.5 * (lo + hi);
        if holds(mid)? { hi = mid } else { lo = mid }
    }
    Ok(hi)
}

/// The trim at `kt` EAS, wings level, on the path that `d`'s throttle holds.
fn powered(
    h: &Harness,
    env: &EnvironmentSnapshot,
    d: &Drop,
    kt: f64,
) -> Result<(Flight, Controls), FlightError> {
    let at = |path: f64| {
        let c = condition(kt, spin_entries::FUEL_KG, path);
        let c = InitialCondition { altitude_msl: d.altitude_ft * 0.3048, ..c };
        trim_strips(h, env, &c, 0.0, &mut h.scratch())
    };
    let (mut lo, mut hi) = (-4.0, 12.0);
    for _ in 0..30 {
        let mid = 0.5 * (lo + hi);
        // A path the engine can't hold is too steep.
        if at(mid).is_ok_and(|(_, c, _)| c.throttle < d.throttle) { lo = mid } else { hi = mid }
    }
    let (flight, c, _) = at(lo)?;
    if (c.throttle - d.throttle).abs() > 1e-3 {
        return Err(FlightError::Refused("no path holds the set power"));
    }
    Ok((flight, c))
}

/// How a flight through a drop's entry ended.
#[derive(Debug, PartialEq, Clone, Copy)]
enum End {
    /// Left by both windows' departures.
    Left,
    Right,
    Waited,
    /// Stopped by the caller.
    Stopped,
}

/// The model through `d`'s entry, the speeds the plot's times `scale`, the holds let go at
/// `release`: each tick's sample on the plot's clock, and how it ended. `stop` ends it early.
///
/// Up to the release the speed, bank and sideslip are held to the plot. From it, the elevator,
/// aileron and rudder start from what the holds had and move as the plot's surfaces move, by the
/// model's own travels.
fn drop_flight(
    h: &Harness,
    env: &EnvironmentSnapshot,
    d: &Drop,
    scale: f64,
    release: f64,
    mut stop: impl FnMut(&Sample) -> bool,
) -> Result<(Vec<Sample>, End), FlightError> {
    let start = d.plotted[0];
    let (flight, trim) = powered(h, env, d, start[1] * scale)?;
    let mut engine = Engine { h, model: Model::Strips, flight, tick: h.scratch(), look: h.scratch() };
    let mut c = trim;
    let (mut pitch, mut sum) = (None::<f64>, 0.0);
    let (mut lean, mut slip) = (0.0, 0.0);
    let mut held = None::<(Controls, Plotted)>;
    let mut out: Vec<Sample> = vec![];
    for k in 0u64.. {
        let t = start[0] - LEAD_IN_S + k as f64 * PHYSICS_DT;
        let x = engine.observe(env, &c, t)?;
        out.push(x);
        if stop(&x) {
            return Ok((out, End::Stopped));
        }
        let want = plotted(d.plotted, t);
        if t < release - 1e-9 {
            let over = x.eas / KT - scale * want[1];
            if t >= start[0] - 0.5 * LEAD_IN_S {
                sum += over * PHYSICS_DT;
                lean += (want[2] * DEG - x.phi) * PHYSICS_DT;
                slip += (x.beta - want[3] * DEG) * PHYSICS_DT;
            }
            let theta = *pitch.get_or_insert(x.theta) + THETA_PER_KT * over + THETA_PER_KT_S * sum;
            c = Controls {
                elevator: (trim.elevator + K_THETA * (theta - x.theta) - K_Q * x.q).clamp(-1.0, 1.0),
                aileron: (K_PHI * (want[2] * DEG - x.phi) + K_PHI_PER_S * lean - K_P * x.p).clamp(-1.0, 1.0),
                rudder: (K_BETA * (x.beta - want[3] * DEG) + K_BETA_PER_S * slip).clamp(-1.0, 1.0),
                ..trim
            };
        } else {
            let (from, then) = *held.get_or_insert((c, want));
            let l = &h.a.limits;
            c = Controls {
                elevator: (from.elevator - (want[4] - then[4]) * DEG / l.elevator).clamp(-1.0, 1.0),
                aileron: (from.aileron - (want[5] - then[5]) * DEG / l.aileron).clamp(-1.0, 1.0),
                ..from
            };
            let departed = |w: &Window| {
                let back = (w.span / PHYSICS_DT).round() as usize;
                let was = out.len().checked_sub(back + 1)?;
                Some((x.phi - out[was].phi) / DEG)
            };
            let far = d.windows[0];
            match departed(&far) {
                Some(by) if by <= -far.departs => return Ok((out, End::Left)),
                Some(by) if by >= far.departs => return Ok((out, End::Right)),
                _ => {}
            }
            if t >= d.forward + WAITED_S - 1e-9 {
                return Ok((out, End::Waited));
            }
        }
        engine.tick(env, &c)?;
    }
    unreachable!("the loop returns")
}

/// The λ of the least-squares bank = b0 + A e^(λt), to 0.01 per second between 0.05 and 12, over
/// (t, bank) samples.
fn growth_rate(q: &[(f64, f64)]) -> f64 {
    let n = q.len() as f64;
    let mean = q.iter().map(|p| p.1).sum::<f64>() / n;
    let left = |rate: f64| {
        let e: Vec<f64> = q.iter().map(|p| (rate * (p.0 - q[q.len() - 1].0)).exp()).collect();
        let centre = e.iter().sum::<f64>() / n;
        let over: f64 = e.iter().map(|v| (v - centre) * (v - centre)).sum();
        let a = e.iter().zip(q).map(|(v, p)| (v - centre) * (p.1 - mean)).sum::<f64>() / over;
        e.iter().zip(q).map(|(v, p)| (p.1 - mean - a * (v - centre)).powi(2)).sum::<f64>()
    };
    (5..=1200).map(|i| 0.01 * f64::from(i)).min_by(|a, b| left(*a).total_cmp(&left(*b))).expect("rates")
}

/// The growth over `w` in a flight: from `span` before the first tick whose bank has gone
/// `departs` to the left in that time, every 0.05 s.
fn windowed(flight: &[Sample], w: &Window) -> Option<f64> {
    let back = (w.span / PHYSICS_DT).round() as usize;
    let end = (back..flight.len()).find(|&i| (flight[i - back].phi - flight[i].phi) / DEG >= w.departs)?;
    let samples: Vec<(f64, f64)> =
        flight[end - back..=end].iter().step_by(6).map(|x| (x.t, x.phi / DEG)).collect();
    Some(growth_rate(&samples))
}

#[test]
#[ignore = "the diagnosis's D7, reported only: by hand, in release, once, after its review"]
fn d7_the_two_real_drops_flown() {
    let env = env();
    let (h, _) = the_copy(&the_harness()).expect("the copy builds");
    println!("D7: the F 172N's copy through flights 5's and 13b's entries; growth of bank = b0 + A e^(λt)");
    for d in &DROPS {
        println!("\n==== {} ====", d.id);
        let stall = match stall_speed(&h, &env, d) {
            Ok(v) => v,
            Err(e) => {
                println!("no result: {e}");
                continue;
            }
        };
        println!(
            "the model's static stall speed {stall:.1} kt EAS, the real drop's {:.1} kt IAS",
            d.stall_kt
        );
        let mut calls = vec![];
        for (name, speed, shift) in [
            ("as plotted", 1.0, 0.0),
            ("the holds let go 0.5 s sooner", 1.0, -0.5),
            ("the holds let go 0.5 s later", 1.0, 0.5),
            ("3% slower", 0.97, 0.0),
            ("3% faster", 1.03, 0.0),
        ] {
            let (scale, release) = (speed * stall / d.stall_kt, d.release + shift);
            println!("\n-- {name} --");
            let (flight, end) = match drop_flight(&h, &env, d, scale, release, |_| false) {
                Ok(v) => v,
                Err(e) => {
                    println!("left out: no result: {e}");
                    continue;
                }
            };
            println!("     t   EAS     α     β     φ     p  warn");
            for x in flight.iter().step_by(30).filter(|x| x.t >= release - 3.0) {
                println!(
                    "{:6.2} {:5.1} {:5.1} {:5.1} {:5.1} {:5.1} {:5.2}",
                    x.t,
                    x.eas / KT,
                    x.alpha / DEG,
                    x.beta / DEG,
                    x.phi / DEG,
                    x.p / DEG,
                    x.warning
                );
            }
            let at = flight.iter().find(|x| x.t >= release - 1e-9).expect("the release is flown");
            let want = plotted(d.plotted, at.t);
            let off = [at.eas / KT - scale * want[1], at.phi / DEG - want[2], at.beta / DEG - want[3]];
            println!(
                "at the release: {:+.1} kt, {:+.1}° of bank and {:+.1}° of sideslip from the plot; then {end:?}",
                off[0], off[1], off[2]
            );
            if off.iter().zip(NEAR).any(|(v, near)| v.abs() > near) {
                println!("left out: not near enough to the plot");
                continue;
            }
            match end {
                End::Left => {
                    let rates = d.windows.map(|w| windowed(&flight, &w).expect("it departed"));
                    for (w, rate) in d.windows.iter().zip(rates) {
                        println!(
                            "{:.1}° in {} s: growing at {rate:.2} per second, the real one's most {}",
                            w.departs, w.span, w.most
                        );
                    }
                    let over = d.windows.iter().zip(rates).filter(|(w, rate)| *rate > w.most).count();
                    calls.push(["not too fast", "over in one window only", "too fast"][over]);
                }
                End::Waited => {
                    println!("it doesn't drop a wing by {WAITED_S} s after the real stick goes forward");
                    calls.push("not too fast");
                }
                _ => println!("left out: it doesn't drop the wing the real one did"),
            }
        }
        let same = calls.first().filter(|c| calls.len() >= 3 && calls.iter().all(|x| x == *c));
        println!(
            "\n{}: {} of 5 compared; {}",
            d.id,
            calls.len(),
            match same {
                Some(call) => format!("all {call}"),
                None => format!("no single answer: {calls:?}"),
            }
        );
    }
}

/// The fit gives the real curves the rates in the note, over both windows.
#[test]
fn the_real_drops_growth() {
    // The bank every 0.05 s from the vector curves: flight 5 from 8.0 s, 13b from 36.0 s.
    let real: [&[f64]; 2] = [
        &[
            -9.8, -9.8, -9.8, -9.8, -9.8, -11.3, -11.3, -11.3, -11.3, -11.3, -11.3, -11.3, -12.1, -12.7,
            -12.7, -12.7, -12.7, -13.0, -14.1, -14.1, -14.8, -15.8, -16.9, -18.4, -19.9, -20.1, -21.8, -23.3,
            -25.0, -26.7, -28.4,
        ],
        &[
            46.5, 46.4, 46.4, 46.4, 46.4, 46.4, 46.4, 46.4, 46.4, 46.4, 46.4, 45.9, 45.4, 45.5, 45.5, 45.4,
            45.4, 45.1, 44.7, 44.1, 43.5, 42.9, 42.4, 41.5, 40.6, 39.5, 38.3, 37.1, 35.9, 34.2, 32.5, 31.1,
            29.7, 28.1, 26.3, 24.0,
        ],
    ];
    for ((d, bank), rates) in DROPS.iter().zip(real).zip([[2.36, 2.60], [2.24, 2.94]]) {
        for (w, rate) in d.windows.iter().zip(rates) {
            let n = (w.span / 0.05).round() as usize;
            let q: Vec<(f64, f64)> = (0..=n).map(|i| (0.05 * i as f64, bank[i])).collect();
            assert!((bank[0] - bank[n] - w.departs).abs() < 0.2, "{}: {}", d.id, bank[0] - bank[n]);
            let own = growth_rate(&q);
            assert!((own - rate).abs() < 0.021 && own < w.most, "{}: {own} against {rate}", d.id);
        }
    }
    // And an exponential its own.
    let q: Vec<(f64, f64)> =
        (0..30).map(|i| (0.05 * f64::from(i), -8.0 - (0.15 * f64::from(i)).exp())).collect();
    assert!((growth_rate(&q) - 3.0).abs() < 0.011);
}

/// D7's holds keep near the plot before the stall: each entry is flown 10% faster than run 125's
/// stall speed scaled to its weight gives, and stopped at the release or at the warning's onset,
/// before anything D7 reads.
#[test]
fn d7_s_entries_follow_the_plot() {
    let env = env();
    let (h, _) = the_copy(&the_harness()).expect("the copy builds");
    for d in &DROPS {
        // Run 125's S1: 54.5 kt at 1,157 kg, 1 g and idle.
        let stall = 54.5 * (905.0 / 1157.0 * d.load).sqrt();
        let scale = 1.1 * stall / d.stall_kt;
        let (flight, end) =
            drop_flight(&h, &env, d, scale, d.release, |x| x.warning > 0.0 || x.t >= d.release - 1e-9)
                .expect("flies");
        let x = flight[flight.len() - 1];
        let want = plotted(d.plotted, x.t);
        let off = [x.eas / KT - scale * want[1], x.phi / DEG - want[2], x.beta / DEG - want[3]];
        println!("{}: {end:?} at {:.2} s, off by {off:.1?}", d.id, x.t);
        assert_eq!(end, End::Stopped, "{}", d.id);
        assert!(x.t > d.release - 3.0, "{}: the warning at {:.2} s", d.id, x.t);
        assert!(off.iter().zip(NEAR).all(|(v, near)| v.abs() <= near), "{}: {off:?}", d.id);
    }
}

#[test]
fn the_plot_reads_between_its_moments() {
    let rows = DROPS[0].plotted;
    assert_eq!(plotted(rows, -1.0), rows[0]);
    assert_eq!(plotted(rows, 8.25), rows[9]);
    assert!((plotted(rows, 0.5)[1] - 55.6).abs() < 1e-9);
    assert_eq!(plotted(rows, 20.0), rows[rows.len() - 1]);
    assert!(DROPS.iter().all(|d| d.plotted.windows(2).all(|w| w[0][0] < w[1][0])));
}

/// The pilot's constants are gate 7's, line for line.
#[test]
fn the_pilot_is_gate_7_s() {
    let (own, gate7) = (include_str!("spin_diagnosis.rs"), include_str!("gate7.rs"));
    for name in ["K_PHI", "K_P", "K_BETA", "RAMP_PER_S", "SETTLE_S"] {
        let line = |text: &'static str| text.lines().find(|l| l.starts_with(&format!("const {name}: ")));
        assert!(line(own).is_some() && line(own) == line(gate7), "{name}");
    }
}

/// The replay and its flight on, with nothing set, are run 125's own P1 to P4, at every line of
/// its history from the rudder's start to 45° of bank or 8 s.
/// Run 125 is older than the second profile revision, so its four tables are left out.
#[test]
fn the_replay_is_run_125_s() {
    let text = include_str!("../../../../docs/design/m7-strip-runs/125-revision-gate-7-r1.txt");
    let (h, env) = (harness(without_them), env());
    for (fuel, pair) in [(FULL_FUEL, ["P1", "P2"]), (LIGHT_FUEL, ["P3", "P4"])] {
        let r = replay(&h, &env, fuel);
        for (id, side) in pair.into_iter().zip([-1.0, 1.0]) {
            let history: Vec<Vec<&str>> = text
                .lines()
                .skip_while(|l| *l != format!("== {id} =="))
                .skip(2)
                .take_while(|l| !l.is_empty())
                .map(|l| l.split_whitespace().collect())
                .collect();
            let start = r.ticks.last().expect("the replay has ticks").1.clone();
            let mut compared = 0;
            for x in fly_on(&h, &env, &r, start, side).expect("flies") {
                let t = format!("{:.2}", x.t);
                let on_the_half = (x.t * 2.0 - (x.t * 2.0).round()).abs() < 1e-6;
                let Some(line) = history.iter().find(|l| on_the_half && l[0] == t) else { continue };
                let own = [
                    format!("{:.2}", x.eas / KT),
                    format!("{:.2}", x.phi / DEG),
                    format!("{:.1}", x.p / DEG),
                    format!("{:.1}", x.r / DEG),
                ];
                assert_eq!(
                    own.each_ref().map(|v| v.as_str()),
                    [line[1], line[4], line[6], line[8]],
                    "{id} at {t}"
                );
                compared += 1;
            }
            assert!(compared >= 3, "{id}: only {compared} lines compared");
        }
    }
}

/// D6's replay is run 13's flight, on the entry that recovers soonest of the two that stopped.
#[test]
fn a_watched_entry_is_run_13_s() {
    let (h, _) = the_copy(&harness(without_them)).expect("the copy builds");
    let entry = ENTRIES.iter().find(|e| e.number == 48).expect("the entry");
    let (mut out, mut seen) = (String::new(), 0);
    let mut watch = |_: &Flight, _: &Sample, _: &Controls, _: Phase| seen += 1;
    let flown = spin_entries::fly(&h, &env(), entry, false, &mut out, None, Some(&mut watch));
    run_13_s(entry, false, flown, &out);
    assert!(seen > 0);
}

/// The static reads at α 4°, below the sweeps: the wing damps the roll, either aileron rolls its
/// own way and the differential's rolls less, and the strips add up to the wing's.
#[test]
fn the_static_reads_at_4_degrees() {
    let env = env();
    for (name, h, fuel) in loadings() {
        let mut sc = h.scratch();
        let x = still(&h, &env, &base(&h, &env, fuel, 0.0), &STEADY, 4.0 * DEG).expect("evaluates");
        assert!((500.0..1000.0).contains(&x.s.rpm), "{name}: {} rpm", x.s.rpm);
        let d = damping(&h, &env, &x, &mut sc).expect("evaluates");
        assert!(d.slope.iter().chain(&d.growth).flatten().all(|v| *v < 0.0), "{name}: damped");
        let mut wing = |p_hat: f64| {
            let r = rolling(&h, &env, &x, p_hat, true, &mut sc).expect("evaluates");
            r.parts[WING][0] / (qs(&h.a, &r.f) * h.a.wing_span)
        };
        let whole = (wing(P_HATS[0]) - wing(-P_HATS[0])) / (2.0 * P_HATS[0]);
        let strips: f64 =
            by_strip(&h, &env, &x, &mut sc).expect("evaluates").iter().map(|(_, slope)| slope).sum();
        assert!((whole - strips).abs() < 1e-9, "{name}: {whole} against {strips}");
        for a in [-1.0, 1.0] {
            let mut roll = |model: &Harness| {
                let mut s = x.s.clone();
                s.surfaces[1] = a * h.a.limits.aileron;
                let c = Controls { aileron: a, ..x.c };
                let r = strips_read(model, &env, &s, &c, Downwash::Lagged(&x.memory), &mut sc);
                a * r.expect("evaluates").f.moment[0]
            };
            let (same, less) = (roll(&with_same(&h)), roll(&with_differential(&h, a)));
            assert!(0.0 < less && less < same, "{name}, aileron {a}: {same} and {less}");
        }
    }
}

/// The two drops' conditions at α 4°, below the sweeps: the state holds what it's given, the
/// propeller turns faster than at idle, and the roll is damped.
#[test]
fn the_drops_conditions_hold() {
    let env = env();
    let (h, _) = the_copy(&the_harness()).expect("the copy builds");
    for (name, air) in dropped() {
        let from = base(&h, &env, spin_entries::FUEL_KG, air.altitude_ft);
        let x = still(&h, &env, &from, &air, 4.0 * DEG).expect("evaluates");
        let idle = still(&h, &env, &from, &Air { throttle: 0.0, ..air }, 4.0 * DEG).expect("evaluates");
        assert!(x.s.rpm > idle.s.rpm + 300.0, "{name}: {} and {} rpm", x.s.rpm, idle.s.rpm);
        let flight = Flight { state: x.s.clone(), memory: x.memory.clone() };
        let mut e = Engine { h: &h, model: Model::Strips, flight, tick: h.scratch(), look: h.scratch() };
        let seen = e.observe(&env, &x.c, 0.0).expect("observes");
        for (what, got, want) in [
            ("EAS", seen.eas / KT, air.eas_kt),
            ("α", seen.alpha / DEG, 4.0),
            ("β", seen.beta, air.beta),
            ("p", seen.p, air.rates[0]),
            ("q", seen.q, air.rates[1]),
            ("r", seen.r, air.rates[2]),
            ("height", seen.altitude / 0.3048 / 1e3, air.altitude_ft / 1e3),
        ] {
            assert!((got - want).abs() < 1e-6, "{name}, {what}: {got} against {want}");
        }
        let d = damping(&h, &env, &x, &mut h.scratch()).expect("evaluates");
        assert!(d.slope.iter().flatten().all(|v| *v < 0.0), "{name}: damped");
    }
}

/// Setting the bank moves only the bank, the roll rate and the path: setting them to what they
/// were gives the flight back.
#[test]
fn the_bank_is_set_alone() {
    let (h, env) = (the_harness(), env());
    let flight = base(&h, &env, LIGHT_FUEL, 0.0);
    let c = Controls { throttle: 0.0, ..vfs_core::types::neutral_controls() };
    let observe = |flight: Flight| {
        let mut e = Engine { h: &h, model: Model::Strips, flight, tick: h.scratch(), look: h.scratch() };
        e.observe(&env, &c, 0.0).expect("observes")
    };
    let was = observe(flight.clone());
    for (phi, p) in [(-4.0, -2.0), (0.0, 0.0), (2.0, 2.0)] {
        let x = observe(banked(&flight, phi * DEG, p * DEG));
        for (name, got, want) in [
            ("the bank", x.phi, phi * DEG),
            ("p", x.p, p * DEG),
            ("θ", x.theta, was.theta),
            ("α", x.alpha, was.alpha),
            ("β", x.beta, was.beta),
            ("q", x.q, was.q),
            ("r", x.r, was.r),
            ("EAS", x.eas, was.eas),
        ] {
            assert!((got - want).abs() < 1e-9, "{name}: {got} against {want}");
        }
    }
}

/// The copies' travels: only the rudder's, or only one aileron's, and nothing else.
#[test]
fn the_copies_change_one_travel() {
    let h = the_harness();
    let travels = |h: &Harness| -> Vec<(usize, StripControl, f64, f64)> {
        [WING, TAIL, FIN]
            .into_iter()
            .flat_map(|k| h.p.systems[k].controls.iter().map(move |c| (k, c)))
            .map(|(k, c)| (k, c.kind, c.deflection_per_command, c.angle_per_command))
            .collect()
    };
    let own = travels(&h);
    let differ = |copy: &Harness| -> Vec<(StripControl, f64, f64)> {
        own.iter()
            .zip(travels(copy))
            .filter(|(a, b)| **a != *b)
            .map(|(a, b)| (a.1, b.2 / DEG, (b.3 / a.3) / (b.2 / a.2)))
            .collect()
    };
    assert!(differ(&with_same(&h)).is_empty());
    let [(kind, travel, ratio)] = differ(&with_25_degrees(&h))[..] else { panic!("one control") };
    assert!(
        kind == StripControl::Rudder && (travel.abs() - 25.0).abs() < 1e-9 && (ratio - 1.0).abs() < 1e-12
    );
    for sign in [-1.0, 1.0] {
        let copy = with_differential(&h, sign);
        let [(kind, travel, ratio)] = differ(&copy)[..] else { panic!("one control") };
        assert!(kind == StripControl::Aileron && (ratio - 1.0).abs() < 1e-12);
        assert!((travel * sign - 15.0).abs() < 1e-9, "{travel}° at {sign}: down is positive");
    }
}

#[test]
fn the_flip_bank_reads() {
    let rows = |ways: [f64; 4]| [-1.0, 0.0, 2.0, 4.0].into_iter().zip(ways).collect::<Vec<_>>();
    let read = |ways| (flip(&rows(ways)), under_two(&rows(ways)));
    assert_eq!(read([1.0, 1.0, -1.0, -1.0]), ("between 0° and 2°".into(), true));
    assert_eq!(read([1.0, 1.0, 1.0, -1.0]), ("between 2° and 4°".into(), false));
    assert_eq!(read([1.0; 4]), ("over 4°: the rudder never loses".into(), false));
    assert_eq!(read([-1.0; 4]), ("under -1°: the rudder always loses".into(), true));
    assert_eq!(
        read([1.0, -1.0, 1.0, -1.0]).0,
        "not one bank: it first loses at 0°, and not at every bank past it"
    );
    assert_eq!(crossing(&[[8.0, -0.4, 7.0], [9.0, 0.4, 8.0]]), Some((8.5, 7.5)));
    assert_eq!(crossing(&[[8.0, -0.4, 7.0], [9.0, -0.1, 8.0]]), None);
}

/// When each of the 20 entries leaves the stall: the first time after the recovery began from
/// which α stays under 15° for as long as the recovery lasts, and at least a second. Run 72 counted
/// it this way (m7-wing-in-the-turn.md). It's reported beside the stop's rule, not in its place.
#[test]
#[ignore = "the 20 entries' time out of the stall, reported only: by hand, in release, once"]
fn the_entries_out_of_the_stall() {
    let (h, env) = (the_copy(&the_harness()).unwrap().0, env());
    println!("entry: ends as (the F 172N); out of the stall after, the stop after; at the recovery's end");
    let (mut never, mut stopless, mut agree) = (0, 0, 0);
    for entry in &ENTRIES {
        for right in [false, true] {
            let mut samples = Vec::<Sample>::new();
            let mut stopped = None::<f64>;
            let mut watch = |_: &Flight, x: &Sample, _: &Controls, phase: Phase| match phase {
                Phase::Recover => samples.push(*x),
                Phase::PullOut => {
                    stopped.get_or_insert(x.t);
                }
                _ => {}
            };
            let flown = spin_entries::fly(&h, &env, entry, right, &mut String::new(), None, Some(&mut watch));
            let recorded = entry.recorded[usize::from(right)];
            agree += u32::from(matches!(flown, Ok(s) if s == recorded));
            let state = flown.map_or("no result".into(), |s| format!("{s:?}"));
            let name = format!("{}{}", entry.number, if right { 'b' } else { 'a' });
            let (Some(from), Some(end)) = (samples.first(), samples.last()) else {
                println!("{name}: {state} (the F 172N {recorded:?}), no recovery");
                continue;
            };
            let out = out_of_the_stall(samples.iter().map(|x| (x.t, x.alpha))).map(|t| t - from.t);
            never += u32::from(out.is_none());
            stopless += u32::from(stopped.is_none());
            let word = |t: Option<f64>| t.map_or("never".into(), |t| format!("{t:.1} s"));
            println!(
                "{name}: {state} (the F 172N {recorded:?}); {}, {}; {:.1}°, {:.0}°/s, {:.0} kt, {:.0} ft",
                word(out),
                word(stopped.map(|t| t - from.t)),
                end.alpha / DEG,
                end.turn.abs() / DEG,
                end.eas / KT,
                (from.altitude - end.altitude) / 0.3048
            );
        }
    }
    println!("of 20: {never} never leave the stall, {stopless} don't stop, {agree} end as the F 172N's did");
}

/// The time from which α stays under 15° to the end, if that's at least a second before it.
fn out_of_the_stall(samples: impl Iterator<Item = (f64, f64)>) -> Option<f64> {
    let (mut since, mut end) = (None::<f64>, 0.0);
    for (t, alpha) in samples {
        since = if alpha < 15.0 * DEG { since.or(Some(t)) } else { None };
        end = t;
    }
    since.filter(|s| end - s >= 0.99)
}

#[test]
fn the_time_out_of_the_stall_reads() {
    let read =
        |alphas: &[f64]| out_of_the_stall(alphas.iter().enumerate().map(|(i, a)| (0.5 * i as f64, a * DEG)));
    assert_eq!(read(&[40.0, 14.0, 13.0, 12.0]), Some(0.5));
    assert_eq!(read(&[40.0, 14.0, 16.0, 14.0, 13.0, 12.0]), Some(1.5), "back in, it starts again");
    assert_eq!(read(&[40.0, 30.0, 14.0, 13.0]), None, "half a second isn't a second");
    assert_eq!(read(&[14.0, 13.0, 12.0, 15.0]), None);
    assert_eq!(read(&[]), None);
}
