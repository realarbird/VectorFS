//! The diagnostic past stall (m7-strip-profile.md, "Step 2's diagnostic past stall", as
//! m7-strip-step2.md's item 5 amends it) and its ground slice (m7-strip-step2.md, "The
//! diagnostic past stall"). Reported, not gated. The profile commit binds it to the profile, and
//! it runs once.
//!
//! The text's measures, as written:
//! - a point converges if ρ ≤ 10⁻⁶ and ρ at K is no larger than at K/2, in each of the three
//!   solves, the trend applying only where ρ at K exceeds 10⁻¹² (the lead, 13 December); B also
//!   needs its set settled (a cycle or a set still changing at the 16th update is its reason);
//! - uniqueness: from the three starts, the converged CL, Cl and Cn agree within 10⁻⁶;
//! - a jump: a step in a refined sweep where a coefficient changes by more than 10⁻³, and by
//!   more than ten times the larger of its neighboring steps' changes;
//! - memorylessness: each sweep, run upward and downward, gives bitwise-identical values;
//! - B minus D where both converge, and the cost, iterations × strips², summed over the solves.
//!
//! Readings, stated before any run:
//! - **The spin controls.** Pro-spin is the elevator's command +1 (trailing edge up, the
//!   legacy's nose-up sign) and the rudder's command +1 with a positive rotation, −1 with a
//!   negative one. A positive rudder command yaws the nose right, which a positive rotation
//!   about the velocity does. Recovery is the rudder's opposite, the elevator neutral. The
//!   aileron is neutral in both. At Ω̂ 0 the grid's point takes the positive rotation's rudder.
//! - **The Ω̂ sweeps** of pro-spin and recovery split at 0, each half with its own rudder, so the
//!   controls are fixed along a sweep. Neutral's runs from −0.4 to 0.4 whole.
//! - **The α sweeps:** 10° to 90°, every 0.1° to 40° and every 0.5° beyond; and −10° to −30°
//!   every 0.1°, the grid's negative side ending there.
//! - The sweeps run from the linear start, production's, with one scratch: up, then down.
//! - CL is the force along (sin α, 0, −cos α) over q S; Cl and Cn are the body's rolling and
//!   yawing moments about the datum over q S b. Jumps are looked for in the six body
//!   coefficients.
//! - M_C's refactorizations are each solve's factorizations after its first, summed over the
//!   three, as the cost has them.
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::StripAerodynamicsDefinition;
use vfs_core::math::{DEG, Vec3, dot};

use super::cases::{LEGACY_WING_POINT, SPEED, at_counts};
use super::checks::{coefficients, flight};
use super::evaluate::{Commands, Failure, Ground, Input, Output, Scratch, Settings, try_evaluate};
use super::geometry::{FIN, Prepared, prepare};
use super::solve::{Formulation, Start, Status};

/// The residual a converged point reaches (the profile note's measure 1).
pub(crate) const RESIDUAL: f64 = 1e-6;
/// Measure 1's trend clause applies only where ρ at K exceeds this, round-off (the lead, 13
/// December). A point that converges only because of it is counted.
pub(crate) const TREND_FLOOR: f64 = 1e-12;
/// Uniqueness's agreement in CL, Cl and Cn (measure 2).
pub(crate) const AGREEMENT: f64 = 1e-6;
/// A jump's least change (measure 3).
pub(crate) const JUMP: f64 = 1e-3;
/// A jump is this many times its neighbors' larger change (measure 3).
pub(crate) const JUMP_RATIO: f64 = 10.0;
/// The tail-strike pitch on the gear, struts extended (m7-strip-step2.md, item 6): the
/// half-tail's root trailing edge (x −5.1918, z +0.05) meets the plane through the main
/// wheels' contact, which on version 1 is at x −0.25, z +1.38.
pub(crate) fn tail_strike_deg() -> f64 {
    if crate::stance::on_the_first() {
        return fdlibm::atan((1.38 - 0.05) / (5.1918 - 0.25)) / DEG;
    }
    let main = &super::wheels::version_2(crate::aircraft::trainer()).gear[1];
    fdlibm::atan((main.position[2] + main.radius - 0.05) / (5.1918 + main.position[0])) / DEG
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Controls {
    Neutral,
    ProSpin,
    Recovery,
}

/// A control setting's commands, with the rotation's side (±1) and the flaps.
pub(crate) fn spin_commands(controls: Controls, side: f64, flaps_deg: f64) -> Commands {
    let flaps = flaps_deg / 30.0;
    match controls {
        Controls::Neutral => Commands { flaps, ..Commands::default() },
        Controls::ProSpin => Commands { elevator: 1.0, rudder: side, flaps, ..Commands::default() },
        Controls::Recovery => Commands { rudder: -side, flaps, ..Commands::default() },
    }
}

fn side(rate: f64) -> f64 {
    if rate < 0.0 { -1.0 } else { 1.0 }
}

/// One point: the datum's flow at V 40 m/s, rotating about the velocity at Ω̂, with its commands
/// and, in the ground slice, h/b over gate 4's level plane.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Point {
    pub(crate) alpha_deg: f64,
    pub(crate) beta_deg: f64,
    pub(crate) rate: f64,
    pub(crate) commands: Commands,
    pub(crate) height: Option<f64>,
}

impl Point {
    fn spin(alpha_deg: f64, beta_deg: f64, rate: f64, controls: Controls, flaps_deg: f64, side: f64) -> Self {
        Self { alpha_deg, beta_deg, rate, commands: spin_commands(controls, side, flaps_deg), height: None }
    }
    pub(crate) fn label(&self) -> String {
        let c = &self.commands;
        let mut s = format!("α {}°, β {}°, Ω̂ {}", self.alpha_deg, self.beta_deg, self.rate);
        s += &format!(", elevator {}, rudder {}, flaps {}", c.elevator, c.rudder, c.flaps);
        if c.aileron != 0.0 {
            s += &format!(", ailerons {}", c.aileron);
        }
        if let Some(h) = self.height {
            s += &format!(", h/b {h}");
        }
        s
    }
}

/// The input: the velocity (cos α cos β, sin β, sin α cos β) V, the rotation along it, and the
/// ground as gate 4's amendment 3 has it, h the legacy wing point's height.
pub(crate) fn input(p: &Prepared, pt: &Point) -> Input {
    let alpha = pt.alpha_deg * DEG;
    let mut i = flight(p, alpha, pt.beta_deg * DEG, SPEED, pt.rate, pt.commands);
    i.ground = pt.height.map(|h| {
        let normal = [fdlibm::sin(alpha), 0.0, -fdlibm::cos(alpha)];
        Ground { normal, datum_height: h * p.reference.span - dot(normal, LEGACY_WING_POINT) }
    });
    i
}

const ALPHAS: [f64; 28] = [
    10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0, 18.0, 19.0, 20.0, 22.0, 25.0, 30.0, 35.0, 40.0, 50.0,
    60.0, 75.0, 90.0, -10.0, -12.0, -14.0, -16.0, -18.0, -20.0, -25.0, -30.0,
];
const BETAS: [f64; 7] = [0.0, 5.0, -5.0, 10.0, -10.0, 20.0, -20.0];
const RATES: [f64; 7] = [0.0, 0.1, -0.1, 0.2, -0.2, 0.4, -0.4];
const CONTROLS: [Controls; 3] = [Controls::Neutral, Controls::ProSpin, Controls::Recovery];
const FLAPS: [f64; 2] = [0.0, 30.0];

/// The grid's 8,232 points.
pub(crate) fn grid() -> Vec<Point> {
    let mut v = Vec::new();
    for &a in &ALPHAS {
        for &b in &BETAS {
            for &r in &RATES {
                for &c in &CONTROLS {
                    for &f in &FLAPS {
                        v.push(Point::spin(a, b, r, c, f, side(r)));
                    }
                }
            }
        }
    }
    v
}

/// The grid's α, sideslip, rotation and flaps with the elevator, the ailerons and the rudder each at both
/// of its stops, every combination: 21,952 points (the second profile revision's gate R4).
pub(crate) fn at_the_stops() -> Vec<Point> {
    const ENDS: [f64; 2] = [1.0, -1.0];
    let mut v = Vec::new();
    for mut point in grid().into_iter().step_by(CONTROLS.len() * FLAPS.len()) {
        for flaps in [0.0, 1.0] {
            for elevator in ENDS {
                for aileron in ENDS {
                    for rudder in ENDS {
                        point.commands = Commands { elevator, aileron, rudder, flaps, trim: 0.0 };
                        v.push(point);
                    }
                }
            }
        }
    }
    v
}

/// The refined α sweeps: for each β, Ω̂, control setting and flap setting, the positive and
/// the negative sweep.
pub(crate) fn alpha_sweeps() -> Vec<Vec<Point>> {
    let positive: Vec<f64> =
        (100..=400).map(|k| f64::from(k) / 10.0).chain((81..=180).map(|k| f64::from(k) / 2.0)).collect();
    let negative: Vec<f64> = (100..=300).map(|k| -f64::from(k) / 10.0).collect();
    let mut v = Vec::new();
    for &b in &BETAS {
        for &r in &RATES {
            for &c in &CONTROLS {
                for &f in &FLAPS {
                    for alphas in [&positive, &negative] {
                        v.push(alphas.iter().map(|&a| Point::spin(a, b, r, c, f, side(r))).collect());
                    }
                }
            }
        }
    }
    v
}

/// The refined Ω̂ sweeps: for each α, β and flap setting, neutral's whole and each spin
/// setting's two halves.
pub(crate) fn rate_sweeps() -> Vec<Vec<Point>> {
    let mut v = Vec::new();
    for &a in &ALPHAS {
        for &b in &BETAS {
            for &f in &FLAPS {
                v.push(
                    (-40..=40)
                        .map(|k| Point::spin(a, b, f64::from(k) / 100.0, Controls::Neutral, f, 1.0))
                        .collect(),
                );
                for c in [Controls::ProSpin, Controls::Recovery] {
                    v.push((0..=40).map(|k| Point::spin(a, b, f64::from(k) / 100.0, c, f, 1.0)).collect());
                    v.push((-40..=0).map(|k| Point::spin(a, b, f64::from(k) / 100.0, c, f, -1.0)).collect());
                }
            }
        }
    }
    v
}

/// The ground slice's heights: h/b 0.19, 0.25 and 0.3, then 0.1 and free air for reference.
pub(crate) const SLICE_HEIGHTS: [Option<f64>; 5] = [Some(0.19), Some(0.25), Some(0.3), Some(0.1), None];

/// The ground slice's 1,275 points (m7-strip-step2.md): each of its heights; α 0° to 15° every
/// 1° and the tail strike; β 0, ±10° and ±20°; the rudder 0 and ±1.
pub(crate) fn slice() -> Vec<Point> {
    let alphas: Vec<f64> = (0..=15).map(f64::from).chain([tail_strike_deg()]).collect();
    let mut v = Vec::new();
    for height in SLICE_HEIGHTS {
        for &alpha_deg in &alphas {
            for beta_deg in [0.0, 10.0, -10.0, 20.0, -20.0] {
                for rudder in [0.0, 1.0, -1.0] {
                    v.push(Point {
                        alpha_deg,
                        beta_deg,
                        rate: 0.0,
                        commands: Commands { rudder, ..Commands::default() },
                        height,
                    });
                }
            }
        }
    }
    v
}

/// Why a point didn't converge, in its first failing solve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Reason {
    Cycle {
        system: usize,
    },
    StillChanging {
        system: usize,
    },
    Residual {
        system: usize,
        residual: f64,
        residual_half: f64,
    },
    /// B as proposed failed closed (m7-strip-b.md, proposal 3).
    Failed(Failure),
}

/// One evaluation's outcome.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Outcome {
    pub(crate) coefficients: [f64; 6],
    /// CL, Cl and Cn.
    pub(crate) unique: [f64; 3],
    pub(crate) reason: Option<Reason>,
    /// The largest final ρ over the solves, and the same solve's at K/2.
    pub(crate) residual: [f64; 2],
    /// Converged, with a solve that does so only by the trend's floor.
    pub(crate) by_the_floor: bool,
    pub(crate) refactorizations: u32,
    /// Iterations × strips², summed over the solves.
    pub(crate) cost: u64,
    /// The fin's least bound-segment height above the plane, and whether the floor acts.
    pub(crate) fin_root: Option<(f64, bool)>,
}

/// Measure 1 on one solve's residuals, ρ at K and at K/2: ρ ≤ 10⁻⁶, and no larger than at K/2
/// where ρ exceeds the trend's floor. Fails on any value that isn't a number, at K or at K/2:
/// the floor exempts only the trend's comparison at round-off, not a NaN (the lead's review of
/// `e1f947f`).
pub(crate) fn residual_converges(residual: f64, residual_half: f64) -> bool {
    residual <= RESIDUAL && !residual_half.is_nan() && (residual <= TREND_FLOOR || residual <= residual_half)
}

/// The solve converges by measure 1 only because ρ at K is at the trend's floor: measure 1 as
/// first written, the trend applying everywhere, would fail it.
pub(crate) fn only_by_the_floor(residual: f64, residual_half: f64) -> bool {
    let as_written = residual <= RESIDUAL && residual <= residual_half;
    residual_converges(residual, residual_half) && !as_written
}

/// The measure of convergence for one evaluation's solves.
pub(crate) fn reason(out: &Output) -> Option<Reason> {
    for (system, r) in out.solves.iter().enumerate() {
        match r.status {
            Status::Cycle => return Some(Reason::Cycle { system }),
            Status::StillChanging => return Some(Reason::StillChanging { system }),
            Status::Settled | Status::Iterated => {}
        }
        if !residual_converges(r.residual, r.residual_half) {
            return Some(Reason::Residual { system, residual: r.residual, residual_half: r.residual_half });
        }
    }
    None
}

fn least(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(f64::INFINITY, f64::min)
}

fn outcome(p: &Prepared, s: &Settings, pt: &Point, scratch: &mut Scratch) -> Outcome {
    let i = input(p, pt);
    let out = match try_evaluate(p, s, &i, scratch) {
        Ok(out) => out,
        Err(failure) => {
            return Outcome {
                coefficients: [f64::NAN; 6],
                unique: [f64::NAN; 3],
                reason: Some(Reason::Failed(failure)),
                residual: [f64::NAN; 2],
                by_the_floor: false,
                refactorizations: 0,
                cost: 0,
                fin_root: None,
            };
        }
    };
    let q = 0.5 * i.density * SPEED * SPEED;
    let c = coefficients(p, &out, q);
    let alpha = pt.alpha_deg * DEG;
    let lift = [fdlibm::sin(alpha), 0.0, -fdlibm::cos(alpha)];
    let worst = out.solves.iter().max_by(|a, b| a.residual.total_cmp(&b.residual)).unwrap();
    let fin_root = i.ground.map(|g| {
        let height = |v: Vec3| dot(g.normal, v) + g.datum_height;
        let fin = least(p.systems[FIN].strips.iter().flat_map(|t| [height(t.a), height(t.b)]));
        let mut d = least(p.systems.iter().flat_map(|y| &y.strips).flat_map(|t| [height(t.a), height(t.b)]));
        if s.floor_counts_root_images {
            let images = p.systems.iter().flat_map(|y| y.root_images.iter().flatten());
            d = d.min(least(images.flat_map(|[a, b]| [height(*a), height(*b)])));
        }
        (fin, d < s.floor)
    });
    let reason = reason(&out);
    Outcome {
        coefficients: c,
        unique: [dot(out.force, lift) / (q * p.reference.area), c[3], c[5]],
        reason,
        residual: [worst.residual, worst.residual_half],
        by_the_floor: reason.is_none()
            && out.solves.iter().any(|r| only_by_the_floor(r.residual, r.residual_half)),
        refactorizations: out.solves.iter().map(|r| r.factorizations.saturating_sub(1)).sum(),
        cost: out
            .solves
            .iter()
            .zip(&p.systems)
            .map(|(r, y)| u64::from(r.iterations) * (y.len() as u64).pow(2))
            .sum(),
        fin_root,
    }
}

/// The formulations, as the diagnostic names them.
pub(crate) fn formulations() -> [(&'static str, Settings); 4] {
    [
        ("B", Settings::bounded()),
        ("D at ω 0.05", Settings::damped(0.05)),
        ("D at ω 0.1", Settings::damped(0.1)),
        ("D at ω 0.2", Settings::damped(0.2)),
    ]
}

pub(crate) const STARTS: [Start; 3] = [Start::Linear, Start::Zero, Start::Decoupled];

/// What one formulation's run found on a set of points.
#[derive(Clone, Debug, Default)]
pub(crate) struct Points {
    /// Per point, per start (linear, zero, decoupled).
    pub(crate) outcomes: Vec<[Outcome; 3]>,
    /// Points where the converged starts disagree, with the largest disagreement.
    pub(crate) second_solutions: Vec<(usize, f64)>,
}

impl Points {
    pub(crate) fn non_converged(&self) -> impl Iterator<Item = (usize, usize, Reason)> + '_ {
        self.outcomes
            .iter()
            .enumerate()
            .flat_map(|(i, o)| o.iter().enumerate().filter_map(move |(k, x)| x.reason.map(|r| (i, k, r))))
    }
}

/// Each point from the three starts.
pub(crate) fn run_points(p: &Prepared, settings: &Settings, points: &[Point]) -> Points {
    let mut scratch = Scratch::new(p);
    let mut r = Points::default();
    for (i, pt) in points.iter().enumerate() {
        let o = STARTS.map(|start| outcome(p, &Settings { start, ..*settings }, pt, &mut scratch));
        let converged: Vec<&Outcome> = o.iter().filter(|x| x.reason.is_none()).collect();
        let mut worst = 0.0f64;
        for a in &converged {
            for b in &converged {
                for k in 0..3 {
                    worst = worst.max((a.unique[k] - b.unique[k]).abs());
                }
            }
        }
        if worst > AGREEMENT {
            r.second_solutions.push((i, worst));
        }
        r.outcomes.push(o);
    }
    r
}

/// A jump: the sweep, the step's index (between points k and k + 1), the coefficient, the
/// change and the neighbors' larger change.
pub(crate) type Jump = (usize, usize, usize, f64, f64);

/// The jumps in one sweep's coefficients. A step that isn't finite is a jump, whatever its
/// neighbors.
pub(crate) fn jumps(sweep: usize, values: &[[f64; 6]]) -> Vec<Jump> {
    let mut v = Vec::new();
    if values.len() < 3 {
        return v;
    }
    let steps: Vec<[f64; 6]> =
        values.windows(2).map(|w| std::array::from_fn(|j| (w[1][j] - w[0][j]).abs())).collect();
    for k in 0..steps.len() {
        for j in 0..6 {
            let before = if k > 0 { steps[k - 1][j] } else { 0.0 };
            let after = if k + 1 < steps.len() { steps[k + 1][j] } else { 0.0 };
            let neighbors = before.max(after);
            let step = steps[k][j];
            if !step.is_finite() || (step > JUMP && step > JUMP_RATIO * neighbors) {
                v.push((sweep, k, j, steps[k][j], neighbors));
            }
        }
    }
    v
}

/// What one formulation's sweeps found.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sweeps {
    pub(crate) evaluations: usize,
    pub(crate) jumps: Vec<Jump>,
    /// Sweeps whose downward run differs from the upward in any bit, with the first point.
    pub(crate) remembered: Vec<(usize, usize)>,
    /// Non-converged evaluations met along the sweeps (upward).
    pub(crate) non_converged: usize,
    /// Evaluations converged only by the trend's floor (upward).
    pub(crate) by_the_floor: usize,
}

/// The sweeps, from the linear start, up and then down with one scratch.
pub(crate) fn run_sweeps(p: &Prepared, settings: &Settings, sweeps: &[Vec<Point>]) -> Sweeps {
    let settings = Settings { start: Start::Linear, ..*settings };
    let mut scratch = Scratch::new(p);
    let mut r = Sweeps::default();
    for (n, sweep) in sweeps.iter().enumerate() {
        let up: Vec<Outcome> = sweep.iter().map(|pt| outcome(p, &settings, pt, &mut scratch)).collect();
        let mut down: Vec<Outcome> =
            sweep.iter().rev().map(|pt| outcome(p, &settings, pt, &mut scratch)).collect();
        down.reverse();
        r.evaluations += 2 * sweep.len();
        r.non_converged += up.iter().filter(|o| o.reason.is_some()).count();
        r.by_the_floor += up.iter().filter(|o| o.by_the_floor).count();
        if let Some(k) = up
            .iter()
            .zip(&down)
            .position(|(a, b)| a.coefficients.map(f64::to_bits) != b.coefficients.map(f64::to_bits))
        {
            r.remembered.push((n, k));
        }
        let values: Vec<[f64; 6]> = up.iter().map(|o| o.coefficients).collect();
        r.jumps.extend(jumps(n, &values));
    }
    r
}

/// One formulation's whole diagnostic.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub(crate) name: &'static str,
    pub(crate) settings: Settings,
    pub(crate) grid: Points,
    pub(crate) alpha: Sweeps,
    pub(crate) rate: Sweeps,
    pub(crate) slice: Points,
    /// The slice again with the floor counting the fin's root image (exploration).
    pub(crate) slice_with_root_images: Points,
}

impl Run {
    /// The profile note's qualification: no non-converged point, no second solution, no jump.
    pub(crate) fn qualifies(&self) -> bool {
        self.grid.non_converged().next().is_none()
            && self.grid.second_solutions.is_empty()
            && self.alpha.jumps.is_empty()
            && self.rate.jumps.is_empty()
    }
}

/// The sets a run covers, so the evaluator's own tests can run a thinner one.
pub(crate) struct Plan {
    pub(crate) grid: Vec<Point>,
    pub(crate) alpha_sweeps: Vec<Vec<Point>>,
    pub(crate) rate_sweeps: Vec<Vec<Point>>,
    pub(crate) slice: Vec<Point>,
}

impl Plan {
    pub(crate) fn full() -> Self {
        Self { grid: grid(), alpha_sweeps: alpha_sweeps(), rate_sweeps: rate_sweeps(), slice: slice() }
    }
}

/// Every formulation over the plan, one thread each, at the profile's counts (16, 8 and 8).
pub(crate) fn run(
    d: &StripAerodynamicsDefinition,
    wing_area: f64,
    prop_diameter: f64,
    plan: &Plan,
) -> Vec<Run> {
    let p = prepare(&at_counts(d, 16, 8, 8), wing_area, prop_diameter).expect("the definition prepares");
    std::thread::scope(|scope| {
        let handles: Vec<_> = formulations()
            .into_iter()
            .map(|(name, settings)| {
                let p = &p;
                scope.spawn(move || {
                    let explore = Settings { floor_counts_root_images: true, ..settings };
                    Run {
                        name,
                        settings,
                        grid: run_points(p, &settings, &plan.grid),
                        alpha: run_sweeps(p, &settings, &plan.alpha_sweeps),
                        rate: run_sweeps(p, &settings, &plan.rate_sweeps),
                        slice: run_points(p, &settings, &plan.slice),
                        slice_with_root_images: run_points(p, &explore, &plan.slice),
                    }
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("a formulation's run")).collect()
    })
}

/// The profile note's choice, from the runs: B, and D at every damping.
pub(crate) fn choice(runs: &[Run]) -> String {
    let b = runs
        .iter()
        .filter(|r| matches!(r.settings.formulation, Formulation::Bounded { .. }))
        .all(Run::qualifies);
    let d = runs
        .iter()
        .filter(|r| matches!(r.settings.formulation, Formulation::Damped { .. }))
        .all(Run::qualifies);
    match (b, d) {
        (true, true) => {
            "both qualify: D, at ω 0.2, unless its cost breaks step 6's per-tick budget, then B".into()
        }
        (true, false) => "B qualifies and D doesn't: B".into(),
        (false, true) => "D qualifies and B doesn't: D, at ω 0.2".into(),
        (false, false) => "neither qualifies: the results go to the lead, and nothing is chosen".into(),
    }
}

const NAMES: [&str; 6] = ["CX", "CY", "CZ", "Cl", "Cm", "Cn"];
const SYSTEMS: [&str; 3] = ["wing", "tail", "fin"];

fn describe(r: Reason) -> String {
    match r {
        Reason::Cycle { system } => format!("{}: B's set cycles", SYSTEMS[system]),
        Reason::StillChanging { system } => {
            format!("{}: B's set still changing at its last update", SYSTEMS[system])
        }
        Reason::Residual { system, residual, residual_half } => format!(
            "{}: ρ {residual:.3e} at K, {residual_half:.3e} at K/2 ({})",
            SYSTEMS[system],
            if residual > residual_half { "rising" } else { "falling" }
        ),
        Reason::Failed(failure) => format!("{failure}"),
    }
}

fn summary(what: &str, points: &[Point], r: &Points, out: &mut Vec<String>) {
    let failing: Vec<_> = r.non_converged().collect();
    let worst_refactor = r.outcomes.iter().flatten().map(|o| o.refactorizations).max().unwrap_or(0);
    let cost = r.outcomes.iter().flatten().map(|o| o.cost).max().unwrap_or(0);
    let by_the_floor = r.outcomes.iter().flatten().filter(|o| o.by_the_floor).count();
    out.push(format!(
        "  {what}: {} points × 3 starts; {} not converged; {by_the_floor} converged only by the trend's floor (ρ at K ≤ {TREND_FLOOR:e}, above ρ at K/2); {} second solutions; M_C refactored at most {worst_refactor}; cost at most {cost}",
        points.len(),
        failing.len(),
        r.second_solutions.len()
    ));
    for (i, k, reason) in failing.iter().take(12) {
        out.push(format!("    {} from start {k}: {}", points[*i].label(), describe(*reason)));
    }
    for (i, w) in r.second_solutions.iter().take(6) {
        out.push(format!("    second solution at {}: starts differ by {w:.3e}", points[*i].label()));
    }
}

fn slice_summary(points: &[Point], r: &Points, out: &mut Vec<String>) {
    for h in SLICE_HEIGHTS {
        let at: Vec<usize> = (0..points.len()).filter(|&i| points[i].height == h).collect();
        let (mut cycles, mut changing, mut residual, mut rising, mut by_the_floor) = (0, 0, 0, 0, 0);
        let mut failed = 0;
        let (mut worst, mut refactor, mut floor) = (0.0f64, 0u32, 0usize);
        let mut fin_low = f64::INFINITY;
        for &i in &at {
            for o in &r.outcomes[i] {
                match o.reason {
                    Some(Reason::Cycle { .. }) => cycles += 1,
                    Some(Reason::StillChanging { .. }) => changing += 1,
                    Some(Reason::Residual { residual: a, residual_half: b, .. }) => {
                        residual += 1;
                        rising += usize::from(a > b);
                    }
                    Some(Reason::Failed(_)) => failed += 1,
                    None => by_the_floor += usize::from(o.by_the_floor),
                }
                worst = worst.max(o.residual[0]);
                refactor = refactor.max(o.refactorizations);
                if let Some((fin, acts)) = o.fin_root {
                    fin_low = fin_low.min(fin);
                    floor += usize::from(acts);
                }
            }
        }
        let seconds = r.second_solutions.iter().filter(|(i, _)| points[*i].height == h).count();
        let what = h.map_or("free air".to_owned(), |h| format!("h/b {h}"));
        out.push(format!(
            "    {what}: {} evaluations; failed closed {failed}; B cycles {cycles}, still changing {changing}; residual failures {residual} ({rising} rising); converged only by the trend's floor {by_the_floor}; largest ρ {worst:.3e}; M_C refactored at most {refactor}; second solutions {seconds}; fin's lowest point {fin_low:.3} m; floor acting in {floor}",
            3 * at.len()
        ));
    }
}

/// The report: each formulation's measures, B − D, the slice and the choice.
pub(crate) fn report(plan: &Plan, runs: &[Run]) -> Vec<String> {
    let mut out = Vec::new();
    for r in runs {
        out.push(format!("{}:", r.name));
        summary("grid", &plan.grid, &r.grid, &mut out);
        for (what, s, sweeps) in
            [("α sweeps", &r.alpha, &plan.alpha_sweeps), ("Ω̂ sweeps", &r.rate, &plan.rate_sweeps)]
        {
            out.push(format!(
                "  {what}: {} sweeps, {} evaluations; {} jumps; {} sweeps not memoryless; {} non-converged and {} converged only by the trend's floor on the way up",
                sweeps.len(),
                s.evaluations,
                s.jumps.len(),
                s.remembered.len(),
                s.non_converged,
                s.by_the_floor
            ));
            for &(n, k, j, change, neighbors) in s.jumps.iter().take(8) {
                out.push(format!(
                    "    jump in {} from {} to the next point: {change:.3e} against {neighbors:.3e}",
                    NAMES[j],
                    sweeps[n][k].label()
                ));
            }
        }
        out.push(format!("  qualifies: {}", r.qualifies()));
        summary("ground slice", &plan.slice, &r.slice, &mut out);
        slice_summary(&plan.slice, &r.slice, &mut out);
        summary(
            "ground slice, the floor counting the fin's root image (exploration)",
            &plan.slice,
            &r.slice_with_root_images,
            &mut out,
        );
        slice_summary(&plan.slice, &r.slice_with_root_images, &mut out);
    }
    if let Some(b) = runs.iter().find(|r| matches!(r.settings.formulation, Formulation::Bounded { .. })) {
        for d in runs.iter().filter(|r| matches!(r.settings.formulation, Formulation::Damped { .. })) {
            let mut worst = [(0.0f64, 0usize); 6];
            let mut both = 0;
            for (i, (x, y)) in b.grid.outcomes.iter().zip(&d.grid.outcomes).enumerate() {
                if x[0].reason.is_none() && y[0].reason.is_none() {
                    both += 1;
                    for (w, (a, c)) in worst.iter_mut().zip(x[0].coefficients.iter().zip(y[0].coefficients)) {
                        let e = (a - c).abs();
                        if e > w.0 {
                            *w = (e, i);
                        }
                    }
                }
            }
            out.push(format!(
                "B − {} over the {both} grid points where both converge (linear start):",
                d.name
            ));
            for j in 0..6 {
                out.push(format!("  {}: {:.3e} at {}", NAMES[j], worst[j].0, plan.grid[worst[j].1].label()));
            }
        }
    }
    out.push(format!("the choice: {}", choice(runs)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strips::fixture::{PROP_DIAMETER_M, definition};

    #[test]
    fn the_diagnostic_s_sets_are_the_notes() {
        let plan = Plan::full();
        assert_eq!(plan.grid.len(), 8_232);
        let alpha = plan.alpha_sweeps;
        assert_eq!(alpha.len(), 7 * 7 * 3 * 2 * 2);
        assert_eq!(alpha.iter().map(Vec::len).sum::<usize>(), 294 * (301 + 100 + 201));
        assert_eq!(alpha[0].first().unwrap().alpha_deg, 10.0);
        assert_eq!(alpha[0][300].alpha_deg, 40.0);
        assert_eq!(alpha[0][301].alpha_deg, 40.5);
        assert_eq!(alpha[0].last().unwrap().alpha_deg, 90.0);
        assert_eq!(alpha[1].last().unwrap().alpha_deg, -30.0);
        let rate = plan.rate_sweeps;
        assert_eq!(rate.len(), 28 * 7 * 2 * 5);
        assert_eq!(rate.iter().map(Vec::len).sum::<usize>(), 28 * 7 * 2 * (81 + 4 * 41));
        // Each sweep holds its controls.
        for s in alpha.iter().chain(&rate) {
            assert!(s.iter().all(|p| p.commands == s[0].commands));
        }
        assert_eq!(plan.slice.len(), 1_275);
        let strikes = if crate::stance::on_the_first() { 15.063 } else { 12.045 };
        assert!((tail_strike_deg() - strikes).abs() < 1e-3, "{}", tail_strike_deg());
    }

    #[test]
    fn the_spin_controls_follow_the_rotation() {
        let pro = spin_commands(Controls::ProSpin, 1.0, 30.0);
        assert_eq!((pro.elevator, pro.rudder, pro.aileron, pro.flaps), (1.0, 1.0, 0.0, 1.0));
        let rec = spin_commands(Controls::Recovery, -1.0, 0.0);
        assert_eq!((rec.elevator, rec.rudder, rec.aileron, rec.flaps), (0.0, 1.0, 0.0, 0.0));
        let at_zero = grid().into_iter().find(|p| p.rate == 0.0 && p.commands.elevator == 1.0).unwrap();
        assert_eq!(at_zero.commands.rudder, 1.0);
    }

    #[test]
    fn the_trend_applies_only_above_its_floor() {
        // (ρ at K, ρ at K/2, converges, only by the floor)
        let cases = [
            (1.2e-17, 4.9e-18, true, true), // the fixture's unloaded fin, wandering at round-off
            (1e-12, 1e-13, true, true),     // at the floor: the trend doesn't apply
            (1e-12, f64::NAN, false, false), // a NaN at K/2 fails, at the floor too
            (1e-13, f64::NAN, false, false),
            (1e-13, 1e-14, true, true),
            (1e-13, f64::INFINITY, true, false), // the trend holds as written
            (f64::NAN, f64::NAN, false, false),
            (f64::NAN, f64::INFINITY, false, false),
            (1.1e-12, 1e-12, false, false), // over it: the trend applies
            (3.6e-8, 3.5e-8, false, false), // a slow rise
            (1e-13, 1e-12, true, false),    // falling
            (5e-7, 6e-7, true, false),
            (2e-6, 3e-6, false, false), // over measure 1's 10⁻⁶
            (f64::NAN, 1e-13, false, false),
            (f64::INFINITY, f64::INFINITY, false, false),
        ];
        for (rho, half, converges, by_floor) in cases {
            assert_eq!(residual_converges(rho, half), converges, "{rho:e}, {half:e}");
            assert_eq!(only_by_the_floor(rho, half), by_floor, "{rho:e}, {half:e}");
        }
    }

    #[test]
    fn a_jump_stands_out_from_its_neighbors() {
        let mut v: Vec<[f64; 6]> = (0..10).map(|k| [1e-4 * f64::from(k); 6]).collect();
        assert!(jumps(0, &v).is_empty());
        for x in &mut v[6..] {
            x[4] += 0.01;
        }
        let j = jumps(0, &v);
        assert_eq!(j.len(), 1, "{j:?}");
        assert_eq!((j[0].0, j[0].1, j[0].2), (0, 5, 4));
        assert!((j[0].3 - 0.0101).abs() < 1e-12 && (j[0].4 - 1e-4).abs() < 1e-12, "{j:?}");
        // A value that isn't finite makes both its steps jumps, and nothing else.
        let mut v: Vec<[f64; 6]> = (0..10).map(|k| [1e-4 * f64::from(k); 6]).collect();
        v[4][2] = f64::NAN;
        v[7][5] = f64::INFINITY;
        let j: Vec<_> = jumps(0, &v).into_iter().map(|(_, k, c, _, _)| (k, c)).collect();
        assert_eq!(j, [(3, 2), (4, 2), (6, 5), (7, 5)]);
    }

    /// A code check on the fixture, thinned: every part runs and its counts add up.
    #[test]
    fn the_diagnostic_runs_on_the_fixture() {
        let (d, area) = definition(16, 8, 8);
        let plan = Plan {
            grid: grid().into_iter().step_by(411).collect(),
            alpha_sweeps: alpha_sweeps()
                .into_iter()
                .step_by(97)
                .map(|s| s.into_iter().step_by(25).collect())
                .collect(),
            rate_sweeps: rate_sweeps().into_iter().step_by(331).collect(),
            slice: slice().into_iter().step_by(37).collect(),
        };
        let runs = run(&d, area, PROP_DIAMETER_M, &plan);
        assert_eq!(runs.len(), 4);
        for r in &runs {
            assert_eq!(r.grid.outcomes.len(), plan.grid.len());
            assert_eq!(r.slice.outcomes.len(), plan.slice.len());
            assert!(r.alpha.remembered.is_empty() && r.rate.remembered.is_empty(), "{}: memoryless", r.name);
            for (o, p) in r.slice.outcomes.iter().zip(&plan.slice) {
                assert!(o.iter().all(|x| x.fin_root.is_some() == p.height.is_some()));
            }
        }
        let lines = report(&plan, &runs);
        assert!(lines.last().unwrap().starts_with("the choice: "));
        println!("{}", lines.join("\n"));
    }
}
