//! What rolls our airplane over in the first three seconds after the rudder, part by part, and its roll
//! from turning beside NASA CR-3097's (docs/design/m7-what-rolls-it.md). Static loads on states already
//! flown, reported only.
use vfs_core::flight_model::{LiftingSurfaceKind, StripControl};
use vfs_core::math::norm;

use super::super::evaluate::{Commands, Downwash};
use super::super::explore7::{qs, strips_read, with_air, with_rates};
use super::super::geometry::WING;
use super::super::rotary::{at_the_tunnels_scale, held_beside};
use super::script2::{Stage, TRIALS, fly_2};
use super::skid::{moved, rates};
use super::*;

const RUN_213: &str =
    include_str!("../../../../../docs/design/m7-strip-runs/213-revision-2-second-script.txt");
/// Both entries turn left.
const LEFT: f64 = -1.0;
const EVERY_S: f64 = 0.1;
const FOR_S: f64 = 3.0;
const NAMES: [&str; 9] = [
    "the torque",
    "the ailerons",
    "the rudder",
    "the roll rate",
    "the yaw rate",
    "the sideslip",
    "the propeller",
    "left over",
    "the stall",
];

/// `h` with the straight wing, and with ailerons that leave its greatest lift alone.
fn on_the_straight_wing(h: &Harness) -> Harness {
    let i = h.p.systems[WING].strips[0].polar;
    assert!(h.p.systems[WING].strips.iter().all(|s| s.polar == i), "one section");
    let mut d = h.d.clone();
    let wings = d.surfaces.iter_mut().filter(|s| s.kind == LiftingSurfaceKind::Wing);
    for c in wings.flat_map(|s| &mut s.controls).filter(|c| c.control == StripControl::Aileron) {
        c.lift_limit_change.clear();
    }
    let mut out = Harness::new(h.a.clone(), d).expect("the harness builds");
    (out.settings, out.propeller) = (h.settings, h.propeller);
    out.p.polars[i].straighten(10.0 * DEG, 45.0 * DEG);
    out
}

/// Entry `number`'s left one flown by the second script, its text run 213's, then flown again on its own
/// commands and stopped every [`EVERY_S`] from the rudder's start.
pub(super) fn states(h: &Harness, env: &EnvironmentSnapshot, number: u32) -> Vec<(Flight, Controls, Sample)> {
    let (entry, trial) = ENTRIES.iter().zip(&TRIALS).find(|(e, _)| e.number == number).expect("its entry");
    let (mut out, mut ticks) = (String::new(), vec![]);
    let mut look = |x: &Sample, c: &Controls, stage: Stage, _: f64| {
        ticks.push((*x, *c, stage));
        false
    };
    fly_2(h, env, (entry, trial), false, &mut out, &mut look).expect("it flies");
    let name = format!("{number}a, ");
    let own = RUN_213.split("\n\n").find(|t| t.trim_start().starts_with(&name)).expect("run 213's");
    let own = own.trim_start().split_once('\n').expect("its lines").1;
    assert_eq!(out.trim_end(), own.trim_end(), "{number}a isn't run 213's");

    let from = ticks.iter().position(|t| t.2 == Stage::Hold).expect("the rudder starts");
    let Start { mut flight, .. } = start(h, env, entry).expect("it starts");
    let (every, last) = ((EVERY_S / PHYSICS_DT).round() as usize, (FOR_S / PHYSICS_DT).round() as usize);
    let (mut sc, mut states) = (h.scratch(), vec![]);
    for (k, &(x, c, _)) in ticks.iter().enumerate().take(from + last + 1) {
        if k > 0 {
            flight = h.tick(env, &flight, &c, &mut sc, PHYSICS_DT).expect("ticks");
        }
        if k >= from && (k - from).is_multiple_of(every) {
            states.push((flight.clone(), c, x));
        }
    }
    states
}

/// C_l by [`NAMES`], toward the turn, and the wing strips past their stall on the left and the right.
struct Split {
    all: f64,
    by: [f64; 9],
    stalled: [usize; 2],
    /// The greatest α_e on the straight wing, °: its line ends at 45.
    steepest: f64,
    /// q S b, N m.
    qsb: f64,
}

/// `real`, `line` (the same on the straight wing) and `line` with a propeller that does nothing, at one state.
fn split(
    [real, line, still]: [&Harness; 3],
    env: &EnvironmentSnapshot,
    (flight, c, x): &(Flight, Controls, Sample),
) -> Split {
    let (s, memory) = (&flight.state, || Downwash::Lagged(&flight.memory));
    let read = |h: &Harness, s: &SimulationState| {
        let mut sc = h.scratch();
        let r = strips_read(h, env, s, c, memory(), &mut sc).expect("evaluates");
        let qsb = qs(&h.a, &r.f) * h.a.wing_span;
        let mut stalled = [0; 2];
        let mut steepest = 0.0f64;
        let strips = h.p.systems[WING].strips.iter();
        for ((strip, r), terms) in strips.zip(&sc.work[WING].records).zip(&sc.work[WING].terms) {
            let past = r.alpha_e > h.p.polars[strip.polar].alpha_max + terms.angle_shift;
            stalled[usize::from(strip.reference[1] > 0.0)] += usize::from(past);
            steepest = steepest.max(r.alpha_e.abs() / DEG);
        }
        // The torque is the rest's, and every harness here has the same one at one state.
        (LEFT * (r.f.moment[0] - r.parts[4][0]) / qsb, LEFT * r.parts[4][0] / qsb, stalled, steepest, qsb)
    };
    let (air, torque, stalled, _, qsb) = read(real, s);
    let (whole, _, _, steepest, _) = read(line, s);
    let ([p, q, r], tas) = (rates(s), norm(s.velocity));
    let part = |h: &Harness, s: SimulationState| whole - read(h, &s).0;
    let parts = [
        part(line, moved(s, 1, 0.0)),
        part(line, moved(s, 2, 0.0)),
        part(line, with_rates(s, [0.0, q, r])),
        part(line, with_rates(s, [p, q, 0.0])),
        part(line, with_air(s, tas, x.alpha, 0.0, rates(s))),
        part(still, s.clone()),
    ];
    let mut by = [0.0; 9];
    by[0] = torque;
    by[1..7].copy_from_slice(&parts);
    by[7] = whole - parts.iter().sum::<f64>();
    by[8] = air - whole;
    Split { all: air + torque, by, stalled, steepest, qsb }
}

#[test]
#[ignore = "what rolls 44a and 40a over, part by part, reported only: by hand, in release, once"]
fn what_rolls_it_over() {
    let env = env();
    let (real, _) = the_copy(&the_harness()).expect("the copy builds");
    let line = on_the_straight_wing(&real);
    let mut still = on_the_straight_wing(&real);
    still.propeller = [0.0; 2];
    println!("C_l toward the turn, times 10,000, about the CG, body axes");
    for number in [44, 40] {
        println!(
            "\n==== {number}a\n   t     α     β   bank     p     r   kt  stalled |   all | {}",
            NAMES.join(" | ")
        );
        let rows: Vec<_> = states(&real, &env, number)
            .into_iter()
            .map(|at| {
                let x = split([&real, &line, &still], &env, &at);
                let inertia = mass_properties(&real.a, at.0.state.fuel).inertia[0];
                (at, x, inertia)
            })
            .collect();
        for (k, ((flight, _, at), x, _)) in rows.iter().enumerate() {
            let [p, _, r] = rates(&flight.state).map(|v| LEFT * v / DEG);
            let by: Vec<_> = x.by.iter().map(|v| format!("{:+5.0}", 1e4 * v)).collect();
            println!(
                "{:4.1} {:5.1} {:5.1} {:6.1} {p:5.1} {r:5.1} {:4.1}  {:2} {:2}{} | {:+5.0} | {}",
                EVERY_S * k as f64,
                at.alpha / DEG,
                at.beta / DEG,
                LEFT * at.phi / DEG,
                at.eas / KT,
                x.stalled[0],
                x.stalled[1],
                if x.steepest > 45.0 { " past the line" } else { "" },
                1e4 * x.all,
                by.join(" ")
            );
        }
        println!(
            "  added up, °/s of roll toward the turn: what each would have given by itself, and its share of the pushes"
        );
        for seconds in [1.0, 2.0, FOR_S] {
            let n = (seconds / EVERY_S).round() as usize;
            let sum = |of: &dyn Fn(&Split) -> f64| -> f64 {
                let at = |k: usize| of(&rows[k].1) * rows[k].1.qsb / rows[k].2;
                (0..n).map(|k| 0.5 * EVERY_S * (at(k) + at(k + 1))).sum::<f64>() / DEG
            };
            let by: Vec<f64> = (0..9).map(|i| sum(&|x| x.by[i])).collect();
            let pushes: f64 = by.iter().filter(|v| **v > 0.0).sum();
            let p = |k: usize| LEFT * rates(&rows[k].0.0.state)[0] / DEG;
            println!(
                "  after {seconds:.0} s: all of it {:+.1}, and the airplane's own roll rate changed by {:+.1}",
                sum(&|x| x.all),
                p(n) - p(0)
            );
            for (name, v) in NAMES.iter().zip(&by) {
                let share = if *v > 0.0 {
                    format!(", {:.0}% of the pushes", 100.0 * v / pushes)
                } else {
                    String::new()
                };
                println!("      {name:<14} {v:+7.1}{share}");
            }
        }
    }
}

/// CR-3097's C_l, figure A2, by eye: α, °, then at Ω b/2V 0.12 and 0.19, plus pushing the turn on.
const TURNING: [(f64, [f64; 2]); 8] = [
    (8.0, [-0.049, -0.063]),
    (10.0, [-0.039, -0.038]),
    (12.0, [-0.015, -0.025]),
    (14.0, [0.0, -0.013]),
    (16.0, [0.016, 0.007]),
    (18.0, [0.010, 0.008]),
    (20.0, [0.005, 0.007]),
    (25.0, [0.0, 0.001]),
];
const TURNING_RATES: [f64; 2] = [0.12, 0.19];
/// The spin axis ahead of the center of gravity over half the span, full size, both the report's.
const AHEAD: f64 = 0.99 / (0.5 * 10.9);

#[test]
#[ignore = "our roll from turning beside CR-3097's, reported only: by hand, in release, once"]
fn the_roll_from_turning() {
    let ours = the_harness();
    let theirs = at_the_tunnels_scale(&ours);
    println!(
        "C_l, turning about the wind, plus pushing the turn on: CR-3097's | ours | ours with its section"
    );
    let mut within = 0;
    let mut most = [[f64::MIN; 3]; 2];
    for tenth in (80..=250).step_by(10) {
        let alpha = f64::from(tenth) / 10.0;
        let read = TURNING.iter().find(|t| t.0 == alpha);
        let mut row = format!("  α {alpha:4.1}°:");
        for (j, rate) in TURNING_RATES.into_iter().enumerate() {
            let one = |h: &Harness| {
                let x =
                    held_beside(h, alpha * DEG, -rate * AHEAD, rate, Commands::default(), &mut h.scratch());
                x.expect("a result").moment[0]
            };
            let [a, b] = [one(&ours), one(&theirs)];
            row += &match read {
                Some(t) => format!("  Ω b/2V {rate}: {:+.3} | {a:+.4} | {b:+.4}", t.1[j]),
                None => format!("  Ω b/2V {rate}:    -   | {a:+.4} | {b:+.4}"),
            };
            for (k, v) in [read.map_or(f64::MIN, |t| t.1[j]), a, b].into_iter().enumerate() {
                most[j][k] = most[j][k].max(v);
            }
            within += usize::from(read.is_some_and(|t| (t.1[j] - b).abs() <= 0.012));
        }
        println!("{row}");
    }
    for (rate, m) in TURNING_RATES.iter().zip(most) {
        println!("  the strongest push at {rate}: {:+.3} | {:+.4} | {:+.4}", m[0], m[1], m[2]);
    }
    println!("  with its section, within 0.012 of the read at {within} of 16");
}

/// The straight wing is the real one where the flow is attached, its line and its drag are the section's
/// own past that, and nothing but the wing's section and the ailerons' limits changes.
#[test]
fn the_straight_wing_only_loses_its_stall() {
    let real = the_harness();
    let line = on_the_straight_wing(&real);
    let i = real.p.systems[WING].strips[0].polar;
    let (a, b) = (&real.p.polars[i], &line.p.polars[i]);
    for deg in [-8.0, -4.0, 0.0, 6.0, 8.0] {
        assert_eq!(a.at(deg * DEG), b.at(deg * DEG), "{deg}");
    }
    // Between the last node inside 10° and the next one the two part, by a thousandth or so.
    for deg in [-10.0, 10.0] {
        assert!((a.at(deg * DEG).cl - b.at(deg * DEG).cl).abs() < 2e-3, "{deg}");
    }
    assert_eq!((a.lift_slope, a.alpha_zero_lift), (b.lift_slope, b.alpha_zero_lift));
    let ten = a.at(10.0 * DEG);
    for deg in [12.0, 16.0, 20.0, 40.0] {
        let on = b.at(deg * DEG);
        assert!((on.cl - ten.cl - a.lift_slope * (deg - 10.0) * DEG).abs() < 1e-3, "{deg}: {}", on.cl);
        assert!((on.cd - ten.cd).abs() < 1e-3 && on.cl > a.at(deg * DEG).cl, "{deg}");
    }
    let mut back = line.d.clone();
    for (new, old) in back.surfaces.iter_mut().zip(&real.d.surfaces) {
        if old.kind == LiftingSurfaceKind::Wing {
            new.controls.clone_from(&old.controls);
        }
    }
    assert!(back == real.d, "nothing else");
}
