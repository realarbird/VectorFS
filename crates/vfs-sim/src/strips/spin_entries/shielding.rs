//! The tailplane's shielding of the fin (docs/design/m7-fin-shielding.md): P3's and P7's last states,
//! then the fin as drawn and the wake over it. Reported only.
use vfs_core::flight_model::LiftingSurfaceKind;
use vfs_core::math::{Vec3, add, cross, mat_vec, sub};

use super::super::evaluate::tail_wake::{Edges, GAVE, PLATE, Plate, WAKE, Wake, inside};
use super::super::evaluate::whole_wind::{ON, ONCOMING, SEEN, Seen, TRUE_ANGLE};
use super::super::evaluate::{Commands, Downwash};
use super::super::explore7::{qs, strips_read};
use super::super::gate7::{Model, flights};
use super::super::gate7r1::{self, LAST};
use super::super::geometry::{FIN, TAIL};
use super::super::profile::glauert_tau;
use super::super::rotary::{held, their_fin};
use super::super::spin_diagnosis::{Air, STEADY, still};
use super::skid::{loads, moved, the_p3};
use super::*;

/// A fin in three stations, m from the tailplane's root leading edge in the body's axes: up, the
/// leading edge aft and the chord. Its panels have 3 and 5 strips. Then the rudder's share of the chord, and
/// the rudder below the tailplane: its area, m², and its middle, aft and up.
pub(super) struct Fin {
    stations: [[f64; 3]; 3],
    rudder: f64,
    low: [f64; 3],
}

/// The 172S handbook's, and that of CR-3097's model at full scale.
pub(super) const DRAWN: Fin = Fin {
    stations: [[0.19, 0.159, 1.121], [0.69625, 0.284, 1.140], [1.54, 1.000, 0.663]],
    rudder: 0.325,
    low: [0.079, 1.022, -0.008],
};
const THE_MODEL_S: Fin = Fin {
    stations: [[0.089, -0.190, 1.445], [0.614_375, 0.250, 1.157], [1.49, 0.980, 0.654]],
    rudder: 0.36,
    low: [0.108, 1.00, -0.14],
};

/// The tailplane's leading edge on the centerline, and its chord there.
fn tailplane(h: &Harness) -> (Vec3, f64) {
    let half = h.d.surfaces.iter().find(|s| s.kind == LiftingSurfaceKind::HorizontalTail).expect("a tail");
    (half.panels[0].root_leading_edge_m, half.panels[0].root_chord_m)
}

/// The harness with `fin` in place of its own.
pub(super) fn with_fin(fin: &Fin) -> Harness {
    let h = before_the_tables();
    let (nose, _) = tailplane(&h);
    let mut d = h.d.clone();
    let own = d.surfaces.iter_mut().find(|s| s.kind == LiftingSurfaceKind::Fin).expect("a fin");
    let edge = |s: [f64; 3]| [nose[0] - s[1], 0.0, nose[2] - s[0]];
    let whole = own.panels[0].clone();
    let two = fin.stations.windows(2).map(|w| {
        let mut p = whole.clone();
        (p.root_leading_edge_m, p.tip_leading_edge_m) = (edge(w[0]), edge(w[1]));
        (p.root_chord_m, p.tip_chord_m) = (w[0][2], w[1][2]);
        p
    });
    own.panels = two.collect();
    let rudder = &mut own.controls[0];
    // The angle per command keeps the profile's own law, Glauert's τ on the chord fraction.
    let by = glauert_tau(fin.rudder) / glauert_tau(rudder.chord_fraction);
    rudder.angle_per_command_rad *= by;
    rudder.chord_fraction = fin.rudder;
    rudder.span_end_m = fin.stations[2][0] - fin.stations[0][0];
    let mut out = Harness::new(h.a.clone(), d).expect("the drawn fin's harness");
    (out.settings, out.propeller) = (h.settings, h.propeller);
    out
}

/// The fin's strips' edges, root first.
fn edges(h: &Harness) -> Vec<Edges> {
    let fin = h.d.surfaces.iter().find(|s| s.kind == LiftingSurfaceKind::Fin).expect("a fin");
    let mut edges: Vec<Edges> = vec![];
    let whole: f64 = fin.panels.iter().map(|p| p.root_leading_edge_m[2] - p.tip_leading_edge_m[2]).sum();
    for p in &fin.panels {
        let height = p.root_leading_edge_m[2] - p.tip_leading_edge_m[2];
        let n = (height / whole * f64::from(fin.strips)).round() as usize;
        let at = |t: f64| {
            let of = |a: f64, b: f64| a + t * (b - a);
            let front = of(p.root_leading_edge_m[0], p.tip_leading_edge_m[0]);
            let z = of(p.root_leading_edge_m[2], p.tip_leading_edge_m[2]);
            [z, front, front - of(p.root_chord_m, p.tip_chord_m)]
        };
        edges.extend((0..n).map(|i| [at(i as f64 / n as f64), at((i + 1) as f64 / n as f64)]));
    }
    assert_eq!(edges.len(), h.p.systems[FIN].strips.len(), "an edge pair for each strip");
    edges
}

/// The wake over `h`'s fin.
pub(super) fn the_wake(h: &Harness) -> Wake {
    let (nose, chord) = tailplane(h);
    let stall = h.p.polars[h.p.systems[TAIL].strips[0].polar].alpha_max / DEG;
    Wake::new(nose, chord, stall, &edges(h))
}

/// The rudder below the tailplane, turning as far as the profile's rudder.
pub(super) fn the_plate(h: &Harness, fin: &Fin) -> Plate {
    let ([x, y, z], _) = tailplane(h);
    let [area, aft, up] = fin.low;
    let own = h.d.surfaces.iter().find(|s| s.kind == LiftingSurfaceKind::Fin).expect("a fin");
    Plate { area, at: [x - aft, y, z - up], travel: own.controls[0].deflection_per_command_rad }
}

/// `run` with `wake` over the fin and `plate` below the tailplane.
pub(super) fn behind<R>(wake: Option<Wake>, plate: Option<Plate>, run: impl FnOnce() -> R) -> R {
    WAKE.with(|w| *w.borrow_mut() = wake);
    PLATE.with(|p| p.set(plate));
    let out = run();
    WAKE.with(|w| *w.borrow_mut() = None);
    PLATE.with(|p| p.set(None));
    out
}

/// In sideslip and with the rudder, the plate's side force has the fin's sign.
#[test]
fn the_plate_pushes_the_way_the_fin_does() {
    let (h, env) = (with_fin(&DRAWN), env());
    let level = condition(100.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let (base, _, _) = trim_strips(&h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
    let plate = the_plate(&h, &DRAWN);
    for (beta, rudder) in [(5.0, 0.0), (-5.0, 0.0), (0.0, 0.5), (0.0, -0.5)] {
        let air = Air { eas_kt: 100.0, beta: beta * DEG, ..STEADY };
        let mut x = still(&h, &env, &base, &air, 2.0 * DEG).expect("the static state");
        x.s.surfaces = [0.0, 0.0, rudder * h.a.limits.rudder, 0.0];
        x.memory = h.initial_memory(&env, &x.s, &x.c, &mut h.scratch()).expect("its memory");
        let fin = behind(None, Some(plate), || {
            loads(&h, &env, &x.s, &x.c, Downwash::Lagged(&x.memory)).parts[FIN][3]
        });
        let force = GAVE.with(std::cell::Cell::get)[0][1];
        assert!(fin * force > 0.0, "β {beta}, rudder {rudder}: the fin's C_Y {fin}, the plate's {force} N");
    }
}

/// The note's shares: none at the stall, half of 40°'s halfway there, and the drawn fin's at 45 and 55°.
#[test]
fn the_wake_covers_the_drawn_fin_as_the_note_says() {
    let h = with_fin(&DRAWN);
    let w = the_wake(&h);
    assert_eq!(w.share(0, w.stall), 0.0);
    let halfway = 0.5 * (w.stall + 40.0);
    assert!((w.share(3, halfway) - 0.5 * w.share(3, 40.0)).abs() < 1e-12);
    for (alpha, share) in [(45.0, 0.82), (50.0, 0.96), (55.0, 1.0)] {
        let strips = &h.p.systems[FIN].strips;
        let area: f64 = strips.iter().map(|s| s.chord * s.length).sum();
        let shaded: f64 =
            strips.iter().enumerate().map(|(i, s)| s.chord * s.length * w.share(i, alpha)).sum();
        assert!((shaded / area - share).abs() < 0.01, "α {alpha}: {}", shaded / area);
    }
}

/// The static look: each fin with nothing in front of it, then in the wake with the rudder below the
/// tailplane, in the tunnel's spin and in P3's last state.
#[test]
#[ignore = "the fin as drawn and the wake over it, reported only: by hand, in release, once"]
fn the_drawn_fin_and_the_wake() {
    const FIN_ONLY: [bool; 3] = [false, false, true];
    // Figure A61 less A67, the tailplane off, at 0.45 and 0.85 (m7-pitch-in-the-turn.md).
    const ALONE: [[f64; 2]; 4] = [[-0.010, -0.0285], [-0.0165, -0.040], [-0.0235, -0.057], [-0.0275, -0.064]];
    let env = env();
    let ours = before_the_tables();
    let fins = [
        ("ours", ours, None),
        ("the drawn", with_fin(&DRAWN), Some(&DRAWN)),
        ("the model's", with_fin(&THE_MODEL_S), Some(&THE_MODEL_S)),
    ];
    println!(
        "C_n of the fin, clockwise, the rule on it: today's | no wake | in the wake | the plate's own | both; its strips' mean share"
    );
    for (j, alpha) in [30.0, 40.0, 50.0, 55.0].into_iter().enumerate() {
        for (i, rate) in [0.45, 0.85].into_iter().enumerate() {
            println!(
                "\n  α {alpha} at {rate}: the tunnel's with no tailplane {:+.4}, behind it {:+.4}",
                ALONE[j][i],
                their_fin(alpha)[2 * i]
            );
            for (name, h, fin) in &fins {
                let center = [h.p.reference.mean_point[0], 0.0, 0.0];
                let mut sc = h.scratch();
                let mut of = |which, wake, plate| {
                    let run = || held(h, alpha * DEG, rate, Commands::default(), &mut sc).expect("evaluates");
                    let x = behind(wake, plate, || ruled(which, true, run));
                    // `held`'s own air: 25 m/s at 1.225 kg/m³.
                    let [f, m] =
                        if plate.is_some() { GAVE.with(std::cell::Cell::get) } else { [[0.0; 3]; 2] };
                    let about = sub(m, cross(center, f))[2];
                    let per = 0.5 * 1.225 * 25.0 * 25.0 * h.a.wing_area * h.a.wing_span;
                    (x.yaw[FIN], about / per, x.yaw)
                };
                let wake = the_wake(h);
                let plate = fin.map(|f| the_plate(h, f));
                let (today, ..) = of([false; 3], None, None);
                let (clear, _, all) = of(FIN_ONLY, None, None);
                let (shaded, low, _) = of(FIN_ONLY, Some(wake.clone()), plate);
                let n = h.p.systems[FIN].strips.len();
                let share = (0..n).map(|i| wake.share(i, alpha)).sum::<f64>() / n as f64;
                println!(
                    "    {name:<12} {today:+.4} | {clear:+.4} | {shaded:+.4} | {low:+.4} | {:+.4}; {share:.2}; the wing's {:+.4}, the tail's {:+.4}",
                    shaded + low,
                    all[0],
                    all[1]
                );
            }
        }
    }

    println!("\nP3's last state, its memory held; it turns left, so + is against the turn");
    let (p3, c) = the_p3(&fins[0].1, &env);
    for (name, h, fin) in &fins {
        for (what, rule, shaded) in
            [("as it is", false, false), ("the rule", true, false), ("the rule and the wake", true, true)]
        {
            let plate = fin.filter(|_| shaded).map(|f| the_plate(h, f));
            let wake = shaded.then(|| the_wake(h));
            behind(wake, plate, || {
                let at = |rudder: f64| {
                    let s = moved(&p3.state, 2, rudder * h.a.limits.rudder);
                    let x = ruled([false, false, rule], true, || {
                        loads(h, &env, &s, &c, Downwash::Lagged(&p3.memory))
                    });
                    let [f, m] =
                        if plate.is_some() { GAVE.with(std::cell::Cell::get) } else { [[0.0; 3]; 2] };
                    let low = sub(m, cross(x.cg, f))[2] / f_per(h, &env, &s, &c);
                    [x.parts[FIN][2] + low, low, x.all[2]]
                };
                let (neutral, against) = (at(0.0), at(1.0));
                println!(
                    "    {name:<12} {what:<22} full against {:+.4} (the plate's {:+.4}), neutral {:+.4}: the rudder {:+.4}; the airplane's {:+.4}",
                    against[0],
                    against[1],
                    neutral[0],
                    against[0] - neutral[0],
                    against[2]
                );
            });
        }
    }
}

/// The lead's points on run 158: the yaw stiffness in level flight, P3's wind and shares at the tailplane,
/// what the straight line under 40° does there, and the tunnel's middle rate.
#[test]
#[ignore = "the drawn fin in level flight, P3's wake and the middle rate, reported only: by hand, in release, once"]
fn the_drawn_fin_level_and_p3_s_wake() {
    const FIN_ONLY: [bool; 3] = [false, false, true];
    let env = env();
    let (ours, drawn) = (before_the_tables(), with_fin(&DRAWN));
    let plate = the_plate(&drawn, &DRAWN);
    let the_low = |cg: Vec3| {
        let [f, m] = GAVE.with(std::cell::Cell::get);
        sub(m, cross(cg, f))[2]
    };

    println!(
        "A: level at 70 kt, C_n per degree of sideslip × 10,000, 2° each way: the fin's, the plate's, the airplane's with both"
    );
    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    for (name, h, low) in [("ours", &ours, None), ("the drawn", &drawn, Some(plate))] {
        let (base, held_at, _) = trim_strips(h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
        let at = |beta: f64| {
            let air = Air { eas_kt: 70.0, beta: beta * DEG, ..STEADY };
            let alpha = {
                let (f, _) = h
                    .forces(&env, &base.state, &held_at, Downwash::Instant, &mut h.scratch())
                    .expect("evaluates");
                f.alpha
            };
            let mut x = still(h, &env, &base, &air, alpha).expect("the static state");
            x.s.surfaces = [0.0; 4];
            x.memory = h.initial_memory(&env, &x.s, &x.c, &mut h.scratch()).expect("its memory");
            behind(low.map(|_| the_wake(h)), low, || {
                let l = loads(h, &env, &x.s, &x.c, Downwash::Lagged(&x.memory));
                let plate = if low.is_some() { the_low(l.cg) / f_per(h, &env, &x.s, &x.c) } else { 0.0 };
                [l.parts[FIN][2], plate, l.all[2]]
            })
        };
        let (left, right) = (at(-2.0), at(2.0));
        let per = |i: usize| (right[i] - left[i]) / 4.0 * 1e4;
        println!("    {name:<10} {:+.2}, {:+.2}, {:+.2}", per(0), per(1), per(2));
    }

    let (p3, c) = the_p3(&ours, &env);
    let s = &p3.state;
    let wake = the_wake(&drawn);
    let mut sc = drawn.scratch();
    let read = strips_read(&drawn, &env, s, &c, Downwash::Lagged(&p3.memory), &mut sc).expect("evaluates");
    let input = drawn.input(&env, s, &c, &read.f);
    let v = add(input.velocity, cross(input.rates, sub(wake.at, input.point)));
    let alpha = v[2].atan2(v[0]) / DEG;
    println!(
        "B: P3's wind at the tailplane, body axes, m/s: {:.1} ahead, {:.1} right, {:.1} down; α {alpha:.1}°, the stall {:.1}°",
        v[0], v[1], v[2], wake.stall
    );
    println!(
        "    for each meter up it goes {:.2} m aft and {:.2} m sideways",
        v[0] / v[2],
        (v[1] / v[2]).abs()
    );
    let strips = &drawn.p.systems[FIN].strips;
    let area: f64 = strips.iter().map(|s| s.chord * s.length).sum();
    let (nose, chord) = tailplane(&drawn);
    let direct: Vec<f64> = edges(&drawn).iter().map(|e| inside(nose, chord, alpha * DEG, e)).collect();
    let line: Vec<f64> = (0..strips.len()).map(|i| wake.share(i, alpha)).collect();
    // The ellipse's own shares at this angle, whatever the angle asked for: no straight line.
    let without = Wake { stall: -1e12, shares: vec![direct.clone(); wake.shares.len()], ..wake.clone() };
    for (name, shares, wake) in [("the straight line", line, wake), ("the ellipse there", direct, without)] {
        let mean = strips.iter().zip(&shares).map(|(s, x)| s.chord * s.length * x).sum::<f64>() / area;
        let each: Vec<_> = shares.iter().map(|x| format!("{x:.2}")).collect();
        let fin = behind(Some(wake), Some(plate), || {
            let x = ruled(FIN_ONLY, true, || loads(&drawn, &env, s, &c, Downwash::Lagged(&p3.memory)));
            x.parts[FIN][2] + the_low(x.cg) / f_per(&drawn, &env, s, &c)
        });
        println!(
            "    {name}: {} of the fin, strips {}; its C_n with the plate {fin:+.4}",
            format_args!("{mean:.2}"),
            each.join(" ")
        );
    }

    println!("D: the drawn fin's C_n at 0.65, wake and plate | the tunnel's behind its tailplane");
    for alpha in [30.0, 40.0, 50.0, 55.0] {
        let run =
            || held(&drawn, alpha * DEG, 0.65, Commands::default(), &mut drawn.scratch()).expect("evaluates");
        let x = behind(Some(the_wake(&drawn)), Some(plate), || ruled(FIN_ONLY, true, run));
        let per = 0.5 * 1.225 * 25.0 * 25.0 * drawn.a.wing_area * drawn.a.wing_span;
        let low = the_low([drawn.p.reference.mean_point[0], 0.0, 0.0]) / per;
        println!("    α {alpha}: {:+.4} | {:+.4}", x.yaw[FIN] + low, their_fin(alpha)[1]);
    }
}

/// Gate 7 revision 1's 27 flights four ways: today, the tail's rule, the drawn fin in the wake, and both.
/// Reported only.
#[test]
#[ignore = "gate 7's flights with the drawn fin in the wake, reported only: by hand, in release, once"]
fn gate_7_s_flights_with_the_drawn_fin() {
    use super::super::gate7r1::{Record, fly, summary, verdicts};
    const WAYS: [(&str, bool, bool); 4] = [
        ("1, today", false, false),
        ("2, the tail's rule", true, false),
        ("3, the drawn fin in the wake", false, true),
        ("4, both", true, true),
    ];
    let way = |tail: bool, drawn: bool| -> Vec<(Record, u64)> {
        let (h, env) = (if drawn { with_fin(&DRAWN) } else { before_the_tables() }, env());
        let (wake, plate) =
            if drawn { (Some(the_wake(&h)), Some(the_plate(&h, &DRAWN))) } else { (None, None) };
        let one = |spec| {
            SEEN.with(|s| s.set(Seen::default()));
            let r = ruled([false, tail, drawn], true, || fly(&h, &env, Model::Strips, spec));
            (r, SEEN.with(std::cell::Cell::get).refused)
        };
        let specs = flights();
        behind(wake, plate, || specs.iter().map(one).collect())
    };
    let flown: Vec<Vec<(Record, u64)>> = std::thread::scope(|scope| {
        let ways: Vec<_> = WAYS.iter().map(|&(_, t, d)| scope.spawn(move || way(t, d))).collect();
        ways.into_iter().map(|t| t.join().expect("a way")).collect()
    });
    for ((name, ..), flown) in WAYS.iter().zip(&flown) {
        println!("\n==== way {name}; evaluations refused {}", flown.iter().map(|f| f.1).sum::<u64>());
        let records: Vec<Record> = flown.iter().map(|f| f.0.clone()).collect();
        records.iter().for_each(|r| print!("{}", summary(r)));
        for (item, ok, why) in verdicts(&records) {
            println!("  {item}: {} ({why})", if ok { "holds" } else { "doesn't" });
        }
    }
    for ((name, ..), flown) in WAYS.iter().zip(&flown).skip(2) {
        for (r, _) in flown.iter().filter(|f| f.0.base.id.starts_with('P')) {
            println!("\n== {}, way {name} ==", r.base.id);
            r.base.history.iter().for_each(|l| println!("{l}"));
        }
    }
}

/// q̄Sb at `s`, N·m.
fn f_per(h: &Harness, env: &EnvironmentSnapshot, s: &SimulationState, c: &Controls) -> f64 {
    let (f, _) = h.forces(env, s, c, Downwash::Instant, &mut h.scratch()).expect("evaluates");
    qs(&h.a, &f) * h.a.wing_span
}

/// `run` with the whole-wind rule on `which`, from the oncoming wind, at the true angle or not.
pub(super) fn ruled<R>(which: [bool; 3], true_angle: bool, run: impl FnOnce() -> R) -> R {
    ONCOMING.with(|x| x.set(true));
    TRUE_ANGLE.with(|x| x.set(true_angle));
    ON.with(|x| x.set(which));
    let out = run();
    ON.with(|x| x.set([false; 3]));
    TRUE_ANGLE.with(|x| x.set(false));
    ONCOMING.with(|x| x.set(false));
    out
}

#[test]
#[ignore = "P3's and P7's last states, reported only: by hand, in release, once"]
fn the_last_states_pitch_and_rudder() {
    const TAIL_ONLY: [bool; 3] = [false, true, false];
    let (h, env) = (before_the_tables(), env());
    // Full right rudder against a left spin, as the script holds it.
    let c = Controls { elevator: -0.2, rudder: 1.0, ..vfs_core::types::neutral_controls() };
    let states = [
        ("P3, today", "P3", [false; 3], true),
        ("P7, today", "P7", [false; 3], true),
        ("P7, the rule on the tail", "P7", TAIL_ONLY, true),
        ("P7, the first rule on the tail", "P7", TAIL_ONLY, false),
    ];
    for (name, id, which, true_angle) in states {
        let spec = flights().into_iter().find(|s| s.id == id).expect("in the list");
        let record = ruled(which, true_angle, || gate7r1::fly(&h, &env, Model::Strips, &spec));
        println!("\n{name}\n    {}", record.base.history.last().expect("its history"));
        let last = LAST.take().expect("its last state");
        let (s, memory) = (&last.state, Downwash::Lagged(&last.memory));
        ruled(which, true_angle, || {
            let read = strips_read(&h, &env, s, &c, memory, &mut h.scratch()).expect("evaluates");
            // Steady: the moment is ω × (I ω).
            let inertia = cross(s.omega, mat_vec(read.f.inertia, s.omega))[1];
            let per = qs(&h.a, &read.f) * h.a.chord;
            println!(
                "    A: the air's pitching moment {:.0} N·m, C_m {:+.4}; the inertia's {:.0}, {:+.4}; off by {:.1}%",
                read.f.moment[1],
                read.f.moment[1] / per,
                inertia,
                inertia / per,
                100.0 * (read.f.moment[1] / inertia - 1.0)
            );
        });
        for (what, fin) in [("today's fin", false), ("the rule on the fin", true)] {
            let at = |rudder: f64| {
                let s = moved(s, 2, rudder * h.a.limits.rudder);
                let on = [false, which[1], fin];
                ruled(on, true_angle, || loads(&h, &env, &s, &c, memory).parts[FIN][2])
            };
            let (with, neutral, against) = (at(-1.0), at(0.0), at(1.0));
            println!(
                "    B, {what}: the fin's C_n, rudder with the turn {with:+.4}, neutral {neutral:+.4}, against {against:+.4}; \
                 neutral to against {:+.4}",
                against - neutral
            );
        }
    }
}
