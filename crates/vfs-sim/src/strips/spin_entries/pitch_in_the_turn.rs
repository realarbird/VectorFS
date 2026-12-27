//! Why our nose doesn't drop harder in a turn (docs/design/m7-pitch-in-the-turn.md): C_m by part
//! against NASA CR-3097's, and P3's loads, as they are and with a stalled strip feeling the whole
//! wind. Static and reported only.
use vfs_core::math::{add, dot};

use super::super::evaluate::whole_wind::{ON, ONCOMING, SEEN, Seen, TRUE_ANGLE, share};
use super::super::evaluate::{Commands, Downwash, Scratch};
use super::super::geometry::{FIN, TAIL, WING};
use super::super::rotary::{held, their_fin, their_pitch};
use super::skid::{loads, moved, print_loads, the_p3};
use super::*;

/// Figure A63, the horizontal tail off: C_m not turning, at Ω b/2V 0.45, and at the last rate of
/// [`last`]; the mean of the two directions.
const TAIL_OFF: [(f64, [f64; 3]); 8] = [
    (30.0, [-0.112, -0.18, -0.36]),
    (40.0, [-0.139, -0.20, -0.365]),
    (50.0, [-0.194, -0.26, -0.465]),
    (55.0, [-0.226, -0.286, -0.478]),
    (60.0, [-0.263, -0.322, -0.515]),
    (70.0, [-0.334, -0.43, -0.55]),
    (80.0, [-0.387, -0.465, -0.574]),
    (90.0, [-0.437, -0.548, -0.68]),
];
/// Figure A3 at 0.75, where the tail-off chart stops from 70°.
const WHOLE_AT_075: [(f64, f64); 3] = [(70.0, -1.43), (80.0, -1.514), (90.0, -1.64)];

fn last(alpha: f64) -> f64 {
    if alpha < 65.0 { 0.85 } else { 0.75 }
}

/// `run` with the trial rule on `which` of the wing, the tail and the fin, on this thread.
fn ruled<R>(which: [bool; 3], run: impl FnOnce() -> R) -> R {
    ON.with(|on| on.set(which));
    let out = run();
    ON.with(|on| on.set([false; 3]));
    out
}

const RULES: [(&str, [bool; 3]); 5] = [
    ("as it is", [false; 3]),
    ("the tail", [false, true, false]),
    ("the fin", [false, false, true]),
    ("the wing", [true, false, false]),
    ("all three", [true; 3]),
];

/// How many of each surface's strips the rule has come in on partly, and wholly.
fn came_in(h: &Harness, sc: &Scratch) -> String {
    let of = |k: usize| {
        let strips = sc.work[k].records.iter().zip(&sc.work[k].terms).zip(&h.p.systems[k].strips);
        let shares: Vec<f64> =
            strips.map(|((r, t), strip)| share(r.alpha_e, &h.p.polars[strip.polar], t)).collect();
        let partly = shares.iter().filter(|s| **s > 0.0 && **s < 1.0).count();
        format!("{partly}+{}/{}", shares.iter().filter(|s| **s >= 1.0).count(), shares.len())
    };
    format!("wing {} tail {} fin {}", of(WING), of(TAIL), of(FIN))
}

#[test]
#[ignore = "the pitch in the turn, reported only: by hand, in release, once"]
fn our_pitch_in_the_turn() {
    report();
}

/// Figure A61 less A67, the fin with the tailplane off: C_n at Ω b/2V 0.45, and at 0.85 to 55° and
/// 0.75 from 60°.
const FIN_ALONE: [(f64, [f64; 2]); 8] = [
    (30.0, [-0.010, -0.0285]),
    (40.0, [-0.0165, -0.040]),
    (50.0, [-0.0235, -0.057]),
    (55.0, [-0.0275, -0.064]),
    (60.0, [-0.034, -0.0635]),
    (70.0, [-0.0405, -0.0575]),
    (80.0, [-0.0325, -0.054]),
    (90.0, [-0.0325, -0.059]),
];

#[test]
#[ignore = "the pitch in the turn with the true angle's rule, reported only: by hand, in release, once"]
fn our_pitch_in_the_turn_at_the_true_angle() {
    TRUE_ANGLE.with(|on| on.set(true));
    report();
    println!("\nD: the fin's C_n: ours as it is | with the rule | the tunnel's with its tailplane off");
    let h = the_harness();
    let mut sc = h.scratch();
    for (alpha, theirs) in FIN_ALONE {
        let fast = if alpha < 57.0 { 0.85 } else { 0.75 };
        let row = [0.45, fast].into_iter().zip(theirs).map(|(rate, t)| {
            let mut of = |which| {
                let x = ruled(which, || held(&h, alpha * DEG, rate, Commands::default(), &mut sc));
                x.expect("evaluates").yaw[FIN]
            };
            format!("at {rate:.2} {:+.4} | {:+.4} | {t:+.4}", of([false; 3]), of([true; 3]))
        });
        println!("  α {alpha}: {}", row.collect::<Vec<_>>().join("   "));
    }
    println!("\nE: the wing's growth in C_m over its growth in C_N, from no rotation");
    for (alpha, _) in TAIL_OFF {
        let mut of =
            |rate: f64| held(&h, alpha * DEG, rate, Commands::default(), &mut sc).expect("evaluates");
        let (rest, turning) = (of(0.0), of(last(alpha)));
        let (m, n) = (turning.pitch[WING] - rest.pitch[WING], turning.wing_normal - rest.wing_normal);
        println!("  α {alpha} at {:.2}: C_m {m:+.3}, C_N {n:+.3}: {:.2}", last(alpha), -m / n);
    }
    TRUE_ANGLE.with(|on| on.set(false));
}

/// Diagnostic for the rule's open question: the whole wind's pressure over the part across the span,
/// strip by strip on the tail, from the oncoming wind and with the induced flow in it.
#[test]
#[ignore = "the tail's two pressure ratios, reported only: by hand, in release, once"]
fn the_tail_s_two_winds() {
    let h = the_harness();
    let mut sc = h.scratch();
    println!("the tail, turning: by strip, from the oncoming wind | with the induced flow in it");
    for alpha in [40.0, 50.0, 60.0, 90.0] {
        held(&h, alpha * DEG, last(alpha), Commands::default(), &mut sc).expect("evaluates");
        let ratio = |v: [f64; 3], span: [f64; 3]| {
            let along = dot(v, span);
            dot(v, v) / (dot(v, v) - along * along)
        };
        let strips = sc.work[TAIL].records.iter().zip(&h.p.systems[TAIL].strips);
        let rows: Vec<[f64; 2]> = strips
            .map(|(r, strip)| {
                [ratio(r.onset, strip.span_axis), ratio(add(r.onset, r.induced), strip.span_axis)]
            })
            .collect();
        for (name, j) in [("oncoming", 0), ("with the induced", 1)] {
            let all: Vec<_> = rows.iter().map(|r| format!("{:.2}", r[j])).collect();
            let mean = rows.iter().map(|r| r[j]).sum::<f64>() / rows.len() as f64;
            println!("  α {alpha} at {:.2}, {name:<16} mean {mean:.3}: {}", last(alpha), all.join(" "));
        }
    }
}

/// The rule as offered, on this thread: the true angle and the oncoming wind.
fn as_offered(on: bool) {
    TRUE_ANGLE.with(|x| x.set(on));
    ONCOMING.with(|x| x.set(on));
}

#[test]
#[ignore = "the pitch in the turn with the rule as offered, reported only: by hand, in release, once"]
fn our_pitch_in_the_turn_as_offered() {
    as_offered(true);
    report();
    as_offered(false);
}

/// `run` with the rule on `which`: its result, its evaluations' count and digest, and what they
/// came to.
fn watched<R>(which: [bool; 3], run: impl FnOnce() -> R) -> (R, [u64; 2], Seen) {
    SEEN.with(|s| s.set(Seen::default()));
    let (out, count, digest) = super::super::tap::tapped(|| ruled(which, run));
    (out, [count, digest], SEEN.with(std::cell::Cell::get))
}

/// A name, the surfaces the rule is on, and whether it reads the wind's true angle.
type Arm = (&'static str, [bool; 3], bool);
const NOTHING: Arm = ("1, the rule on nothing", [false; 3], true);
const OFFERED: [Arm; 3] = [
    NOTHING,
    ("2, the rule on the tail", [false, true, false], true),
    ("3, the rule on the tail and the fin", [false, true, true], true),
];
/// The second set: the first rule, at the strip's own angle.
const THE_FIRST: [Arm; 2] = [NOTHING, ("4, the first rule on the tail", [false, true, false], false)];

#[test]
#[ignore = "gate 7's flights with the tail's rule, reported only: by hand, in release, once"]
fn gate_7_s_flights_with_the_tail_s_rule() {
    the_flights(&OFFERED);
}

#[test]
#[ignore = "gate 7's flights with the first rule on the tail, reported only: by hand, in release, once"]
fn gate_7_s_flights_with_the_first_rule() {
    let (h, env) = (before_the_tables(), env());
    let (p3, c) = the_p3(&h, &env);
    ONCOMING.with(|x| x.set(true));
    println!("P3's last state, the first rule on the tail, from the oncoming wind:");
    ruled([false, true, false], || {
        print_loads(&loads(&h, &env, &p3.state, &c, Downwash::Lagged(&p3.memory)));
    });
    ONCOMING.with(|x| x.set(false));
    the_flights(&THE_FIRST);
}

/// Gate 7 revision 1's 27 flights in `arms`, the first with the rule on nothing. Reported only; it
/// fails only if a flight or the handbook's rows should be the same to the bit and aren't.
fn the_flights(arms: &[Arm]) {
    use super::super::fit::{estimates, measured_here, overlaid};
    use super::super::gate7::{Model, flights};
    use super::super::gate7r1::{Record, fly, summary, verdicts};
    type Flown = (Record, [u64; 2], Seen);
    let arm = |&(_, which, true_angle): &Arm| -> Vec<Flown> {
        ONCOMING.with(|x| x.set(true));
        TRUE_ANGLE.with(|x| x.set(true_angle));
        let (h, env) = (before_the_tables(), env());
        flights().iter().map(|spec| watched(which, || fly(&h, &env, Model::Strips, spec))).collect()
    };
    let rows = |which: [bool; 3]| {
        as_offered(true);
        let h = overlaid(crate::handbook::poh_aircraft(), &estimates()).expect("the estimates' harness");
        watched(which, || measured_here(&h).expect("the rows fly"))
    };
    let (flown, digests) = std::thread::scope(|scope| {
        let flown: Vec<_> = arms.iter().map(|a| scope.spawn(move || arm(a))).collect();
        let rows = [[false; 3], [false, true, true]].map(|which| scope.spawn(move || rows(which)));
        let flown: Vec<_> = flown.into_iter().map(|t| t.join().expect("an arm")).collect();
        (flown, rows.map(|t| t.join().expect("the rows")))
    });

    let mut wrong = vec![];
    let same = |a: [u64; 2], b: [u64; 2]| if a == b { "the same to the bit" } else { "not the same" };
    let [(n, off, seen), (_, on, _)] = digests;
    println!(
        "the handbook's {n} rows, the rule off and on the tail and the fin: {}; {} evaluations, past the stall on the tail {} and the fin {}, refused {}",
        same(off, on),
        off[0],
        seen.stalled[TAIL],
        seen.stalled[FIN],
        seen.refused
    );
    if off != on && seen.stalled[TAIL] + seen.stalled[FIN] == 0 {
        wrong.push("the rows".to_owned());
    }
    println!(
        "\neach flight: evaluations; strip evaluations past the stall on the tail, the fin; refused; the largest residual; against arm 1"
    );
    for (i, spec) in flights().iter().enumerate() {
        let (_, first, base) = &flown[0][i];
        for (j, (name, which, _)) in arms.iter().enumerate() {
            let (_, digest, seen) = &flown[j][i];
            println!(
                "  {:<3} arm {}: {:>6}; {:>6} {:>6}; {}; {:.1e}; {}",
                spec.id,
                &name[..1],
                digest[0],
                seen.stalled[TAIL],
                seen.stalled[FIN],
                seen.refused,
                seen.worst,
                same(*first, *digest)
            );
            let ruled: u64 = [TAIL, FIN].into_iter().filter(|&k| which[k]).map(|k| base.stalled[k]).sum();
            if ruled == 0 && first != digest {
                wrong.push(format!("{} in arm {}", spec.id, &name[..1]));
            }
        }
    }
    let records: Vec<Vec<Record>> =
        flown.iter().map(|arm| arm.iter().map(|(r, _, _)| r.clone()).collect()).collect();
    for ((name, ..), arm) in arms.iter().zip(&records) {
        println!("\n==== arm {name}");
        for r in arm {
            print!("{}", summary(r));
        }
        for (item, ok, why) in verdicts(arm) {
            println!("  {item}: {} ({why})", if ok { "holds" } else { "doesn't" });
        }
    }
    for ((name, ..), arm) in arms.iter().zip(&records).skip(1) {
        for r in arm.iter().filter(|r| r.base.id.starts_with('P')) {
            println!("\n== {}, arm {name} ==", r.base.id);
            r.base.history.iter().for_each(|l| println!("{l}"));
        }
    }
    assert!(wrong.is_empty(), "should be the same to the bit and aren't: {wrong:?}");
}

/// Where a handbook row stalls a tail strip, which run 154 didn't expect, and whether the rule moves
/// its answer. Expected before it's run: only in the 1 g stalls, whose search goes past the lift's
/// peak, and no row's answer moves.
#[test]
#[ignore = "the handbook's rows with the tail's rule, by kind, reported only: by hand, in release, once"]
fn where_the_rows_stall_the_tail() {
    use super::super::fit::{each_measured_here, estimates, overlaid};
    as_offered(true);
    let h = overlaid(crate::handbook::poh_aircraft(), &estimates()).expect("the estimates' harness");
    let of = |which| {
        let mut out = vec![];
        SEEN.with(|s| s.set(Seen::default()));
        ruled(which, || {
            each_measured_here(&h, |kind, values| {
                out.push((kind, values, SEEN.with(|s| s.replace(Seen::default())).stalled[TAIL]));
            })
        })
        .expect("the rows fly");
        out
    };
    let (off, on) = (of([false; 3]), of([false, true, false]));
    println!("each condition: tail strip evaluations past the stall with the rule off, on; its answers");
    for ((kind, a, n), (_, b, m)) in off.iter().zip(&on) {
        let most = a.iter().zip(b).map(|(a, b)| ((b - a) / a).abs()).fold(0.0, f64::max);
        let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        let same = if bits(a) == bits(b) {
            "the same to the bit".into()
        } else {
            format!("moved by {most:.1e} of itself")
        };
        println!("  {kind}: {n}, {m}; {same}");
    }
    as_offered(false);
}

fn report() {
    let (h, env) = (before_the_tables(), env());
    let mut sc = h.scratch();
    let neutral = Commands::default();

    println!("A: C_m about the quarter chord, turning clockwise: the tail's share, and the rest's");
    println!(
        "   ours as it is | with the rule on all three | the tunnel's; strips it's come in on, partly+wholly"
    );
    for (alpha, off) in TAIL_OFF {
        let mut whole = their_pitch(alpha);
        if let Some(&(_, at)) = WHOLE_AT_075.iter().find(|w| w.0 == alpha) {
            whole[2] = at;
        }
        let mut first = [[0.0; 2]; 3];
        for (i, rate) in [0.0, 0.45, last(alpha)].into_iter().enumerate() {
            let mut of = |which| {
                let x = ruled(which, || held(&h, alpha * DEG, rate, neutral, &mut sc)).expect("evaluates");
                (x, came_in(&h, &sc))
            };
            let ((is, _), (rule, strips)) = (of([false; 3]), of([true; 3]));
            let theirs = whole[i] - off[i];
            let two = |x: &super::super::rotary::Held| [x.pitch[TAIL], x.moment[1] - x.pitch[TAIL]];
            let now = [two(&is), two(&rule), [theirs, off[i]]];
            if i == 0 {
                first = now;
            }
            println!(
                "  α {alpha} at {rate:.2}: tail {:+.3} | {:+.3} | {:+.3}; rest {:+.3} | {:+.3} | {:+.3}; {strips}",
                now[0][0], now[1][0], now[2][0], now[0][1], now[1][1], now[2][1]
            );
            if i > 0 {
                let grown = |j: usize| now[j][0] / first[j][0];
                let more = |j: usize| now[j][1] - first[j][1];
                println!(
                    "      the tail grows ×{:.2} | ×{:.2} | ×{:.2}; the rest by {:+.3} | {:+.3} | {:+.3}",
                    grown(0),
                    grown(1),
                    grown(2),
                    more(0),
                    more(1),
                    more(2)
                );
                let parts = |x: &super::super::rotary::Held| x.pitch.map(|v| format!("{v:+.3}")).join(" ");
                println!("      wing, tail, fin, body: {} | {}", parts(&is), parts(&rule));
            }
        }
    }

    println!("\nA, the fin's C_n at 0.45, 0.65 and 0.85: ours as it is | with the rule | the tunnel's");
    for (alpha, _) in TAIL_OFF {
        let theirs = their_fin(alpha);
        let row: Vec<_> = [0.45, 0.65, 0.85]
            .into_iter()
            .zip(theirs)
            .map(|(rate, t)| {
                let mut of = |which| {
                    let x = ruled(which, || held(&h, alpha * DEG, rate, neutral, &mut sc));
                    x.expect("evaluates").yaw[FIN]
                };
                format!("{:+.4} | {:+.4} | {t:+.4}", of([false; 3]), of([true; 3]))
            })
            .collect();
        println!("  α {alpha}: {}", row.join("   "));
    }

    println!("\nB: P3's last state, its memory held; it turns left, so a negative C_n drives the turn");
    let (p3, c) = the_p3(&h, &env);
    let at = |s: &SimulationState| loads(&h, &env, s, &c, Downwash::Lagged(&p3.memory));
    let two = |v: &[f64]| v.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(" ");
    let x = at(&p3.state);
    println!("    speed across the span over the whole: the tail's strips {}", two(&x.tail_speed));
    println!("    the fin's {}", two(&x.fin_speed));
    for (name, which) in RULES {
        println!("  the rule on: {name}");
        ruled(which, || print_loads(&at(&p3.state)));
    }
    println!("  the stick (1 is aft), C_m: as it is | the tail | all three");
    let mut ends = vec![];
    for k in -5..=5 {
        let s = moved(&p3.state, 0, 0.2 * f64::from(k) * h.a.limits.elevator);
        let row = [RULES[0].1, RULES[1].1, RULES[4].1].map(|which| ruled(which, || at(&s).all[1]));
        println!("    {:+.1}: {:+.4} | {:+.4} | {:+.4}", 0.2 * f64::from(k), row[0], row[1], row[2]);
        ends.push(row);
    }
    let per = |j: usize| 0.5 * (ends[10][j] - ends[0][j]);
    println!("    per 1 of command, −1 to 1: {:+.4} | {:+.4} | {:+.4}", per(0), per(1), per(2));

    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let (level, lc, _) = trim_strips(&h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
    let bits = |which| {
        let x = ruled(which, || loads(&h, &env, &level.state, &lc, Downwash::Lagged(&level.memory)));
        let all: Vec<u64> = x.parts.iter().chain([&x.all]).flatten().map(|v| v.to_bits()).collect();
        all
    };
    let same = bits([false; 3]) == bits([true; 3]);
    println!(
        "\nC: level at 70 kt, the loads with the rule on all three: {}",
        if same { "the same to the bit" } else { "DIFFERENT" }
    );
}
