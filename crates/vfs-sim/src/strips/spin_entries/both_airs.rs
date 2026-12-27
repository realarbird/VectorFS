//! What the fitted air pushes differently at one and the same state of a spin, strip by strip
//! (docs/design/m7-both-airs-at-one-state.md). Reported only: no gate, and nothing is moved for it.
use vfs_core::flight_model::StripAerodynamicsState;
use vfs_core::math::{Vec3, add, cross, sub};

use super::super::calibrated::{AIR, pinned};
use super::super::evaluate::Downwash;
use super::super::geometry::{FIN, TAIL, WING};
use super::no_aileron::h_seen;
use super::utility::{TWO_ABOARD_FUEL, loaded};
use super::why_it_skids::Air;
use super::*;

const RUN_285: &str =
    include_str!("../../../../../docs/design/m7-strip-runs/285-h-for-two-turns-on-both-airs.txt");
const LEFT: f64 = -1.0;
const AIRS: [&str; 2] = ["the estimates", "the fitted air"];
const PARTS: [&str; 8] = [
    "outside wing, outer half",
    "outside wing, inner half",
    "inside wing, inner half",
    "inside wing, outer half",
    "tail",
    "fin",
    "body",
    "propeller",
];
const OUTER: usize = 0;
const NAMES: [&str; 6] = ["C_X", "C_Y", "C_Z", "C_l", "C_m", "C_n"];
/// The least difference in C_l, C_m and C_n that there's anything to explain in (the note's rule).
const LEAST: [f64; 3] = [0.0005, 0.005, 0.0005];

/// The part of the wing that a strip at `y` is in, in a turn to `side`.
fn quarter(y: f64, span: f64, side: f64) -> usize {
    match (y * side < 0.0, y.abs() > 0.25 * span) {
        (true, true) => 0,
        (true, false) => 1,
        (false, false) => 2,
        (false, true) => 3,
    }
}

/// One wing strip: its place on the span, m, + to the outside; the angle it meets the air at before its
/// own wake and after it, °; its lift and drag.
#[derive(Clone, Copy)]
struct OnTheWing {
    y: f64,
    met: f64,
    alpha: f64,
    cl: f64,
    cd: f64,
}

/// One air at one state: [`NAMES`] by [`PARTS`], + its way, about the CG in body axes, and the wing's strips.
struct Push {
    by: [[f64; 6]; 8],
    wing: Vec<OnTheWing>,
}

fn push(
    h: &Harness,
    env: &EnvironmentSnapshot,
    (s, c): (&SimulationState, &Controls),
    wake: &StripAerodynamicsState,
    side: f64,
) -> Push {
    let mut sc = h.scratch();
    let (f, _) = h.forces(env, s, c, Downwash::Lagged(wake), &mut sc).expect("evaluates");
    let own = h.split(env, s, c).expect("splits");
    let mut parts: [[Vec3; 2]; 8] = [[[0.0; 3]; 2]; 8];
    let mut wing = vec![];
    for k in [WING, TAIL, FIN] {
        for (strip, r) in h.p.systems[k].strips.iter().zip(&sc.work[k].records) {
            let y = strip.reference[1];
            let i = match k {
                WING => quarter(y, h.a.wing_span, side),
                TAIL => 4,
                _ => 5,
            };
            let force = add(r.lift, r.drag);
            let moment = add(cross(sub(strip.reference, f.cg), force), r.moment);
            parts[i] = [add(parts[i][0], force), add(parts[i][1], moment)];
            if k == WING {
                wing.push(OnTheWing {
                    y: -side * y,
                    met: (-r.onset[2]).atan2(-r.onset[0]) / DEG,
                    alpha: r.alpha_e / DEG,
                    cl: r.cl,
                    cd: r.cd,
                });
            }
        }
    }
    parts[7] = [own.force, own.moment];
    // The body is what's left of the whole.
    for (j, all) in [f.force, f.moment].into_iter().enumerate() {
        parts[6][j] = [0, 1, 2, 3, 4, 5, 7].iter().fold(all, |left, &i| sub(left, parts[i][j]));
    }
    let qs = 0.5 * f.atmosphere.density * f.tas * f.tas * h.a.wing_area;
    let (b, c) = (h.a.wing_span, h.a.chord);
    let by = parts.map(|[force, moment]| {
        [
            force[0] / qs,
            side * force[1] / qs,
            force[2] / qs,
            side * moment[0] / (qs * b),
            moment[1] / (qs * c),
            side * moment[2] / (qs * b),
        ]
    });
    Push { by, wing }
}

fn whole(by: &[[f64; 6]; 8], j: usize) -> f64 {
    by.iter().map(|p| p[j]).sum()
}

/// What the note's rule says of one moment's differences by [`PARTS`].
#[derive(Debug, PartialEq)]
enum Verdict {
    NothingToExplain,
    Alone,
    NotAlone,
}

fn verdict(by: [f64; 8], least: f64) -> Verdict {
    if by.iter().all(|d| d.abs() < least) {
        return Verdict::NothingToExplain;
    }
    let all: f64 = by.iter().sum();
    let share = |i: usize| by[i] / all;
    let own = (0.8..=1.2).contains(&share(OUTER));
    let others = (0..8).filter(|&i| i != OUTER).all(|i| share(i).abs() <= 0.2);
    if own && others { Verdict::Alone } else { Verdict::NotAlone }
}

/// H held for two turns with 82 kg to the left on `h`: its line and rows of run 285's, and the state as the
/// second turn ends.
fn the_state(h: &Harness, env: &EnvironmentSnapshot, air: &str) -> (Flight, Controls, Sample) {
    let mut at = None;
    let flown = h_seen(h, env, (TWO_ABOARD_FUEL, LEFT), &mut |f, c, x, turns| {
        if turns == 2.0 {
            at = Some((f.clone(), *c, *x));
        }
    })
    .expect("H flies");
    let line = format!("\n  2 turn(s), {TWO_ABOARD_FUEL:.0} kg, left: {}\n", flown.said());
    let title = format!("\n==== {air}, H, ");
    let own = RUN_285.split_once(&title).expect("the air's part").1;
    assert!(
        own.split("\n==== ").next().expect("its flights").contains(&line),
        "{air} isn't run 285's:{line}"
    );
    let title = format!("\n== {air}, 2 turn(s), {TWO_ABOARD_FUEL:.0} kg, left, H, ");
    let own = RUN_285.split_once(&title).expect("its rows").1.lines().skip(1);
    assert!(own.take_while(|l| l.contains(" | ")).eq(flown.rows.iter()), "{air}'s rows aren't run 285's");
    at.expect("two turns")
}

fn print(what: &str, [ours, fitted]: [&Push; 2], judged: bool) {
    let row = |v: [f64; 6]| {
        format!("{:+.4} {:+.4} {:+.4} | {:+.5} {:+.4} {:+.5}", v[0], v[1], v[2], v[3], v[4], v[5])
    };
    let diff: [[f64; 6]; 8] =
        std::array::from_fn(|i| std::array::from_fn(|j| fitted.by[i][j] - ours.by[i][j]));
    println!("\n-- {what}: {}", NAMES.join(" "));
    for (name, by) in [(AIRS[0], &ours.by), (AIRS[1], &fitted.by), ("fitted less estimates", &diff)] {
        println!("  {name}");
        for (part, v) in PARTS.iter().zip(by) {
            println!("    {part:<25} {}", row(*v));
        }
        println!("    {:<25} {}", "all of it", row(std::array::from_fn(|j| whole(by, j))));
    }
    if !judged {
        return;
    }
    for (j, least) in (3..6).zip(LEAST) {
        let by = diff.map(|p| p[j]);
        let all: f64 = by.iter().sum();
        let shares: Vec<String> = by.iter().map(|d| format!("{:.0}", 100.0 * d / all)).collect();
        println!(
            "  {}: {:?}; shares of the whole by part, %: {}",
            NAMES[j],
            verdict(by, least),
            shares.join(" ")
        );
    }
}

#[test]
#[ignore = "both airs at two states of run 285's spins, reported only: by hand, in release, once"]
fn both_airs_at_one_state() {
    let frozen = pinned(AIR).expect("the fitted air");
    let env = env();
    let airs = [loaded(&the_harness(), TWO_ABOARD_FUEL), loaded(&frozen.harness, TWO_ABOARD_FUEL)];
    println!("{}, from {}", frozen.record, AIR.expect("it's pinned").0);
    println!(
        "H for two turns, 82 kg, left, as the second turn ends; both flights are run 285's to the letter"
    );
    for (h, air) in airs.iter().zip(AIRS) {
        let (flight, c, x) = the_state(h, &env, air);
        println!(
            "\n==== the state on {air}: {:.1} kt, α {:.1}°, β {:+.1}°, p q r {:+.0} {:+.0} {:+.0}",
            x.eas / KT,
            x.alpha / DEG,
            LEFT * x.beta / DEG,
            LEFT * x.p / DEG,
            x.q / DEG,
            LEFT * x.r / DEG
        );
        let s = SimulationState {
            attitude: vfs_core::math::qnormalize(flight.state.attitude).expect("an attitude"),
            ..flight.state.clone()
        };
        let own = airs
            .each_ref()
            .map(|h| h.initial_memory(&env, &s, &c, &mut h.scratch()).expect("its own settled wake"));
        let lagged = airs.each_ref().map(|h| push(h, &env, (&s, &c), &flight.memory, LEFT));
        let settled: [Push; 2] = std::array::from_fn(|i| push(&airs[i], &env, (&s, &c), &own[i], LEFT));
        print("on the flight's own wake", lagged.each_ref(), true);
        print("on each air's own settled wake, not judged", settled.each_ref(), false);
        println!("\n-- the wing's strips, y + to the outside, on the flight's own wake");
        println!(
            "  y, m | meets the air at | after its wake: estimates, fitted | c_l: estimates, fitted | c_d"
        );
        let mut strips: Vec<_> = lagged[0].wing.iter().zip(&lagged[1].wing).collect();
        strips.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
        for (a, b) in strips {
            println!(
                "  {:+.2} | {:5.1}° | {:5.1}° {:5.1}° | {:+.3} {:+.3} | {:.3} {:.3}",
                a.y, a.met, a.alpha, b.alpha, a.cl, b.cl, a.cd, b.cd
            );
        }
    }
}

/// The rule, on differences made up for it.
#[test]
fn the_verdict_is_the_note_s() {
    let of = |outer: f64, body: f64| verdict([outer, 0.0, 0.0, 0.0, 0.0, 0.0, body, 0.0], 0.0005);
    assert_eq!(of(0.0004, -0.0004), Verdict::NothingToExplain);
    assert_eq!(of(0.006, 0.0), Verdict::Alone);
    assert_eq!(of(0.006, 0.001), Verdict::Alone);
    assert_eq!(of(0.006, 0.002), Verdict::NotAlone);
    assert_eq!(of(0.006, -0.002), Verdict::NotAlone);
    assert_eq!(of(0.0, 0.006), Verdict::NotAlone);
    // Two others that cancel are still over 20% each.
    let by = [0.006, 0.0, 0.0, 0.0, 0.002, -0.002, 0.0, 0.0];
    assert_eq!(verdict(by, 0.0005), Verdict::NotAlone);
}

/// In a turn to the left the right wing is the outside one, and the parts are the whole's.
#[test]
fn the_parts_are_the_whole_s() {
    assert_eq!([4.0, 1.0, -1.0, -4.0].map(|y| quarter(y, 11.0, LEFT)), [0, 1, 2, 3]);
    assert_eq!([4.0, 1.0, -1.0, -4.0].map(|y| quarter(y, 11.0, -LEFT)), [3, 2, 1, 0]);

    // Rolling left: the right wing rises, so it meets the air at a smaller angle, and it's the outside one.
    let (h, env) = (loaded(&the_harness(), TWO_ABOARD_FUEL), env());
    let mut sc = h.scratch();
    let (flight, c, _) =
        trim_strips(&h, &env, &condition(70.0, TWO_ABOARD_FUEL, 0.0), 0.0, &mut sc).expect("it trims");
    let mut s = flight.state.clone();
    s.omega[0] = LEFT * 60.0 * DEG;
    let p = push(&h, &env, (&s, &c), &flight.memory, LEFT);
    let met = |inside: bool| {
        let of: Vec<f64> = p.wing.iter().filter(|w| (w.y < 0.0) == inside).map(|w| w.met).collect();
        of.iter().sum::<f64>() / of.len() as f64
    };
    assert!(met(true) > met(false) + 5.0, "inside {} outside {}", met(true), met(false));
    // The wing's own roll is against the turn, and the outside outer half has the less lift.
    assert!((0..4).map(|i| p.by[i][3]).sum::<f64>() < 0.0);
    assert!(-p.by[0][2] < -p.by[3][2]);

    // The eight are the whole, by the harness's own forces.
    let (f, _) = h.forces(&env, &s, &c, Downwash::Lagged(&flight.memory), &mut sc).expect("evaluates");
    let qs = 0.5 * f.atmosphere.density * f.tas * f.tas * h.a.wing_area;
    assert!((whole(&p.by, 3) - LEFT * f.moment[0] / (qs * h.a.wing_span)).abs() < 1e-12);
    assert!((whole(&p.by, 4) - f.moment[1] / (qs * h.a.chord)).abs() < 1e-12);
    // Part by part they're the older reader's, so nothing of the strips' is left in the body.
    let older = Air::at(&h, &env, &s, &c, Downwash::Lagged(&flight.memory));
    for (i, ours) in [vec![1, 2], vec![0, 3], vec![4], vec![5], vec![6], vec![7]].into_iter().enumerate() {
        let theirs = older.by_part(i, LEFT);
        for (j, theirs) in [1, 3, 4, 5].into_iter().zip(theirs) {
            let ours: f64 = ours.iter().map(|&k| p.by[k][j]).sum();
            assert!((ours - theirs).abs() < 1e-12, "{} of part {i}: {ours} and {theirs}", NAMES[j]);
        }
    }
}
