//! The solver's jump as a surface's air comes from behind and crosses 180° (docs/design/m7-jump-at-180.md):
//! run 189's map of it for the whole airplane, runs 190 and 191 on the live airplane, run 192's wakes,
//! run 194's controls in a tailwind and run 196's settled stand, by hand. Reported only.
use std::cell::RefCell;

use vfs_core::flight_model::{StripAerodynamicsDefinition, StripAerodynamicsState, StripControl};
use vfs_core::math::{DEG, Vec3, add, cross, norm, scale, sub};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{AircraftDefinition, Controls, Weather};

use super::evaluate::{
    Commands, Downwash, Failure, Input, Output, Scratch, Settings, try_evaluate_with, wake,
};
use super::explore_r4::{at_the_ground, input, parked};
use super::fit::optimizer::{in_order, threads};
use super::flight::Harness;
use super::gate_a::released;
use super::gate_h::{FULL_FUEL, KT, LIGHT_FUEL, the_harness};
use super::gate_s::range;
use super::geometry::{FIN, Prepared, TAIL, WING, prepare};
use super::ground_pauses::stood;
use super::live::Admit;
use super::report4::attitude;
use super::solve::flow;
use crate::aerodynamics::mass_properties;
use crate::aircraft::{trainer_m7_ground_wind, trainer_with_systems};
use crate::engine::SimulationEngine;
use crate::ground::pilot::pose;
use crate::trim::{InitialCondition, create_state_with_systems};

const WINDS: [f64; 3] = [10.0, 25.0, 40.0];
/// Pitches, in hundredths of a degree.
type Pitches = std::ops::RangeInclusive<i32>;
const PITCHES: Pitches = -400..=600;
/// The least step reported at 25 kt, N or N m.
const LEAST: f64 = 5.0;

/// A step between two pitches 0.01° apart: the pitch after it, and the change in the force and the
/// moment about the CG with the wake's memory held, and with it settled.
struct Step {
    pitch: f64,
    held: [Vec3; 2],
    settled: [Vec3; 2],
}

fn loads(h: &Harness, at: &Input, wake: Downwash, scratch: &mut Scratch, cg: Vec3) -> [Vec3; 2] {
    let Output { force, moment, .. } =
        try_evaluate_with(&h.p, &Settings::bounded(), at, wake, scratch).expect("it solves");
    [force, sub(moment, cross(cg, force))]
}

/// The steps in a level wind of `kt` from `from`, °, off the nose, as the airplane pitches up.
fn steps(h: &Harness, (pitches, still): (Pitches, &[Input]), kt: f64, from: f64, cg: Vec3) -> Vec<Step> {
    let mut scratch = h.scratch();
    let mut out = vec![];
    let mut last: Option<([Vec3; 2], StripAerodynamicsState)> = None;
    for (k, still) in pitches.zip(still) {
        let pitch = 0.01 * f64::from(k);
        let ((s, c), (sp, cp)) = ((from * DEG).sin_cos(), (pitch * DEG).sin_cos());
        let velocity = scale([c * cp, s, c * sp], kt * KT);
        let at = Input { velocity, point: [0.0; 3], rates: [0.0; 3], thrust_n: 0.0, ..*still };
        let held = last.as_ref().map(|(_, m)| loads(h, &at, Downwash::Lagged(m), &mut scratch, cg));
        let now = loads(h, &at, Downwash::Instant, &mut scratch, cg);
        if let (Some(held), Some((before, _))) = (held, &last) {
            let change = |v: [Vec3; 2]| [sub(v[0], before[0]), sub(v[1], before[1])];
            let (held, settled) = (change(held), change(now));
            let least = LEAST * (kt / 25.0) * (kt / 25.0);
            if held.iter().chain(&settled).any(|v| norm(*v) > least) {
                out.push(Step { pitch, held, settled });
            }
        }
        let memory = StripAerodynamicsState {
            tail_downwash_mps: scratch.tail_wake.clone(),
            fin_sidewash_mps: scratch.fin_wake.clone(),
        };
        last = Some((now, memory));
    }
    out
}

/// `a`'s pitch, °, after 10 s on its wheels in still air, cold and dark.
fn parked_pitch(a: AircraftDefinition, fuel: f64) -> f64 {
    let _admit = Admit::new();
    let at = InitialCondition { fuel: Some(fuel), ..super::gate_a::parked() };
    let env = vfs_core::types::EnvironmentSnapshot { weather: Weather::default(), ..range() };
    let (state, c) = create_state_with_systems(&a, &env, &at, 0.0, SystemsInitialCondition::ColdAndDark)
        .expect("the start");
    let mut engine = SimulationEngine::from_state(env, state, c, a).expect("the engine");
    engine.paused = false;
    for tick in 0..1200 {
        assert!(!engine.step().expect("a step").paused, "tick {tick}");
    }
    attitude(&engine.state)[1] / DEG
}

#[test]
#[ignore = "run 189, the jump at 180° for the whole airplane, a report: by hand, in release, once"]
fn the_jump_at_180_for_the_whole_airplane() {
    for (name, fuel) in [("full", FULL_FUEL), ("light", LIGHT_FUEL)] {
        println!("parked, {name} fuel: pitch {:+.2}°", parked_pitch(released(), fuel));
    }
    map(PITCHES, &WINDS);
}

/// The steps over `pitches` in each of `winds` from every 5°.
fn map(pitches: Pitches, winds: &[f64]) {
    let (h, env) = (the_harness(), at_the_ground());
    let cg = mass_properties(&h.a, FULL_FUEL).cg;
    let still = |k: i32| input(&h, &env, &parked(&h, &env, 0.01 * f64::from(k) * DEG, 0.0, 0.0));
    let still: Vec<Input> = pitches.clone().map(still).collect();
    let cases: Vec<(f64, f64)> =
        winds.iter().flat_map(|kt| (0..72).map(move |k| (*kt, 5.0 * f64::from(k)))).collect();
    let rows = in_order(cases.len(), threads(), |i| {
        steps(&h, (pitches.clone(), &still), cases[i].0, cases[i].1, cg)
    });
    println!("each step: the pitch | held: force N (x y z), moment N m (roll pitch yaw) | settled: the same");
    let show = |[f, m]: [Vec3; 2]| {
        format!("{:+7.1} {:+7.1} {:+7.1}, {:+8.1} {:+7.1} {:+8.1}", f[0], f[1], f[2], m[0], m[1], m[2])
    };
    for ((kt, from), row) in cases.iter().zip(&rows) {
        let all = row.iter().fold([[0.0; 3]; 2], |a, s| [add(a[0], s.settled[0]), add(a[1], s.settled[1])]);
        println!("{kt} kt from {from}°: {} steps; all together, settled {}", row.len(), show(all));
        for s in row {
            println!("  {:+.2}° | {} | {}", s.pitch, show(s.held), show(s.settled));
        }
    }
}

/// What an evaluation left: each system's strips' angles, rad, and the force and the moment about the CG.
#[derive(Clone)]
struct Seen {
    angles: [Vec<f64>; 3],
    loads: [Vec3; 2],
}

std::thread_local! {
    /// This thread's last evaluation, kept only while it's being watched.
    static SEEN: RefCell<Option<Seen>> = const { RefCell::new(None) };
    static WATCHED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Keeps an evaluation while this thread is watched: `try_evaluate_with`'s hook, test-only.
pub(super) fn see(p: &Prepared, input: &Input, scratch: &Scratch, r: &Result<Output, Failure>) {
    if !WATCHED.with(std::cell::Cell::get) {
        return;
    }
    let Ok(Output { force, moment, .. }) = r else { return };
    let angles = [WING, TAIL, FIN].map(|k| {
        let records = &scratch.work[k].records;
        p.systems[k].strips.iter().zip(records).map(|(s, r)| flow(s, r.onset, None).0).collect()
    });
    let loads = [*force, sub(*moment, cross(input.point, *force))];
    SEEN.with(|seen| *seen.borrow_mut() = Some(Seen { angles, loads }));
}

/// Whether a strip went from one side of ±180° to the other, past 90° on both sides.
fn crossed(before: &[f64], after: &[f64]) -> bool {
    let quarter = 90.0 * DEG;
    before.iter().zip(after).any(|(a, b)| a.abs() > quarter && b.abs() > quarter && (*a > 0.0) != (*b > 0.0))
}

#[test]
fn a_crossing_is_past_180_and_not_past_0() {
    let at = |a: f64, b: f64| crossed(&[a * DEG], &[b * DEG]);
    assert!(at(179.0, -179.0) && at(-179.0, 179.0) && at(100.0, -100.0));
    assert!(!at(1.0, -1.0) && !at(80.0, -100.0) && !at(170.0, 179.0));
}

/// A live flight's ticks: how many had the air from behind on half of the wing, how many had a
/// crossing by the wing, the tail and the fin, how many changed the roll by over [`KICK`], the roll's
/// and the pitch's range, °, and the largest change in one tick of the force, roll, pitch and yaw,
/// without a crossing and with one.
struct Watch {
    behind: usize,
    crossings: [usize; 3],
    kicks: usize,
    least_kick: f64,
    range: [[f64; 2]; 2],
    largest: [[f64; 4]; 2],
    last: Option<Seen>,
}

impl Watch {
    fn new(kt: f64) -> Self {
        let range = [[f64::INFINITY, f64::NEG_INFINITY]; 2];
        let least_kick = KICK * (kt / 25.0) * (kt / 25.0);
        Self { behind: 0, crossings: [0; 3], kicks: 0, least_kick, range, largest: [[0.0; 4]; 2], last: None }
    }

    /// Flies `ticks` ticks; whether it got through them.
    fn fly(&mut self, engine: &mut SimulationEngine, ticks: usize) -> bool {
        for _ in 0..ticks {
            WATCHED.with(|w| w.set(true));
            let paused = engine.step().expect("a step").paused;
            WATCHED.with(|w| w.set(false));
            if paused {
                return false;
            }
            let now = SEEN.with(|seen| seen.borrow_mut().take()).expect("the tick's evaluation");
            let angles = attitude(&engine.state);
            for (range, angle) in self.range.iter_mut().zip(angles) {
                *range = [range[0].min(angle / DEG), range[1].max(angle / DEG)];
            }
            let wing = &now.angles[WING];
            let behind = 2 * wing.iter().filter(|a| a.abs() > 90.0 * DEG).count() >= wing.len();
            self.behind += usize::from(behind);
            if let Some(last) = &self.last {
                let crossing = [WING, TAIL, FIN].map(|k| crossed(&last.angles[k], &now.angles[k]));
                (0..3).for_each(|k| self.crossings[k] += usize::from(crossing[k]));
                let [f, m] = [0, 1].map(|i| sub(now.loads[i], last.loads[i]));
                let change = [norm(f), m[0].abs(), m[1].abs(), m[2].abs()];
                self.kicks += usize::from(change[1] > self.least_kick);
                let row = &mut self.largest[usize::from(crossing.contains(&true))];
                (0..4).for_each(|i| row[i] = row[i].max(change[i]));
            }
            self.last = Some(now);
        }
        true
    }
}

const TICKS_A_SECOND: usize = 120;
/// The least change in roll counted as a kick at 25 kt, N m.
const KICK: f64 = 500.0;

/// A flight on the wheels: `rolling`, or on the parking brake, in `kt` from `from`, `rough` or
/// steady. It stands in still air first (run 196), and it's watched 10 s after the wind comes. The
/// heading is its change since then, and at the end.
fn on_the_wheels((rolling, kt, from, rough): (bool, f64, f64, bool)) -> String {
    let _admit = Admit::new();
    let mut engine = stood(released(), (rolling, 0.0), (kt, from, rough));
    let c = engine.controls;
    let heading = |e: &SimulationEngine| pose(&e.state, &e.environment).heading / DEG;
    let start = heading(&engine);
    for tick in 0..10 * TICKS_A_SECOND {
        assert!(!engine.step().expect("a step").paused, "{kt} kt from {from}°: tick {tick}");
    }
    let swung = heading(&engine) - start;
    let mut watch = Watch::new(kt);
    let through = if rolling {
        let mut c = c;
        c.systems.as_mut().expect("the systems").parking_brake = false;
        engine.set_controls(Controls { throttle: 0.4, ..c }).expect("the controls");
        watch.fly(&mut engine, 8 * TICKS_A_SECOND) && {
            let braked = Controls { throttle: 0.0, brake_left: 1.0, brake_right: 1.0, ..c };
            engine.set_controls(braked).expect("the controls");
            watch.fly(&mut engine, 6 * TICKS_A_SECOND)
        }
    } else {
        watch.fly(&mut engine, 50 * TICKS_A_SECOND)
    };
    let Watch { behind, crossings: [wing, tail, fin], kicks, range, largest: [without, with], .. } = watch;
    let [roll, pitch] = range.map(|[low, high]| format!("{low:+.2} to {high:+.2}°"));
    let show = |v: [f64; 4]| format!("{:6.1} N, {:6.1} {:6.1} {:6.1} N m", v[0], v[1], v[2], v[3]);
    format!(
        "{}, {kt} kt from {from}°, {}: heading {swung:+.2}°, at the end {:+.2}°; roll {roll}, pitch {pitch}; behind for {:.1} s; ticks with a \
         crossing: wing {wing}, tail {tail}, fin {fin}; kicks {kicks}; largest change in a tick (force; roll, pitch, yaw): \
         without {}; with {}{}",
        if rolling { "rolling" } else { "parked" },
        if rough { "rough" } else { "steady" },
        heading(&engine) - start,
        behind as f64 / TICKS_A_SECOND as f64,
        show(without),
        show(with),
        if through { "" } else { "; PAUSED" }
    )
}

#[test]
#[ignore = "run 190's half, the jump at 180° below −4°, a report: by hand, in release"]
fn the_jump_at_180_below_the_map() {
    map(-800..=-400, &[25.0]);
}

#[test]
#[ignore = "run 196, the jump at 180° on the live airplane, a report: by hand, in release, once"]
fn the_jump_at_180_on_the_wheels() {
    let mut cases = vec![];
    for rough in [false, true] {
        for kt in WINDS {
            cases.extend([0.0, 30.0, 120.0, 135.0, 150.0, 165.0, 180.0].map(|from| (false, kt, from, rough)));
        }
        for kt in [10.0, 25.0] {
            cases.extend([150.0, 165.0, 180.0].map(|from| (true, kt, from, rough)));
        }
    }
    in_order(cases.len(), threads(), |i| on_the_wheels(cases[i])).iter().for_each(|l| println!("{l}"));
}

/// How run 192 gives the wing its circulation.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Today,
    /// A: both limits times cos² (α − 90°) past 90°.
    Faded,
    None,
    /// B: past 90°, the table's own c_l at the oncoming angle.
    Table,
}

/// The wing's circulation at the onset `scratch` holds, the controls at 0: B's equation solved again
/// here, by projected Gauss–Seidel, with `way`'s limits.
fn circulation(h: &Harness, scratch: &Scratch, way: Way) -> Vec<f64> {
    let (system, w) = (&h.p.systems[WING], &scratch.work[WING]);
    let n = system.len();
    if way == Way::None {
        return vec![0.0; n];
    }
    let mut gamma = vec![0.0; n];
    // Each strip's k, right-hand side and least and greatest circulation.
    let rows: Vec<(f64, f64, f64, f64)> = system
        .strips
        .iter()
        .zip(&w.onset)
        .map(|(s, onset)| {
            let p = &h.p.polars[s.polar];
            let (alpha, speed, den) = flow(s, *onset, None);
            let angle = alpha + s.incidence;
            let per_cl = 0.5 * s.chord * speed * speed / den;
            let k = 0.5 * s.chord * p.lift_slope * speed / den;
            let past = alpha.abs() > 90.0 * DEG;
            let fade = if way == Way::Faded && past { alpha.sin().powi(2) } else { 1.0 };
            let (low, high) = if way == Way::Table && past {
                let cl = p.at(angle).cl;
                (cl, cl)
            } else {
                (p.cl_min * fade, p.cl_max * fade)
            };
            (k, k * speed * (angle - p.alpha_zero_lift), per_cl * low, per_cl * high)
        })
        .collect();
    for _ in 0..100_000 {
        let mut change: f64 = 0.0;
        for i in 0..n {
            let (k, rhs, low, high) = rows[i];
            let normal = system.strips[i].normal;
            let m = |j: usize| k * vfs_core::math::dot(w.influence[i * n + j], normal);
            let others: f64 = (0..n).filter(|&j| j != i).map(|j| m(j) * gamma[j]).sum();
            let next = ((rhs - others) / (1.0 + m(i))).clamp(low, high);
            change = change.max((next - gamma[i]).abs());
            gamma[i] = next;
        }
        if change < 1e-14 {
            return gamma;
        }
    }
    panic!("the wing's circulation hasn't settled");
}

/// Run 192: the tail's and the fin's force with the wing's wake as today's, A's, none and B's.
#[test]
#[ignore = "run 192, what A's wake does past 90°, a report: by hand, in release, once"]
fn the_wake_past_90() {
    let (h, env) = (the_harness(), at_the_ground());
    let still = input(&h, &env, &parked(&h, &env, -3.95 * DEG, 0.0, 0.0));
    let still = Input { point: [0.0; 3], rates: [0.0; 3], thrust_n: 0.0, ..still };
    let speed = 25.0 * KT;
    let ground = [120.0, 135.0, 150.0, 165.0, 180.0].map(|from: f64| {
        let ((s, c), (sp, cp)) = ((from * DEG).sin_cos(), (-3.95 * DEG).sin_cos());
        (format!("parked, from {from}°"), Input { velocity: scale([c * cp, s, c * sp], speed), ..still })
    });
    let air = [100.0, 120.0, 135.0, 150.0, 165.0].map(|alpha: f64| {
        let (s, c) = (alpha * DEG).sin_cos();
        (
            format!("in the air, α {alpha}°"),
            Input { velocity: scale([c, 0.0, s], speed), ground: None, ..still },
        )
    });
    for (name, at) in ground.iter().chain(&air) {
        let mut scratch = h.scratch();
        let solve = |wake: Downwash, scratch: &mut Scratch| {
            try_evaluate_with(&h.p, &Settings::bounded(), at, wake, scratch).expect("it solves");
        };
        solve(Downwash::Instant, &mut scratch);
        let own = scratch.work[WING].gamma.clone();
        let again = circulation(&h, &scratch, Way::Today);
        let largest = own.iter().fold(0.0, |m: f64, g| m.max(g.abs()));
        let off = own.iter().zip(&again).fold(0.0, |m: f64, (a, b)| m.max((a - b).abs()));
        assert!(off <= 1e-9 * largest, "{name}: the test's solve is {off} from the solver's, of {largest}");
        println!("{name}");
        for (label, way) in
            [("today's", Way::Today), ("A's", Way::Faded), ("none", Way::None), ("B's", Way::Table)]
        {
            let mut look = h.scratch();
            solve(Downwash::Instant, &mut look);
            let gamma = circulation(&h, &look, way);
            let n = |k: usize| 0..h.p.systems[k].len();
            let memory = StripAerodynamicsState {
                tail_downwash_mps: n(TAIL).map(|i| wake(&look.wing_at_tail, &gamma, i)[2]).collect(),
                fin_sidewash_mps: n(FIN).map(|i| wake(&look.wing_at_fin, &gamma, i)[1]).collect(),
            };
            solve(Downwash::Lagged(&memory), &mut look);
            let force =
                |k: usize| look.work[k].records.iter().fold([0.0; 3], |f, r| add(f, add(r.lift, r.drag)));
            let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
            let ([tx, _, tz], [_, fy, _]) = (force(TAIL), force(FIN));
            let lift = gamma.iter().fold(0.0, |m: f64, g| if g.abs() > m.abs() { *g } else { m });
            println!(
                "  {label:8} largest circulation {lift:+7.3} m²/s; wake at the tail {:+7.3}, the fin {:+7.3} m/s; \
                 tail x {tx:+7.1}, z {tz:+7.1} N; fin y {fy:+7.1} N",
                mean(&memory.tail_downwash_mps),
                mean(&memory.fin_sidewash_mps),
            );
        }
    }
}

/// Run 193 (docs/design/m7-parked-attitude.md): how the players' airplane and the others stand.
#[test]
#[ignore = "run 193, how the airplanes stand, a report: by hand, in release, once"]
fn how_the_airplanes_stand() {
    let airplanes = [
        ("the legacy trainer", trainer_with_systems as fn() -> AircraftDefinition),
        ("ground and wind", trainer_m7_ground_wind),
        ("released, with the strips", released),
    ];
    for (name, make) in airplanes {
        let [full, light] = [FULL_FUEL, LIGHT_FUEL].map(|fuel| parked_pitch(make(), fuel));
        println!("{name}: pitch {full:+.2}° at full fuel, {light:+.2}° light");
    }
}

/// The lead's reading of TN 3361's figure 5 past 90° (docs/design/m7-tn3361-second-read.tsv): α, °, then
/// c_l, c_d and c_m, a gap in a column filled in a straight line between its own neighbors.
fn the_reading() -> Vec<[f64; 4]> {
    let text = include_str!("../../../../docs/design/m7-tn3361-second-read.tsv");
    let rows: Vec<Vec<Option<f64>>> = text
        .lines()
        .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()))
        .map(|l| {
            let mut row: Vec<_> = l.split('\t').map(|v| v.trim().parse().ok()).collect();
            row.resize(4, None);
            row
        })
        .collect();
    let at = |alpha: f64, k: usize| {
        let known: Vec<[f64; 2]> =
            rows.iter().filter_map(|r| Some([r[0].expect("an angle"), r[k]?])).collect();
        let w = known.windows(2).find(|w| w[0][0] <= alpha && alpha <= w[1][0]).expect("inside the table");
        w[0][1] + (w[1][1] - w[0][1]) * (alpha - w[0][0]) / (w[1][0] - w[0][0])
    };
    rows.iter().map(|r| r[0].expect("an angle")).map(|a| [a, at(a, 1), at(a, 2), at(a, 3)]).collect()
}

/// `d` with the reading past 90° on every section, and mirrored past −90°. At 180° the lift and the
/// moment are 0 (docs/design/m7-section-past-90-plan.md).
fn with_the_reading(d: &StripAerodynamicsDefinition) -> StripAerodynamicsDefinition {
    let mut d = d.clone();
    let past: Vec<[f64; 4]> = the_reading().into_iter().filter(|r| r[0] > 90.0).collect();
    for p in &mut d.polars {
        let inside = (0..p.alpha_rad.len()).filter(|&i| p.alpha_rad[i].abs() <= 90.0 * DEG + 1e-12);
        let own = inside.map(|i| [p.alpha_rad[i], p.cl[i], p.cd[i], p.cm_quarter_chord[i]]);
        let behind = |sign: f64| {
            past.iter().map(move |&[a, cl, cd, cm]| {
                if a == 180.0 {
                    [sign * std::f64::consts::PI, 0.0, cd, 0.0]
                } else {
                    [sign * a * DEG, sign * cl, cd, sign * cm]
                }
            })
        };
        let nodes: Vec<[f64; 4]> = behind(-1.0).rev().chain(own).chain(behind(1.0)).collect();
        let column = |k: usize| nodes.iter().map(|n| n[k]).collect();
        (p.alpha_rad, p.cl) = (column(0), column(1));
        (p.cd, p.cm_quarter_chord) = (column(2), column(3));
    }
    d
}

/// `d` with each control's angle times its ratio for a wind from straight behind (the plan's table). The
/// trim keeps its own.
fn with_the_controls_scaled(d: &StripAerodynamicsDefinition) -> StripAerodynamicsDefinition {
    let mut d = d.clone();
    for c in d.surfaces.iter_mut().flat_map(|s| &mut s.controls) {
        c.angle_per_command_rad *= match c.control {
            StripControl::Flaps | StripControl::Aileron => 0.10,
            StripControl::Rudder => 0.11,
            StripControl::Elevator => 0.16,
            StripControl::Trim => 1.0,
        };
    }
    d
}

/// Run 194: the stick's and the pedals' moments with the wind from behind, four ways.
#[test]
#[ignore = "runs 194 and 195, the controls in a tailwind, a report: by hand, in release, once"]
fn the_controls_in_a_tailwind() {
    let (own, env) = (the_harness(), at_the_ground());
    let cg = mass_properties(&own.a, FULL_FUEL).cg;
    let still = input(&own, &env, &parked(&own, &env, -3.95 * DEG, 0.0, 0.0));
    let still = Input { point: [0.0; 3], rates: [0.0; 3], thrust_n: 0.0, ..still };
    let d = &own.d;
    let ways = [
        ("today's", d.clone()),
        ("the section alone", with_the_reading(d)),
        ("the scaling alone", with_the_controls_scaled(d)),
        ("both", with_the_controls_scaled(&with_the_reading(d))),
    ]
    .map(|(name, d)| (name, prepare(&d, own.a.wing_area, own.a.prop_diameter).expect("it prepares")));
    println!(
        "the moment about the CG less the neutral controls', N m: the pitch for the elevator's commands"
    );
    println!("-1 (down, stick forward) and +1 (up), and the yaw for the rudder's -1 and +1");
    for (kt, from) in [(10.0, 180.0), (10.0, 150.0), (25.0, 180.0), (25.0, 150.0), (25.0, 0.0)] {
        println!("{kt} kt from {from}°");
        let ((s, c), (sp, cp)) = ((from * DEG).sin_cos(), (-3.95 * DEG).sin_cos());
        let at = Input { velocity: scale([c * cp, s, c * sp], kt * KT), ..still };
        for (name, p) in &ways {
            let moment = |commands: Commands| {
                let mut scratch = Scratch::new(p);
                let at = Input { commands, ..at };
                let out = try_evaluate_with(p, &Settings::bounded(), &at, Downwash::Instant, &mut scratch)
                    .expect("it solves");
                sub(out.moment, cross(cg, out.force))
            };
            let neutral = moment(Commands::default());
            let elevator = |x: f64| moment(Commands { elevator: x, ..Default::default() })[1] - neutral[1];
            let rudder = |x: f64| moment(Commands { rudder: x, ..Default::default() })[2] - neutral[2];
            println!(
                "  {name:18} elevator {:+8.1} {:+8.1}; rudder {:+8.1} {:+8.1}; at 0 command pitch {:+8.1}, yaw {:+8.1}",
                elevator(-1.0),
                elevator(1.0),
                rudder(-1.0),
                rudder(1.0),
                neutral[1],
                neutral[2]
            );
        }
    }
}

/// The reading's gaps are filled, and the joined section is one the evaluator takes.
#[test]
fn the_reading_goes_in_past_90_only() {
    let rows = the_reading();
    assert_eq!((rows.len(), rows[0][0], rows[rows.len() - 1][0]), (30, 90.0, 180.0));
    let d = the_harness().d;
    let with = with_the_reading(&d);
    for (own, p) in d.polars.iter().zip(&with.polars) {
        let n = p.alpha_rad.len() - 1;
        assert!(p.alpha_rad.windows(2).all(|w| w[0] < w[1]));
        assert_eq!((p.alpha_rad[0], p.alpha_rad[n]), (-std::f64::consts::PI, std::f64::consts::PI));
        assert_eq!((p.cl[0], p.cd[0]), (p.cl[n], p.cd[n]));
        for (i, a) in own.alpha_rad.iter().enumerate().filter(|(_, a)| a.abs() <= 90.0 * DEG) {
            let j = p.alpha_rad.iter().position(|b| b == a).expect("our own nodes stay");
            assert_eq!((own.cl[i], own.cd[i]), (p.cl[j], p.cd[j]));
        }
    }
}
