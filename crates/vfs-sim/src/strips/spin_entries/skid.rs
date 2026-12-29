//! Why the model rolls over where the F 172N skidded, K1 to K3, and P3's steady spin, S1 to S4
//! (docs/design/m7-skid-or-roll.md). Static loads at fixed states, reported only: nothing is gated
//! on them. Run once by hand, in release, the output committed before it's read.
use vfs_core::flight_model::StripAerodynamicsState;
use vfs_core::math::{DEG, Vec3, dot, scale, sub, unrotate};

use super::super::evaluate::Downwash;
use super::super::explore7::{qs, strips_read, with_air, with_rates};
use super::super::gate7::{Sample, flights};
use super::super::gate7r1::{self, LAST};
use super::super::geometry::{FIN, TAIL, WING, length};
use super::super::revision2::{harness, with_the_tables, without_them};
use super::super::spin_diagnosis::{Air, STEADY, Still, still};
use super::script2::{Stage, TRIALS, fly_2};
use super::*;

const RUN_15: &str =
    include_str!("../../../../../docs/design/m7-calibration-gate-runs/15-second-script-revision.txt");
const RUN_125: &str = include_str!("../../../../../docs/design/m7-strip-runs/125-revision-gate-7-r1.txt");
/// 44a turns left.
const LEFT: f64 = -1.0;
const AFTER_S: [f64; 5] = [0.0, 0.5, 1.0, 1.5, 2.0];
/// The plot's three rows of the held skid, averaged: the elevator and the ailerons, °.
const SKID_ELEVATOR: f64 = (24.0 + 25.2 + 26.5) / 3.0;
const SKID_AILERON: f64 = (10.5 + 8.7 + 9.8) / 3.0;

const PARTS: [&str; 5] = ["the wing", "the tail", "the fin", "the body", "the rest"];

/// C_l, C_m, C_n and C_Y, about the CG, body axes.
pub(super) type Four = [f64; 4];

/// The loads at `s`, whole and by [`PARTS`], and each strip of the tail's and the fin's α_e and its
/// stall's, °.
pub(super) struct Loads {
    pub(super) all: Four,
    pub(super) parts: [Four; 5],
    /// The CG they're about, body axes, m.
    pub(super) cg: Vec3,
    /// Each strip's α_e and its stall's, °, on the tail and the wing.
    pub(super) tail: Vec<[f64; 2]>,
    pub(super) wing: Vec<[f64; 2]>,
    /// The fin's strips' the same, and their speed across their own span line over their whole speed.
    pub(super) fin: Vec<[f64; 2]>,
    pub(super) fin_speed: Vec<f64>,
    pub(super) tail_speed: Vec<f64>,
}

fn four(moment: Vec3, side: f64, qs: f64, a: &vfs_core::types::AircraftDefinition) -> Four {
    [moment[0] / (qs * a.wing_span), moment[1] / (qs * a.chord), moment[2] / (qs * a.wing_span), side / qs]
}

pub(super) fn loads(
    h: &Harness,
    env: &EnvironmentSnapshot,
    s: &SimulationState,
    c: &Controls,
    downwash: Downwash,
) -> Loads {
    let mut sc = h.scratch();
    let read = strips_read(h, env, s, c, downwash, &mut sc).expect("evaluates");
    let qs = qs(&h.a, &read.f);
    let mut side = [0.0; 5];
    for k in [WING, TAIL, FIN] {
        side[k] = sc.work[k].records.iter().map(|r| r.lift[1] + r.drag[1]).sum();
    }
    side[4] = h.split(env, s, c).expect("splits").force[1];
    side[3] = read.f.force[1] - side.iter().sum::<f64>();
    let across = |k: usize| {
        let strips = sc.work[k].records.iter().zip(&h.p.systems[k].strips);
        let speed = strips.map(|(r, strip)| {
            let v = r.onset;
            length(sub(v, scale(strip.span_axis, dot(v, strip.span_axis)))) / length(v)
        });
        speed.collect()
    };
    let angles = |k: usize| {
        let strips = sc.work[k].records.iter().zip(&sc.work[k].terms).zip(&h.p.systems[k].strips);
        strips
            .map(|((r, terms), strip)| {
                let stall = h.p.polars[strip.polar].alpha_max + terms.angle_shift;
                [r.alpha_e / DEG, stall / DEG]
            })
            .collect()
    };
    Loads {
        all: four(read.f.moment, read.f.force[1], qs, &h.a),
        cg: read.f.cg,
        parts: std::array::from_fn(|k| four(read.parts[k], side[k], qs, &h.a)),
        tail: angles(TAIL),
        wing: angles(WING),
        fin: angles(FIN),
        fin_speed: across(FIN),
        tail_speed: across(TAIL),
    }
}

fn row(v: Four) -> String {
    format!("C_l {:+.4} C_m {:+.4} C_n {:+.4} C_Y {:+.4}", v[0], v[1], v[2], v[3])
}

pub(super) fn print_loads(x: &Loads) {
    println!("    {:<22} {}", "all of it", row(x.all));
    for (name, part) in PARTS.iter().zip(x.parts) {
        println!("    {name:<22} {}", row(part));
    }
}

/// `s` with the surface `k` (the elevator, the aileron, the rudder) at `at`, rad.
pub(super) fn moved(s: &SimulationState, k: usize, at: f64) -> SimulationState {
    let mut surfaces = s.surfaces;
    surfaces[k] = at;
    SimulationState { surfaces, ..s.clone() }
}

pub(super) fn rates(s: &SimulationState) -> Vec3 {
    sub(s.omega, unrotate(s.attitude, vfs_core::geodesy::EARTH_RATE))
}

/// 44a flown by the second script, then flown again on its own commands to each of [`AFTER_S`] from
/// the rudder's start: the state, its commands and its sample. Its text is run 15's.
fn the_44a(h: &Harness, env: &EnvironmentSnapshot) -> Vec<(Flight, Controls, Sample)> {
    let (entry, trial) = ENTRIES.iter().zip(&TRIALS).find(|(e, _)| e.number == 44).expect("44");
    let (mut out, mut ticks) = (String::new(), vec![]);
    let mut look = |x: &Sample, c: &Controls, stage: Stage, _: f64| {
        ticks.push((*x, *c, stage));
        false
    };
    fly_2(h, env, (entry, trial), false, &mut out, &mut look).expect("44a flies");
    let own = RUN_15.split("\n\n").find(|t| t.trim_start().starts_with("44a, ")).expect("run 15's 44a");
    let own = own.trim_start().split_once('\n').expect("its lines").1;
    assert_eq!(out.trim_end(), own.trim_end(), "44a isn't run 15's");

    let from = ticks.iter().position(|t| t.2 == Stage::Hold).expect("the rudder starts");
    let Start { mut flight, .. } = start(h, env, entry).expect("44a starts");
    let (mut sc, mut states) = (h.scratch(), vec![]);
    let at: Vec<usize> = AFTER_S.iter().map(|s| from + (s / PHYSICS_DT).round() as usize).collect();
    for (k, &(x, c, _)) in ticks.iter().enumerate().take(at[4] + 1) {
        if k > 0 {
            flight = h.tick(env, &flight, &c, &mut sc, PHYSICS_DT).expect("ticks");
        }
        if at.contains(&k) {
            states.push((flight.clone(), c, x));
        }
    }
    states
}

/// The last tick of gate 7 revision 1's P3, still spinning: its state is run 125's.
pub(super) fn the_p3(h: &Harness, env: &EnvironmentSnapshot) -> (Flight, Controls) {
    let spec = flights().into_iter().find(|s| s.id == "P3").expect("P3 is in the list");
    let record = gate7r1::fly(h, env, super::super::gate7::Model::Strips, &spec);
    let last = record.base.history.last().expect("its history");
    assert!(last.ends_with(" R"), "it ended in its recovery: {last}");
    assert!(RUN_125.lines().any(|l| l == last), "P3 isn't run 125's: {last}");
    let c = Controls { elevator: -0.2, rudder: 1.0, ..vfs_core::types::neutral_controls() };
    println!("P3's last line, run 125's too:\n    {last}");
    (LAST.take().expect("its last state"), c)
}

#[test]
#[ignore = "the skid's K1 to K3, reported only: by hand, in release, once"]
fn k_the_skid_and_the_roll() {
    let env = env();
    let (h, _) = the_copy(&the_harness()).expect("the copy builds");
    let mut still_air = the_copy(&the_harness()).expect("the copy builds").0;
    (still_air.propeller.thrust_factor, still_air.propeller.power_factor) = (0.0, 0.0);

    println!("K1: 44a on the revision, its states run 15's. The rudder is left, so + is toward the turn");
    println!("in the last two columns: what each part gives, the total less the total without it");
    let states = the_44a(&h, &env);
    for (after, (flight, c, x)) in AFTER_S.iter().zip(&states) {
        let (s, memory) = (&flight.state, Downwash::Lagged(&flight.memory));
        let all = loads(&h, &env, s, c, memory);
        let [p, q, r] = rates(s).map(|v| v / DEG);
        println!(
            "\n  {after:.1} s: α {:.1}°, β {:.1}°, {:.1} kt, bank {:.1}°, p {p:.1} q {q:.1} r {r:.1}°/s, aileron {:.1}° \
             rudder {:.1}°",
            x.alpha / DEG,
            x.beta / DEG,
            x.eas / KT,
            x.phi / DEG,
            s.surfaces[1] / DEG,
            s.surfaces[2] / DEG
        );
        print_loads(&all);
        let ([wx, wy, wz], tas) = (rates(s), vfs_core::math::norm(s.velocity));
        let without: [(&str, &Harness, SimulationState); 6] = [
            ("the ailerons", &h, moved(s, 1, 0.0)),
            ("the rudder", &h, moved(s, 2, 0.0)),
            ("the roll rate", &h, with_rates(s, [0.0, wy, wz])),
            ("the yaw rate", &h, with_rates(s, [wx, wy, 0.0])),
            ("the sideslip", &h, with_air(s, tas, x.alpha, 0.0, rates(s))),
            ("the propeller", &still_air, s.clone()),
        ];
        let mut left = [all.all[0], all.all[2]];
        for (name, on, s) in without {
            let less = loads(on, &env, &s, c, memory).all;
            let gives = [all.all[0] - less[0], all.all[2] - less[2]];
            left = [left[0] - gives[0], left[1] - gives[1]];
            println!("    {name:<22} C_l {:+.4} C_n {:+.4}", LEFT * gives[0], LEFT * gives[1]);
        }
        println!("    {:<22} C_l {:+.4} C_n {:+.4}", "all of it", LEFT * all.all[0], LEFT * all.all[2]);
        println!("    {:<22} C_l {:+.4} C_n {:+.4}", "what's left over", LEFT * left[0], LEFT * left[1]);
    }

    // The base state for the static air: 44a's own at the rudder's start.
    let (base, throttle) = (&states[0].0, states[0].1.throttle);
    let feet = vfs_core::geodesy::from_ecef(base.state.position).altitude / 0.3048;
    let at = |air: &Air, alpha: f64, surfaces: [f64; 3]| -> Still {
        let mut x = still(&h, &env, base, air, alpha * DEG).expect("the static state");
        x.s.surfaces = [surfaces[0], surfaces[1], surfaces[2], 0.0].map(|v| v * DEG);
        x.memory = h.initial_memory(&env, &x.s, &x.c, &mut h.scratch()).expect("its memory");
        x
    };
    println!("\nK2: the F 172N's skid on the model: no rates, 40 kt, throttle {throttle:.3}, the elevator");
    println!(
        "{SKID_ELEVATOR:.1}° up, the ailerons {SKID_AILERON:.1}° to the right, the rudder left. In body axes, so a left turn is"
    );
    println!("negative. The airplane's own: under 0.003 of C_l and 0.005 of C_n");
    for rudder in [20.0, 25.0] {
        for beta in [15.0, 20.0, 25.0, 30.0, 35.0] {
            println!("  rudder {rudder}°, β {beta}°");
            let mut nearest = (f64::INFINITY, 0.0);
            for alpha in (10..=36).map(f64::from) {
                let air = Air { eas_kt: 40.0, altitude_ft: feet, throttle, beta: beta * DEG, ..STEADY };
                let x = at(&air, alpha, [SKID_ELEVATOR, SKID_AILERON, -rudder]);
                let l = loads(&h, &env, &x.s, &x.c, Downwash::Lagged(&x.memory));
                let off = (l.all[0].abs() / 0.003).max(l.all[2].abs() / 0.005);
                if off < nearest.0 {
                    nearest = (off, alpha);
                }
                let by: Vec<_> = l.parts.iter().map(|p| format!("{:+.4} {:+.4}", p[0], p[2])).collect();
                println!(
                    "    α {alpha:2}°: C_l {:+.4} C_n {:+.4}{} | {}",
                    l.all[0],
                    l.all[2],
                    if off <= 1.0 { " BALANCES" } else { "" },
                    by.join(" | ")
                );
            }
            println!("    nearest at α {}°, {:.1} times the airplane's", nearest.1, nearest.0);
        }
    }

    println!("\nK3: no rates, idle, 50 kt. Half the difference of C_l, and of C_n, between 10° each way");
    for alpha in (8..=36).map(f64::from) {
        let half = |one: Loads, two: Loads| [0, 2].map(|i| 0.5 * (one.all[i] - two.all[i]));
        let beta = |b: f64| {
            let x = at(&Air { altitude_ft: feet, beta: b * DEG, ..STEADY }, alpha, [0.0; 3]);
            loads(&h, &env, &x.s, &x.c, Downwash::Lagged(&x.memory))
        };
        let aileron = |a: f64| {
            let x = at(&Air { altitude_ft: feet, ..STEADY }, alpha, [0.0, a, 0.0]);
            loads(&h, &env, &x.s, &x.c, Downwash::Lagged(&x.memory))
        };
        let (b, a) = (half(beta(10.0), beta(-10.0)), half(aileron(10.0), aileron(-10.0)));
        println!(
            "    α {alpha:2}°: the sideslip C_l {:+.4} C_n {:+.4}; the ailerons C_l {:+.4} C_n {:+.4}",
            b[0], b[1], a[0], a[1]
        );
    }
}

/// The second revision's predictions 2 and 3 (m7-strip-profile-revision-2.md, "their settings"): the
/// sideslip where the whole C_n crosses 0 with the rudder left, in flight 90's steady sideslip and in K2's
/// skid.
#[test]
#[ignore = "the second profile revision's predictions 2 and 3: by hand, in release, once"]
fn revision_2_where_the_yaw_balances() {
    let env = env();
    for (name, h) in [("with the tables", harness(with_the_tables)), ("without them", harness(without_them))]
    {
        let (h, _) = the_copy(&h).expect("the copy builds");
        let level = condition(70.0, FUEL_KG, 0.0);
        let (base, _, _) = trim_strips(&h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
        let skid = [SKID_ELEVATOR, SKID_AILERON];
        for (case, eas_kt, throttle, alpha, [elevator, aileron], rudder) in [
            ("flight 90, throttle 0.57", 58.0, 0.57, 9.0, [0.0; 2], 17.5),
            ("flight 90, idle", 58.0, 0.0, 9.0, [0.0; 2], 17.5),
            ("flight 90, full", 58.0, 1.0, 9.0, [0.0; 2], 17.5),
            ("K2's skid", 40.0, 0.9, 16.0, skid, 25.0),
        ] {
            let yaw = |beta: f64| {
                let air = Air { eas_kt, throttle, beta: beta * DEG, ..STEADY };
                let mut x = still(&h, &env, &base, &air, alpha * DEG).expect("the static state");
                x.s.surfaces = [elevator, aileron, -rudder, 0.0].map(|v| v * DEG);
                x.memory = h.initial_memory(&env, &x.s, &x.c, &mut h.scratch()).expect("its memory");
                loads(&h, &env, &x.s, &x.c, Downwash::Lagged(&x.memory)).all[2]
            };
            let c_n: Vec<f64> = (0..=60).map(|b| yaw(f64::from(b))).collect();
            let at: Vec<String> = c_n
                .windows(2)
                .enumerate()
                .filter(|(_, w)| w[0] * w[1] <= 0.0)
                .map(|(b, w)| format!("{:.1}°", b as f64 + w[0] / (w[0] - w[1])))
                .collect();
            println!(
                "{name}, {case}: balances at {}",
                if at.is_empty() { "none".into() } else { at.join(", ") }
            );
            let row: Vec<_> = c_n.iter().step_by(5).map(|v| format!("{v:+.4}")).collect();
            println!("    C_n at every 5° of sideslip from 0: {}", row.join(" "));
        }
    }
}

#[test]
#[ignore = "P3's steady spin, S1 to S4, reported only: by hand, in release, once"]
fn s_the_spin_that_won_t_stop() {
    let (h, env) = (the_harness(), env());
    let (p3, c) = the_p3(&h, &env);
    println!("\nS1 and S4: the balance, body axes; it turns left, so a negative C_n drives the turn");
    print_loads(&loads(&h, &env, &p3.state, &c, Downwash::Lagged(&p3.memory)));
    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let (level, lc, _) = trim_strips(&h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
    let l = &h.a.limits;
    let settled = |s: &SimulationState, c: &Controls| -> StripAerodynamicsState {
        h.initial_memory(&env, s, c, &mut h.scratch()).expect("its memory")
    };
    let sticks = || (-5..=5).map(|k| 0.2 * f64::from(k));
    for (name, flight, c) in [("P3", &p3, &c), ("level at 70 kt", &level, &lc)] {
        for (k, which, limit, i) in [(0, "elevator", l.elevator, 1), (2, "rudder", l.rudder, 2)] {
            println!(
                "\n{name}, the {which} (1 is the stick aft, or right rudder): with the memory held | settled"
            );
            let mut ends = vec![];
            for at in sticks() {
                let s = moved(&flight.state, k, at * limit);
                let held = loads(&h, &env, &s, c, Downwash::Lagged(&flight.memory));
                let own = settled(&s, c);
                let then = loads(&h, &env, &s, c, Downwash::Lagged(&own));
                println!("    {at:+.1}: {} | {}", row(held.all), row(then.all));
                ends.push([held.all[i], then.all[i]]);
                if k == 0 {
                    let strips: Vec<_> =
                        held.tail.iter().map(|t| format!("{:.0}/{:.0}", t[0], t[1])).collect();
                    println!("          each tail strip's α and its stall, °: {}", strips.join(" "));
                }
            }
            let per =
                |a: usize, b: usize, j: usize| (ends[b][j] - ends[a][j]) / (0.2 * (b as f64 - a as f64));
            println!(
                "    per 1 of command, {}: −1 to −0.2 {:+.4} | {:+.4}; −1 to 1 {:+.4} | {:+.4}",
                ["C_l", "C_m", "C_n"][i],
                per(0, 4, 0),
                per(0, 4, 1),
                per(0, 10, 0),
                per(0, 10, 1)
            );
        }
    }
}

/// The states are the ones the runs print, and the parts add up to the whole.
#[test]
fn the_states_are_the_runs_own() {
    // Run 15 is older than the second profile revision, so its four tables are left out.
    let env = env();
    let (h, _) = the_copy(&harness(without_them)).expect("the copy builds");
    let states = the_44a(&h, &env);
    let (flight, c, x) = &states[3];
    let l = loads(&h, &env, &flight.state, c, Downwash::Lagged(&flight.memory));
    for i in 0..4 {
        let sum: f64 = l.parts.iter().map(|p| p[i]).sum();
        assert!((sum - l.all[i]).abs() < 1e-12, "{i}");
    }
    // The state flown again is the one the script's sample reads.
    let v = unrotate(flight.state.attitude, flight.state.velocity);
    assert!((v[2].atan2(v[0]) - x.alpha).abs() < 1e-12, "α");
}
