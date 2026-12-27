//! B as proposed (docs/design/m7-strip-b.md): gates B1 to B4, B6 and B7, as its section 5 froze
//! them on 14 December, written and committed before B's code. B5 is step 2's gates as
//! committed, run with `Settings::bounded()` as B as proposed; its one change, gate 2's pin, is
//! in gate2.rs. F2 and F3(b) are in fade.rs.
//!
//! Readings, stated before any run:
//! - Draws are numbered from 0, so the first is even: in free air.
//! - An evaluation stops at its first failing solve, so a later system's check isn't reached.
//!   B2 counts the check's failures among the solves that run.
//! - B1's near-grid draws take α and β in degrees, as the diagnostic's points do, and their
//!   flow is `diagnostic::input`'s.
//! - B1's memorylessness compares the six coefficients' bits, as the diagnostic's measure 4
//!   does; an evaluation that fails one way and not the other differs too.
//! - B3's "frozen B settles in all three systems": each of its solves' status is settled.
//! - B4(b) covers the slice's free-air points, where no floor acts. The count is reported by
//!   height.
//! - B7 times frozen B and B as proposed in alternating blocks over the same inputs, each block
//!   one pass over the set's cases (the lead's ruling, 14 December; the note's section 6).
use std::collections::{BTreeMap, HashMap};
use std::hint::black_box;
use std::sync::OnceLock;
use std::time::Instant;
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::math::{DEG, Vec3, add, dot, scale, sub};

use super::cases::{self, LEGACY_WING_POINT, SPEED, at_counts};
use super::checks::coefficients;
use super::cost::{EVALUATIONS, interleaved, sets};
use super::diagnostic::{self, AGREEMENT, Controls, Plan, Point, STARTS, spin_commands, tail_strike_deg};
use super::evaluate::{Commands, Failure, Ground, Input, Output, Scratch, Settings, try_evaluate};
use super::fade::{DENSITY, SplitMix, lowest, record_bits};
use super::flight::Harness;
use super::gate_h::the_harness;
use super::geometry::{Body, FIN, Prepared, Reference, Strip, System, WING, prepare};
use super::section::tests::thin_airfoil;
use super::solve::{Context, Formulation, Start, Status, Why};
use super::tap;

/// B1's held-out points' seed (section 5).
const SEED: u64 = 0x5EED_B001;
const SYSTEMS: [&str; 3] = ["wing", "tail", "fin"];

fn prepared() -> Prepared {
    prepared_of(&the_harness())
}

fn prepared_of(h: &Harness) -> Prepared {
    prepare(&at_counts(&h.d, 16, 8, 8), h.a.wing_area, h.a.prop_diameter).expect("the profile prepares")
}

/// B as proposed with other limits, for B6.
fn checked(updates: u32, runs: u32) -> Settings {
    Settings { formulation: Formulation::Checked { updates, sweeps: 50, runs }, ..Settings::bounded() }
}

/// CL along (sin α, 0, −cos α), Cl and Cn: the diagnostic's measure 2.
fn unique(p: &Prepared, out: &Output, input: &Input, alpha: f64) -> [f64; 3] {
    let q = 0.5 * input.density * SPEED * SPEED;
    let c = coefficients(p, out, q);
    let lift = [fdlibm::sin(alpha), 0.0, -fdlibm::cos(alpha)];
    [dot(out.force, lift) / (q * p.reference.area), c[3], c[5]]
}

fn coefficient_bits(p: &Prepared, out: &Output, input: &Input) -> [u64; 6] {
    coefficients(p, out, 0.5 * input.density * SPEED * SPEED).map(f64::to_bits)
}

// B1 and B2.

/// What B1 found, merged over its parts. B2 reads it too.
#[derive(Default)]
struct B1 {
    /// Per part: its name, its evaluations and its failures.
    parts: Vec<(String, usize, usize)>,
    failures: Vec<(String, Failure)>,
    second_solutions: Vec<(String, f64)>,
    remembered: Vec<String>,
    /// The solves that ran, and those with a positive off-diagonal entry, by system.
    solves: [usize; 3],
    positive: [usize; 3],
    /// The least dominance margin, the most fallback runs and the most updates, each with its
    /// system and its point.
    least_margin: Option<(f64, usize, String)>,
    most_fallbacks: Option<(u32, usize, String)>,
    most_updates: Option<(u32, usize, String)>,
    /// The envelope's planes drawn again.
    redrawn: usize,
}

impl B1 {
    fn part(name: &str) -> Self {
        Self { parts: vec![(name.to_owned(), 0, 0)], ..Self::default() }
    }

    /// One evaluation of B as proposed: its failure, or its solves' margins, runs and updates.
    fn record(&mut self, result: &Result<Output, Failure>, label: impl Fn() -> String) {
        let part = self.parts.last_mut().expect("a part");
        part.1 += 1;
        match result {
            Err(failure) => {
                part.2 += 1;
                self.failures.push((label(), *failure));
            }
            Ok(out) => {
                for (k, r) in out.solves.iter().enumerate() {
                    self.solves[k] += 1;
                    self.positive[k] += usize::from(r.positive_off_diagonal);
                    if self.least_margin.as_ref().is_none_or(|m| r.margin < m.0 || r.margin.is_nan()) {
                        self.least_margin = Some((r.margin, k, label()));
                    }
                    if self.most_fallbacks.as_ref().is_none_or(|m| r.fallbacks > m.0) {
                        self.most_fallbacks = Some((r.fallbacks, k, label()));
                    }
                    if self.most_updates.as_ref().is_none_or(|m| r.iterations > m.0) {
                        self.most_updates = Some((r.iterations, k, label()));
                    }
                }
            }
        }
    }

    fn merge(&mut self, other: Self) {
        self.parts.extend(other.parts);
        self.failures.extend(other.failures);
        self.second_solutions.extend(other.second_solutions);
        self.remembered.extend(other.remembered);
        for k in 0..3 {
            self.solves[k] += other.solves[k];
            self.positive[k] += other.positive[k];
        }
        if let Some(m) = other.least_margin
            && self.least_margin.as_ref().is_none_or(|n| m.0 < n.0 || m.0.is_nan())
        {
            self.least_margin = Some(m);
        }
        if let Some(m) = other.most_fallbacks
            && self.most_fallbacks.as_ref().is_none_or(|n| m.0 > n.0)
        {
            self.most_fallbacks = Some(m);
        }
        if let Some(m) = other.most_updates
            && self.most_updates.as_ref().is_none_or(|n| m.0 > n.0)
        {
            self.most_updates = Some(m);
        }
        self.redrawn += other.redrawn;
    }
}

/// Points from the three starts, with measure 2's second solutions.
fn b1_points(p: &Prepared, what: &str, points: &[Point]) -> B1 {
    let s = Settings::bounded();
    let mut r = B1::part(what);
    let mut scratch = Scratch::new(p);
    for pt in points {
        let input = diagnostic::input(p, pt);
        let mut settled = Vec::new();
        for start in STARTS {
            let out = try_evaluate(p, &Settings { start, ..s }, &input, &mut scratch);
            r.record(&out, || format!("{what}, {}, {start:?}", pt.label()));
            if let Ok(out) = &out {
                settled.push(unique(p, out, &input, pt.alpha_deg * DEG));
            }
        }
        let mut worst = 0.0f64;
        for a in &settled {
            for b in &settled {
                for k in 0..3 {
                    worst = worst.max((a[k] - b[k]).abs());
                }
            }
        }
        if worst > AGREEMENT {
            r.second_solutions.push((format!("{what}, {}", pt.label()), worst));
        }
    }
    r
}

/// Sweeps from the linear start, up and then down with one scratch (measure 4).
fn b1_sweeps(p: &Prepared, what: &str, sweeps: &[Vec<Point>]) -> B1 {
    let s = Settings::bounded();
    let mut r = B1::part(what);
    let mut scratch = Scratch::new(p);
    for (n, sweep) in sweeps.iter().enumerate() {
        let mut run = |order: &mut dyn Iterator<Item = &Point>, way: &str, r: &mut B1| {
            let mut values = Vec::with_capacity(sweep.len());
            for pt in order {
                let input = diagnostic::input(p, pt);
                let out = try_evaluate(p, &s, &input, &mut scratch);
                r.record(&out, || format!("{what} {n}, {way}, {}", pt.label()));
                values.push(out.ok().map(|o| coefficient_bits(p, &o, &input)));
            }
            values
        };
        let up = run(&mut sweep.iter(), "up", &mut r);
        let mut down = run(&mut sweep.iter().rev(), "down", &mut r);
        down.reverse();
        if let Some(k) = up.iter().zip(&down).position(|(a, b)| a != b) {
            r.remembered.push(format!("{what} {n}, first at {}", sweep[k].label()));
        }
    }
    r
}

/// The held-out points, one stream from 0x5EED_B001 through the near-grid draws and the
/// envelope's, then the edges.
fn b1_held_out(p: &Prepared) -> B1 {
    let s = Settings::bounded();
    let span = p.reference.span;
    let mut scratch = Scratch::new(p);
    let mut rng = SplitMix(SEED);

    let mut r = B1::part("near the grid");
    for k in 0..20_000 {
        let alpha_deg = rng.uniform(-30.0, 90.0);
        let beta_deg = rng.uniform(-20.0, 20.0);
        let rate = rng.uniform(-0.4, 0.4);
        let commands = rng.commands();
        let height = (k % 2 == 1).then(|| rng.uniform(0.1, 0.3));
        let pt = Point { alpha_deg, beta_deg, rate, commands, height };
        let out = try_evaluate(p, &s, &diagnostic::input(p, &pt), &mut scratch);
        r.record(&out, || {
            format!(
                "near the grid, draw {k}: {}, aileron {}, trim {}",
                pt.label(),
                commands.aileron,
                commands.trim
            )
        });
    }

    let mut envelope = B1::part("the envelope");
    for k in 0..40_000 {
        let mut input = rng.flow(span, None);
        if k % 2 == 1 {
            input.ground = Some(loop {
                let h = rng.uniform(0.1, 2.0);
                let g: [f64; 3] = std::array::from_fn(|_| rng.normal());
                let length = g.iter().map(|x| x * x).sum::<f64>().sqrt();
                let normal = g.map(|x| x / length);
                let ground = Ground { normal, datum_height: h * span - dot(normal, LEGACY_WING_POINT) };
                if lowest(p, &ground) > 0.0 {
                    break ground;
                }
                envelope.redrawn += 1;
            });
        }
        let out = try_evaluate(p, &s, &input, &mut scratch);
        envelope.record(&out, || format!("the envelope, draw {k}: {input:?}"));
    }
    r.merge(envelope);

    // The edges: 40 m/s along each body axis both ways; ω b/2 = 40 m/s about each both ways;
    // and both zero. Each at flaps 0 and 30°, neutral, and with the elevator and rudder at +1.
    let mut edges = B1::part("the edges");
    let omega = SPEED * 2.0 / span;
    let mut states: Vec<(Vec3, Vec3)> = Vec::new();
    for (scale_by, rotating) in [(SPEED, false), (omega, true)] {
        for axis in 0..3 {
            for sign in [1.0, -1.0] {
                let mut v = [0.0; 3];
                v[axis] = sign * scale_by;
                states.push(if rotating { ([0.0; 3], v) } else { (v, [0.0; 3]) });
            }
        }
    }
    states.push(([0.0; 3], [0.0; 3]));
    for (velocity, rates) in states {
        for (elevator, rudder) in [(0.0, 0.0), (1.0, 1.0)] {
            for flaps in [0.0, 1.0] {
                let commands = Commands { elevator, rudder, flaps, ..Commands::default() };
                let input = Input {
                    point: [0.0; 3],
                    velocity,
                    rates,
                    density: DENSITY,
                    commands,
                    ground: None,
                    thrust_n: 0.0,
                    gradient: None,
                };
                let out = try_evaluate(p, &s, &input, &mut scratch);
                edges.record(&out, || format!("the edges: V {velocity:?}, rates {rates:?}, {commands:?}"));
            }
        }
    }
    r.merge(edges);
    r
}

fn run_b1(p: &Prepared) -> B1 {
    let plan = Plan::full();
    let tap = tap::current();
    let parts: Vec<B1> = std::thread::scope(|scope| {
        let (plan, tap) = (&plan, &tap);
        let handles = [
            scope.spawn(move || tap::enter(tap.clone(), || b1_points(p, "grid", &plan.grid))),
            scope.spawn(move || tap::enter(tap.clone(), || b1_sweeps(p, "α sweep", &plan.alpha_sweeps))),
            scope.spawn(move || tap::enter(tap.clone(), || b1_sweeps(p, "Ω̂ sweep", &plan.rate_sweeps))),
            scope.spawn(move || {
                tap::enter(tap.clone(), || {
                    let mut r = b1_points(p, "slice", &plan.slice);
                    r.merge(b1_held_out(p));
                    r
                })
            }),
        ];
        handles.map(|h| h.join().expect("a part of B1")).into_iter().collect()
    });
    let mut r = B1::default();
    for part in parts {
        r.merge(part);
    }
    r
}

fn b1() -> &'static B1 {
    static B1_RUN: OnceLock<B1> = OnceLock::new();
    B1_RUN.get_or_init(|| run_b1(&prepared()))
}

#[test]
#[ignore = "gate B1: the diagnostic's plan and 60,052 held-out evaluations under B as proposed; by hand, in release, once"]
fn gate_b1_b_converges_over_the_plan_and_held_out_points() {
    b1_verdict(b1());
}

/// B1 and B2 on `h`, from one run of B1. A failure of B1 doesn't stop B2's report.
pub(super) fn b1_and_b2_on(h: &Harness) {
    let r = run_b1(&prepared_of(h));
    let one = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| b1_verdict(&r)));
    b2_verdict(&r);
    if let Err(why) = one {
        std::panic::resume_unwind(why);
    }
}

/// B1 and B2 over the diagnostic's grid of α, sideslip and rotation, with every control at each of its
/// stops and the flaps up and down (the second profile revision's gate R4).
pub(super) fn b1_and_b2_at_the_stops_on(h: &Harness) {
    let p = prepared_of(h);
    let grid = diagnostic::at_the_stops();
    let quarter = grid.len().div_ceil(4);
    let mut r = B1::default();
    std::thread::scope(|scope| {
        let p = &p;
        let parts: Vec<_> = grid
            .chunks(quarter)
            .map(|part| scope.spawn(move || b1_points(p, "at the stops", part)))
            .collect();
        parts.into_iter().for_each(|part| r.merge(part.join().expect("a part of the grid")));
    });
    let one = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| b1_verdict(&r)));
    b2_verdict(&r);
    if let Err(why) = one {
        std::panic::resume_unwind(why);
    }
}

fn b1_verdict(r: &B1) {
    for (name, evaluations, failed) in &r.parts {
        println!("B1: {name}: {evaluations} evaluations, {failed} fail");
    }
    println!("B1: the envelope's planes drawn again: {}", r.redrawn);
    for (label, failure) in r.failures.iter().take(20) {
        println!("B1: fails: {label}: {failure}");
    }
    println!(
        "B1: {} failures, {} second solutions, {} sweeps not memoryless",
        r.failures.len(),
        r.second_solutions.len(),
        r.remembered.len()
    );
    for (label, worst) in r.second_solutions.iter().take(10) {
        println!("B1: second solution at {label}: the starts differ by {worst:.3e}");
    }
    for label in r.remembered.iter().take(10) {
        println!("B1: not memoryless: {label}");
    }
    if let Some((m, k, label)) = &r.least_margin {
        println!("B1: the least dominance margin {m:.6e}, {}, at {label}", SYSTEMS[*k]);
    }
    if let Some((n, k, label)) = &r.most_fallbacks {
        println!("B1: the most fallback runs {n} of 4, {}, at {label}", SYSTEMS[*k]);
    }
    if let Some((n, k, label)) = &r.most_updates {
        println!("B1: the most updates {n} of 24, {}, at {label}", SYSTEMS[*k]);
    }
    for (k, system) in SYSTEMS.iter().enumerate() {
        println!(
            "B1: {system}: {} of {} solves have a positive off-diagonal entry",
            r.positive[k], r.solves[k]
        );
    }
    assert!(
        r.failures.is_empty() && r.second_solutions.is_empty() && r.remembered.is_empty(),
        "B1: {} failures, {} second solutions, {} sweeps not memoryless",
        r.failures.len(),
        r.second_solutions.len(),
        r.remembered.len()
    );
}

#[test]
#[ignore = "gate B2: reads B1's run; by hand, in release, once, with it"]
fn gate_b2_the_check_passes_in_every_solve_of_b1() {
    b2_verdict(b1());
}

fn b2_verdict(r: &B1) {
    let mut failed = [0usize; 3];
    for (label, failure) in &r.failures {
        if failure.why == Why::Check {
            failed[failure.system] += 1;
            if failed.iter().sum::<usize>() <= 10 {
                println!("B2: the check fails: {label}: {failure}");
            }
        }
    }
    for (k, system) in SYSTEMS.iter().enumerate() {
        println!(
            "B2: {system}: the check fails in {} solves; {} solves ran and passed it",
            failed[k], r.solves[k]
        );
    }
    assert_eq!(failed, [0, 0, 0], "B2: the check's failures by system");
}

// B3. Unchanged where frozen B settled.

#[derive(Default)]
struct B3 {
    compared: usize,
    unsettled: usize,
    differ: Vec<String>,
    failed: Vec<String>,
}

impl B3 {
    fn merge(&mut self, o: Self) {
        self.compared += o.compared;
        self.unsettled += o.unsettled;
        self.differ.extend(o.differ);
        self.failed.extend(o.failed);
    }
}

/// One B3 comparison, each formulation on its own scratch.
struct Pair<'a> {
    p: &'a Prepared,
    frozen: Scratch,
    proposed: Scratch,
    r: B3,
}

impl<'a> Pair<'a> {
    fn new(p: &'a Prepared) -> Self {
        Self { p, frozen: Scratch::new(p), proposed: Scratch::new(p), r: B3::default() }
    }

    fn one(&mut self, start: Start, input: &Input, label: impl Fn() -> String) {
        let frozen = Settings { start, ..Settings::frozen_bounded() };
        let proposed = Settings { start, ..Settings::bounded() };
        let a = try_evaluate(self.p, &frozen, input, &mut self.frozen).expect("frozen B doesn't fail");
        if a.solves.iter().any(|x| x.status != Status::Settled) {
            self.r.unsettled += 1;
            return;
        }
        self.r.compared += 1;
        match try_evaluate(self.p, &proposed, input, &mut self.proposed) {
            Err(failure) => self.r.failed.push(format!("{}: {failure}", label())),
            Ok(b) => {
                if record_bits(&a, &self.frozen) != record_bits(&b, &self.proposed) {
                    self.r.differ.push(label());
                }
            }
        }
    }
}

fn b3_grid(p: &Prepared, points: &[Point]) -> B3 {
    let mut pair = Pair::new(p);
    for pt in points {
        let input = diagnostic::input(p, pt);
        for start in STARTS {
            pair.one(start, &input, || format!("grid, {}, {start:?}", pt.label()));
        }
    }
    pair.r
}

fn b3_sweeps(p: &Prepared, what: &str, sweeps: &[Vec<Point>]) -> B3 {
    let mut pair = Pair::new(p);
    for (n, sweep) in sweeps.iter().enumerate() {
        for (way, order) in [("up", sweep.iter().collect::<Vec<_>>()), ("down", sweep.iter().rev().collect())]
        {
            for pt in order {
                let input = diagnostic::input(p, pt);
                pair.one(Start::Linear, &input, || format!("{what} {n}, {way}, {}", pt.label()));
            }
        }
    }
    pair.r
}

#[test]
#[ignore = "gate B3: the grid and the sweeps under frozen B and B as proposed; by hand, in release, once"]
fn gate_b3_b_is_frozen_b_to_the_bit_where_frozen_b_settled() {
    let p = prepared();
    let plan = Plan::full();
    let parts: Vec<(&str, B3)> = std::thread::scope(|scope| {
        let (p, plan) = (&p, &plan);
        let handles = [
            ("grid", scope.spawn(move || b3_grid(p, &plan.grid))),
            ("α sweeps", scope.spawn(move || b3_sweeps(p, "α sweep", &plan.alpha_sweeps))),
            ("Ω̂ sweeps", scope.spawn(move || b3_sweeps(p, "Ω̂ sweep", &plan.rate_sweeps))),
        ];
        handles.map(|(name, h)| (name, h.join().expect("a part of B3"))).into_iter().collect()
    });
    let mut r = B3::default();
    for (name, part) in parts {
        println!(
            "B3: {name}: {} compared, {} where frozen B doesn't settle, {} differ, {} fail",
            part.compared,
            part.unsettled,
            part.differ.len(),
            part.failed.len()
        );
        r.merge(part);
    }
    for x in r.differ.iter().take(10) {
        println!("B3: differs: {x}");
    }
    for x in r.failed.iter().take(10) {
        println!("B3: fails: {x}");
    }
    assert!(
        r.differ.is_empty() && r.failed.is_empty(),
        "B3: {} differ and {} fail",
        r.differ.len(),
        r.failed.len()
    );
}

// B4. The fin's floor.

/// B4(c)'s sign test applies where |Cn_free| is at least this (the lead's ruling).
const CN_FLOOR: f64 = 1e-3;

/// d, the least height above the plane of any end of the aircraft's bound segments, and d_fin,
/// of the fin's and its root image's.
fn heights(p: &Prepared, g: &Ground) -> (f64, f64) {
    let height = |e: Vec3| dot(g.normal, e) + g.datum_height;
    let fin = &p.systems[FIN];
    let d_fin = fin
        .strips
        .iter()
        .flat_map(|t| [t.a, t.b])
        .chain(fin.root_images.iter().flatten().flat_map(|[a, b]| [*a, *b]))
        .map(height)
        .fold(f64::INFINITY, f64::min);
    (lowest(p, g), d_fin)
}

#[test]
#[ignore = "gate B4: the ground slice under B as proposed, with and without the fin's own floor; by hand, in release, once"]
fn gate_b4_the_fin_s_floor() {
    b4_on(&the_harness());
}

pub(super) fn b4_on(h: &Harness) {
    let p = prepared_of(h);
    let s = Settings::bounded();
    let as_it_stands = Settings { fin_own_floor: false, ..s };
    let points = diagnostic::slice();
    let mut scratch = Scratch::new(&p);
    let mut f = Vec::new();

    // (a) and (b), and the Cn that (c) needs, over the slice from each start.
    let (mut fin_margin, mut covered) = (f64::INFINITY, HashMap::<String, usize>::new());
    let mut cn: HashMap<(u64, u64, u64, Option<u64>, usize), f64> = HashMap::new();
    for pt in &points {
        let input = diagnostic::input(&p, pt);
        let neither = input.ground.is_none_or(|g| {
            let (d, d_fin) = heights(&p, &g);
            d >= s.floor && d_fin >= s.floor
        });
        let what = pt.height.map_or("free air".to_owned(), |h| format!("h/b {h}"));
        for (k, start) in STARTS.into_iter().enumerate() {
            let label = || format!("{}, {start:?}", pt.label());
            let a = try_evaluate(&p, &Settings { start, ..s }, &input, &mut scratch);
            let a = match a {
                Ok(out) => out,
                Err(failure) => {
                    f.push(format!("(a): {}: {failure}", label()));
                    continue;
                }
            };
            fin_margin = fin_margin.min(a.solves[FIN].margin);
            let key = (
                pt.alpha_deg.to_bits(),
                pt.beta_deg.to_bits(),
                pt.commands.rudder.to_bits(),
                pt.height.map(f64::to_bits),
                k,
            );
            cn.insert(key, coefficients(&p, &a, 0.5 * input.density * SPEED * SPEED)[5]);
            if neither {
                *covered.entry(what.clone()).or_default() += 1;
                let bits = coefficient_bits(&p, &a, &input);
                match try_evaluate(&p, &Settings { start, ..as_it_stands }, &input, &mut scratch) {
                    Ok(b) if coefficient_bits(&p, &b, &input) == bits => {}
                    Ok(_) => f.push(format!("(b): {}: not the floor as it stands to the bit", label())),
                    Err(failure) => f.push(format!("(b): {}: as it stands, {failure}", label())),
                }
            }
        }
    }
    println!("B4 (a): the fin's least dominance margin over the slice {fin_margin:.6e}");
    let mut by_height: Vec<_> = covered.into_iter().collect();
    by_height.sort();
    println!(
        "B4 (b): evaluations where neither floor acts on the fin's own images, by height: {by_height:?}"
    );

    // (c) Cn's sign against free air's, at h/b 0.19, 0.25 and 0.3, β ±10° and ±20°, where
    // |Cn_free| ≥ 1e-3; the points below that are reported (the lead's ruling).
    let (mut checked, mut smallest) = (0, f64::INFINITY);
    let mut exempt: BTreeMap<(String, String), usize> = BTreeMap::new();
    for pt in &points {
        let Some(h) = pt.height else { continue };
        if !([0.19, 0.25, 0.3].contains(&h) && [10.0, -10.0, 20.0, -20.0].contains(&pt.beta_deg)) {
            continue;
        }
        for (k, start) in STARTS.into_iter().enumerate() {
            let key = |height: Option<u64>| {
                (pt.alpha_deg.to_bits(), pt.beta_deg.to_bits(), pt.commands.rudder.to_bits(), height, k)
            };
            let (Some(&ground), Some(&free)) = (cn.get(&key(Some(h.to_bits()))), cn.get(&key(None))) else {
                f.push(format!("(c): {}, {start:?}: no Cn, the evaluation failed", pt.label()));
                continue;
            };
            if free.abs() < CN_FLOOR {
                println!(
                    "B4 (c): exempt: α {}°, β {}°, rudder {}, h/b {h}, {start:?}: Cn_free {free:+.6e}, Cn_ground {ground:+.6e}",
                    pt.alpha_deg, pt.beta_deg, pt.commands.rudder
                );
                *exempt
                    .entry((format!("β {}°", pt.beta_deg), format!("rudder {}", pt.commands.rudder)))
                    .or_default() += 1;
                continue;
            }
            checked += 1;
            smallest = smallest.min(free.abs());
            if (ground > 0.0) != (free > 0.0) || (ground < 0.0) != (free < 0.0) {
                f.push(format!("(c): {}, {start:?}: Cn {ground:+.6e}, free air's {free:+.6e}", pt.label()));
            }
        }
    }
    println!("B4 (c): {checked} signs compared; free air's smallest |Cn| among them {smallest:.3e}");
    println!(
        "B4 (c): {} exempt, |Cn_free| < {CN_FLOOR:e}, by β and rudder: {exempt:?}",
        exempt.values().sum::<usize>()
    );

    // (d) Across the fin floor's start, ±1e-9 b in h, at β 10°, rudder 0, the linear start,
    // restated by the lead's ruling after the run (14 December): the floor's own change, the
    // change with the fin's own floor less the change without it. Each change is reported.
    const NAMES: [&str; 6] = ["CX", "CY", "CZ", "Cl", "Cm", "Cn"];
    let b = p.reference.span;
    for alpha_deg in [0.0, 5.0, 10.0, tail_strike_deg()] {
        let alpha = alpha_deg * DEG;
        let normal = [fdlibm::sin(alpha), 0.0, -fdlibm::cos(alpha)];
        // Every height above the plane is h + n · (e − the legacy wing point), so d_fin = d_min at
        // h₀ = d_min − min n · (e − the wing point) over the fin's and its root image's ends.
        let probe = Ground { normal, datum_height: -dot(normal, LEGACY_WING_POINT) };
        let h0 = s.floor - heights(&p, &probe).1;
        let at = |settings: &Settings, h_over_b: f64, scratch: &mut Scratch| {
            let pt = Point {
                alpha_deg,
                beta_deg: 10.0,
                rate: 0.0,
                commands: Commands::default(),
                height: Some(h_over_b),
            };
            let input = diagnostic::input(&p, &pt);
            let (d, d_fin) = heights(&p, &input.ground.expect("a plane"));
            let c = try_evaluate(&p, settings, &input, scratch)
                .map(|out| coefficients(&p, &out, 0.5 * input.density * SPEED * SPEED));
            (c, d, d_fin)
        };
        let (lo_on, d_lo, fin_lo) = at(&s, h0 / b - 1e-9, &mut scratch);
        let (hi_on, d_hi, fin_hi) = at(&s, h0 / b + 1e-9, &mut scratch);
        let (lo_off, ..) = at(&as_it_stands, h0 / b - 1e-9, &mut scratch);
        let (hi_off, ..) = at(&as_it_stands, h0 / b + 1e-9, &mut scratch);
        match (lo_on, hi_on, lo_off, hi_off) {
            (Ok(lo_on), Ok(hi_on), Ok(lo_off), Ok(hi_off)) => {
                let on: [f64; 6] = std::array::from_fn(|i| hi_on[i] - lo_on[i]);
                let off: [f64; 6] = std::array::from_fn(|i| hi_off[i] - lo_off[i]);
                let floor: [f64; 6] = std::array::from_fn(|i| on[i] - off[i]);
                // The largest |x| and where, carrying a NaN, which f64::max would drop.
                let largest = |x: &[f64; 6]| {
                    (0..6).fold((0.0_f64, 0), |(m, k), i| {
                        let a = x[i].abs();
                        if m.is_nan() {
                            (m, k)
                        } else if a.is_nan() || a > m {
                            (a, i)
                        } else {
                            (m, k)
                        }
                    })
                };
                let ((on_max, on_at), (off_max, off_at), (worst, worst_at)) =
                    (largest(&on), largest(&off), largest(&floor));
                println!(
                    "B4 (d): α {alpha_deg:.2}°: h₀/b {:.6}, d {d_lo:.6} to {d_hi:.6} m, d_fin {fin_lo:.9} to {fin_hi:.9} m",
                    h0 / b
                );
                println!(
                    "B4 (d): α {alpha_deg:.2}°: reported: with the fin's own floor the largest change {on_max:.3e} ({}), without it {off_max:.3e} ({})",
                    NAMES[on_at], NAMES[off_at]
                );
                println!(
                    "B4 (d): α {alpha_deg:.2}°: the floor's own change, the largest {worst:.3e} ({}); by coefficient {}",
                    NAMES[worst_at],
                    (0..6).map(|i| format!("{} {:+.3e}", NAMES[i], floor[i])).collect::<Vec<_>>().join(", ")
                );
                if worst > 1e-9 || floor.iter().any(|x| x.is_nan()) {
                    f.push(format!("(d): α {alpha_deg}°: the floor's own change is {worst:e} over ±1e-9 b"));
                }
            }
            (lo_on, hi_on, lo_off, hi_off) => f.push(format!(
                "(d): α {alpha_deg}°: with the floor {:?}, {:?}; without it {:?}, {:?}",
                lo_on.err(),
                hi_on.err(),
                lo_off.err(),
                hi_off.err()
            )),
        }
    }
    for x in f.iter().take(20) {
        println!("B4: {x}");
    }
    assert!(f.is_empty(), "B4: {} failures", f.len());
}

// B6. Failing closed: each of proposal 3's conditions, forced, returns the error and no force.

/// Two strips of span 1 m and chord 1 m on the thin airfoil, the second 0.05 m behind the
/// first, with no controls. Each bound vortex is 0.05 m from the other's control point, so each
/// row's off-diagonal entry, about k / (2π · 0.05) with k ≈ π c, is near 10, past the diagonal's
/// 1 + c / w ≈ 2: neither row is strictly dominant.
fn tandem() -> Prepared {
    let strip = |x: f64| {
        let (a, b) = ([x, -0.5, 0.0], [x, 0.5, 0.0]);
        Strip::new(a, b, scale(add(a, b), 0.5), sub(b, a), 1.0, 0.0, 0)
    };
    let wing = System::new(vec![strip(0.0), strip(-0.05)], Vec::new(), false, None);
    let reference = Reference { area: 2.0, span: 1.0, mac: 1.0, mean_point: [0.0; 3] };
    Prepared::new(
        [wing, System::empty(), System::empty()],
        vec![(WING, 0..2)],
        vec![thin_airfoil()],
        reference,
        Body::default(),
        1.0,
        None,
    )
}

/// α 2°, 40 m/s, in free air.
fn tandem_input() -> Input {
    Input {
        point: [0.0; 3],
        velocity: [SPEED * fdlibm::cos(2.0 * DEG), 0.0, SPEED * fdlibm::sin(2.0 * DEG)],
        rates: [0.0; 3],
        density: DENSITY,
        commands: Commands::default(),
        ground: None,
        thrust_n: 0.0,
        gradient: None,
    }
}

#[test]
fn gate_b6_k_b_1_fails_at_a_point_that_needs_more_updates() {
    let p = prepared();
    let mut s = Scratch::new(&p);
    let pt = Point { alpha_deg: 30.0, beta_deg: 0.0, rate: 0.0, commands: Commands::default(), height: None };
    let input = diagnostic::input(&p, &pt);
    let out = try_evaluate(&p, &Settings::bounded(), &input, &mut s).expect("B as proposed settles at α 30°");
    assert!(out.solves[WING].iterations > 1, "the wing needs more than one update: {:?}", out.solves[WING]);
    let failure = try_evaluate(&p, &checked(1, 4), &input, &mut s).err();
    assert_eq!(failure, Some(Failure { system: WING, why: Why::StillChanging }));
}

#[test]
fn gate_b6_the_fallback_at_0_runs_fails_at_the_traced_cycle() {
    let p = prepared();
    let mut s = Scratch::new(&p);
    // The B note's traced case (section 1): α 10°, flaps 30°, Ω̂ +0.4, from the decoupled start.
    let commands = spin_commands(Controls::Neutral, 1.0, 30.0);
    let pt = Point { alpha_deg: 10.0, beta_deg: 0.0, rate: 0.4, commands, height: None };
    let input = diagnostic::input(&p, &pt);
    let decoupled = |settings: Settings| Settings { start: Start::Decoupled, ..settings };
    let frozen = try_evaluate(&p, &decoupled(Settings::frozen_bounded()), &input, &mut s)
        .expect("frozen B doesn't fail");
    assert_eq!(frozen.solves[WING].status, Status::Cycle, "frozen B cycles there: {:?}", frozen.solves[WING]);
    let failure = try_evaluate(&p, &decoupled(checked(24, 0)), &input, &mut s).err();
    assert_eq!(failure, Some(Failure { system: WING, why: Why::Cycle }));
}

#[test]
fn gate_b6_a_row_that_isn_t_strictly_dominant_fails_the_check() {
    let p = tandem();
    let mut s = Scratch::new(&p);
    let failure = try_evaluate(&p, &Settings::bounded(), &tandem_input(), &mut s).err();
    assert_eq!(failure, Some(Failure { system: WING, why: Why::Check }));
}

#[test]
fn gate_b6_a_nan_in_an_onset_fails_as_not_finite() {
    let p = prepared();
    let mut s = Scratch::new(&p);
    let pt = Point { alpha_deg: 4.0, beta_deg: 0.0, rate: 0.0, commands: Commands::default(), height: None };
    let mut input = diagnostic::input(&p, &pt);
    input.velocity[0] = f64::NAN;
    let failure = try_evaluate(&p, &Settings::bounded(), &input, &mut s).err();
    assert_eq!(failure, Some(Failure { system: WING, why: Why::NonFinite }));
}

/// Revision (c): the check isn't skipped on a solve that would have converged.
#[test]
fn gate_b6_the_check_fails_where_frozen_b_would_settle() {
    let p = tandem();
    let mut s = Scratch::new(&p);
    let frozen = try_evaluate(&p, &Settings::frozen_bounded(), &tandem_input(), &mut s)
        .expect("frozen B doesn't fail");
    let r = frozen.solves[WING];
    assert!(r.status == Status::Settled && r.residual <= 1e-6, "frozen B settles: {r:?}");
    let failure = try_evaluate(&p, &Settings::bounded(), &tandem_input(), &mut s).err();
    assert_eq!(failure, Some(Failure { system: WING, why: Why::Check }));
}

// B7. The cost.

/// The check's own time per solve, ns, measured alone: after each input's evaluation under B
/// as proposed, each system's check on its M, over 100 repetitions. The median by system.
fn check_time(p: &Prepared, inputs: &[Input]) -> [f64; 3] {
    let mut scratch = Scratch::new(p);
    let mut times: [Vec<f64>; 3] = Default::default();
    for input in inputs {
        try_evaluate(p, &Settings::bounded(), input, &mut scratch)
            .expect("B as proposed settles on the cost's cases");
        for (work, times) in scratch.work.iter().zip(&mut times) {
            let start = Instant::now();
            for _ in 0..100 {
                black_box(Context::check(black_box(work)));
            }
            times.push(start.elapsed().as_secs_f64() * 1e9 / 100.0);
        }
    }
    times.map(|mut t| {
        t.sort_by(f64::total_cmp);
        t[t.len() / 2]
    })
}

#[test]
#[ignore = "gate B7: the cost harness, frozen B and B as proposed interleaved on each set; by hand, in release, once"]
fn gate_b7_b_costs_at_most_10_or_5_percent_more_at_the_median_and_50_at_p99() {
    let p = prepared();
    let mut f = Vec::new();
    for (set, cases) in sets() {
        let inputs: Vec<Input> = cases.iter().map(|c| cases::input(&p, c)).collect();
        let [frozen, proposed] =
            interleaved(&p, &Settings::frozen_bounded(), &Settings::bounded(), &inputs, EVALUATIONS);
        let median = proposed.time_us[0] / frozen.time_us[0];
        let p99 = proposed.time_us[1] / frozen.time_us[1];
        // The median's bound: 1.10 in free air (the lead's ruling), 1.05 in ground effect.
        let bound = if set == "free air" { 1.10 } else { 1.05 };
        println!(
            "B7: {set}: frozen B median {:.2} µs, p99 {:.2}; B as proposed median {:.2} µs, p99 {:.2}; ratios {median:.4} (bound {bound}) and {p99:.4} (bound 1.5)",
            frozen.time_us[0], frozen.time_us[1], proposed.time_us[0], proposed.time_us[1]
        );
        let check = check_time(&p, &inputs);
        println!(
            "B7: {set}: the check alone, median per solve: wing {:.1} ns, tail {:.1} ns, fin {:.1} ns; {:.1} ns per evaluation",
            check[0],
            check[1],
            check[2],
            check.iter().sum::<f64>()
        );
        if median > bound || median.is_nan() {
            f.push(format!("{set}: the median is {median:.4} times frozen B's"));
        }
        if p99 > 1.5 || p99.is_nan() {
            f.push(format!("{set}: the p99 is {p99:.4} times frozen B's"));
        }
    }
    assert!(f.is_empty(), "B7:\n{}", f.join("\n"));
}
