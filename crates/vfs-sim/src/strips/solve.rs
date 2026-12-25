//! The lifting line's solves (m7-strip-step2.md, item 5): the linear solve, B (bounded, by
//! undamped active-set updates) and D (damped, preconditioned by B's matrix).
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::math::{Vec3, add, clamp, cross, dot, scale, sub};

use super::evaluate::Commands;
use super::geometry::{Strip, System, length};
use super::section::{Coefficients, ControlTerms, Polar, SectionSettings, table};
#[cfg(test)]
use vfs_core::flight_model::StripControl;

/// B's update count is at most this, so its set history has a fixed size: item 5's K_B of 16
/// for frozen B, 24 for B as proposed (m7-strip-b.md, proposal 1).
pub(crate) const B_UPDATES_MAX: usize = 24;

/// The residual at which B as proposed's solve fails (proposal 3), measure 1's.
pub(crate) const B_RESIDUAL: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Formulation {
    /// B: from the start, re-derive the capped set and solve exactly, up to `updates` times.
    /// Frozen B (m7-strip-b.md, section 5): a solve that doesn't settle is reported, not failed.
    Bounded { updates: u32 },
    /// B as proposed (m7-strip-b.md, proposals 1 and 3): the check before any update, then B's
    /// updates, up to `updates`, with `sweeps` sweeps of projected Gauss–Seidel on a cycle, at
    /// most `runs` times; a solve that doesn't settle fails ([`Why`]).
    Checked { updates: u32, sweeps: u32, runs: u32 },
    /// D: Γ ← Γ + ω M_C⁻¹ (G(Γ) − Γ), `iterations` times.
    Damped { omega: f64, iterations: u32 },
}

/// The diagnostic's three starts (item 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    /// The linear solution.
    Linear,
    Zero,
    /// G(0), the decoupled guess, with the formulation's own G.
    Decoupled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    /// B: an update left the set unchanged.
    Settled,
    /// B: the last set was seen before, so the updates cycle.
    Cycle,
    /// B: the set still changed at the last update.
    StillChanging,
    /// D: ran its iterations; the residual says how far it got.
    Iterated,
}

/// Why a solve of B as proposed fails (m7-strip-b.md, proposal 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// Its matrix fails the check: a diagonal entry not positive, or a row not strictly
    /// dominant.
    Check,
    /// B's set still cycles after the fallback's last run.
    Cycle,
    /// B's set still changes at its last update.
    StillChanging,
    /// ρ > 10⁻⁶ at the end.
    Residual,
    /// Γ, a coefficient or a force isn't finite.
    NonFinite,
}

/// Per solve (item 7): the residual, at the end and (D) halfway, and the work done.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SolveReport {
    /// ρ = maxᵢ |Γᵢ − Gᵢ(Γ)| / (½ U cᵢ), with the formulation's own G.
    pub(crate) residual: f64,
    /// D: ρ after K/2 iterations. B: the final residual.
    pub(crate) residual_half: f64,
    pub(crate) iterations: u32,
    pub(crate) factorizations: u32,
    /// B: the capped strips; D: the strips outside their attached range. At the end.
    pub(crate) active: u32,
    pub(crate) status: Status,
    /// B as proposed: the least dominance margin over M's rows, (Mᵢᵢ − Σⱼ≠ᵢ |Mᵢⱼ|) / Mᵢᵢ. NaN
    /// where it isn't measured: frozen B, D, and a system with no strips.
    pub(crate) margin: f64,
    /// B as proposed: M has an off-diagonal entry above 0.
    pub(crate) positive_off_diagonal: bool,
    /// B as proposed: the fallback's runs.
    pub(crate) fallbacks: u32,
}

impl Default for SolveReport {
    fn default() -> Self {
        Self {
            residual: 0.0,
            residual_half: 0.0,
            iterations: 0,
            factorizations: 0,
            active: 0,
            status: Status::Settled,
            margin: f64::NAN,
            positive_off_diagonal: false,
            fallbacks: 0,
        }
    }
}

/// Per strip, for the gates (item 7).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct StripRecord {
    /// The air's velocity at the strip from its onset alone (the wing's wake included on the
    /// tail and fin), and the velocity its own surface induces there, images included.
    pub(crate) onset: Vec3,
    pub(crate) induced: Vec3,
    pub(crate) alpha_e: f64,
    pub(crate) cl: f64,
    pub(crate) cd: f64,
    pub(crate) cm: f64,
    pub(crate) circulation: f64,
    /// Its section force, lift and drag, and its section moment about ŝ.
    pub(crate) lift: Vec3,
    pub(crate) drag: Vec3,
    pub(crate) moment: Vec3,
}

/// The onset-only quantities of a strip's linear equation.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Line {
    /// |V_s| from the onset.
    speed: f64,
    /// ½ c |V_s|² / D: the circulation per unit cl.
    per_cl: f64,
    /// kᵢ = ½ c a0 |V_s| / D.
    k: f64,
    /// a0 (α_onset + α_geo − α_L0): the attached line before the induced angle.
    line: f64,
    cap_max: f64,
    cap_min: f64,
}

/// One system's working storage, sized once (item 1: no allocation per evaluation).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Work {
    n: usize,
    /// The influence in use: free air's, plus the ground's images in ground effect.
    pub(crate) influence: Vec<Vec3>,
    pub(crate) onset: Vec<Vec3>,
    pub(crate) records: Vec<StripRecord>,
    pub(crate) terms: Vec<ControlTerms>,
    lines: Vec<Line>,
    matrix: Vec<f64>,
    lu: Vec<f64>,
    pivots: Vec<usize>,
    rhs: Vec<f64>,
    pub(crate) gamma: Vec<f64>,
    g: Vec<f64>,
    step: Vec<f64>,
    induced: Vec<Vec3>,
    alpha_e: Vec<f64>,
    coefficients: Vec<Coefficients>,
    sets: Vec<i8>,
}

impl Work {
    pub(crate) fn new(system: &System) -> Self {
        let n = system.len();
        Self {
            n,
            influence: system.influence.clone(),
            onset: vec![[0.0; 3]; n],
            records: vec![StripRecord::default(); n],
            terms: vec![ControlTerms::default(); n],
            lines: vec![Line::default(); n],
            matrix: vec![0.0; n * n],
            lu: vec![0.0; n * n],
            pivots: vec![0; n],
            rhs: vec![0.0; n],
            gamma: vec![0.0; n],
            g: vec![0.0; n],
            step: vec![0.0; n],
            induced: vec![[0.0; 3]; n],
            alpha_e: vec![0.0; n],
            coefficients: vec![Coefficients { cl: 0.0, cd: 0.0, cm: 0.0 }; n],
            sets: vec![0; (B_UPDATES_MAX + 1) * n],
        }
    }
}

/// LU with partial pivoting in place, the reference's `lu_solve` order: the first greatest
/// pivot, whole rows swapped, the multipliers stored below the diagonal.
fn factor(a: &mut [f64], n: usize, pivots: &mut [usize]) {
    for k in 0..n {
        let mut p = k;
        for i in k + 1..n {
            if a[i * n + k].abs() > a[p * n + k].abs() {
                p = i;
            }
        }
        pivots[k] = p;
        if p != k {
            for j in 0..n {
                a.swap(k * n + j, p * n + j);
            }
        }
        let pivot = a[k * n + k];
        for i in k + 1..n {
            let f = a[i * n + k] / pivot;
            a[i * n + k] = f;
            if f != 0.0 {
                for j in k + 1..n {
                    a[i * n + j] -= f * a[k * n + j];
                }
            }
        }
    }
}

/// Solves with `factor`'s result, overwriting `b` with x.
fn solve_factored(a: &[f64], n: usize, pivots: &[usize], b: &mut [f64]) {
    for (k, &p) in pivots.iter().enumerate().take(n) {
        b.swap(k, p);
    }
    for i in 0..n {
        for k in 0..i {
            let f = a[i * n + k];
            if f != 0.0 {
                b[i] -= f * b[k];
            }
        }
    }
    for i in (0..n).rev() {
        let mut acc = 0.0;
        for j in i + 1..n {
            acc += a[i * n + j] * b[j];
        }
        b[i] = (b[i] - acc) / a[i * n + i];
    }
}

/// A strip's flow at the air velocity `v`: its angle in the plane normal to ŝ, |V_s| and its
/// equation's denominator, |V × l̂|, bounded on the tail and fin (question 5).
pub(crate) fn flow(s: &Strip, v: Vec3, epsilon: Option<f64>) -> (f64, f64, f64) {
    let alpha = fdlibm::atan2(-dot(v, s.normal), dot(v, s.chord_axis));
    let vs = sub(v, scale(s.span_axis, dot(v, s.span_axis)));
    let speed = length(vs);
    let along = length(cross(v, s.bound_axis));
    let den = match epsilon {
        Some(e) => fdlibm::sqrt(along * along + e * e * speed * speed),
        None => along,
    };
    (alpha, speed, den)
}

/// A strip's control terms at `commands` (item 3): each control's
/// share × angle_per_command × command × factor(δ), the flaps' cl_max increment, the other
/// controls' change of the section's limits, the stalls' angles moved by them, and Glauert's moment × share × factor(δ) × δ, with δ = deflection_per_command × command.
pub(crate) fn control_terms(system: &System, s: &Strip, polar: &Polar, commands: &Commands) -> ControlTerms {
    let mut t = ControlTerms::default();
    for &(c, share) in &s.controls {
        let control = &system.controls[c];
        let command = commands.of(control.kind);
        let delta = control.deflection_per_command * command;
        let factor = table(&control.large_deflection, delta, 1.0);
        t.angle += share * control.angle_per_command * command * factor;
        t.cl_max_increment += share * table(&control.cl_max_increment, delta, 0.0);
        t.moment += control.glauert * share * factor * delta;
        let [with, against] = control.limit.each_ref().map(|change| share * table(change, delta.abs(), 0.0));
        // A positive deflection raises cl, so it's with positive lift and against negative.
        if delta > 0.0 {
            t.upper += with;
            t.lower -= against;
        } else {
            t.upper += against;
            t.lower -= with;
        }
        #[cfg(test)]
        {
            let angle = control.angle_per_command * command;
            t.cl_max_increment += share * at_stall::increment(control.kind, angle, delta);
        }
    }
    t.angle_shift = (t.cl_max_increment + t.upper) / polar.lift_slope;
    t.lower_shift = t.lower / polar.lift_slope;
    t
}

/// The trial rule of m7-controls-at-the-stall.md: what the ailerons and the elevator do to their
/// section's maximum lift. Off, unless a test asks. It takes the lift to point the way a positive
/// angle has it.
#[cfg(test)]
pub(crate) mod at_stall {
    use super::{StripControl, table};
    use vfs_core::math::DEG;

    thread_local! {
        pub(crate) static ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// The change of c_l,max every 5° from 0 to 30°, with the lift and against it.
    const AILERONS: [[f64; 7]; 2] =
        [[0.0, 0.138, 0.247, 0.315, 0.465, 0.517, 0.525], [0.0, 0.155, 0.351, 0.512, 0.672, 0.760, 0.646]];
    const ELEVATOR: [[f64; 7]; 2] =
        [[0.0, 0.080, 0.212, 0.245, 0.363, 0.450, 0.478], [0.0, 0.177, 0.367, 0.549, 0.758, 1.072, 0.849]];

    /// `angle` is what the control adds to its section's angle, for its sign.
    pub(super) fn increment(kind: StripControl, angle: f64, delta: f64) -> f64 {
        let rows = match kind {
            StripControl::Aileron => AILERONS,
            StripControl::Elevator => ELEVATOR,
            _ => return 0.0,
        };
        if !ON.with(std::cell::Cell::get) || angle == 0.0 {
            return 0.0;
        }
        let row = rows[usize::from(angle < 0.0)];
        let points: Vec<[f64; 2]> =
            row.iter().zip(0..).map(|(v, k)| [5.0 * f64::from(k) * DEG, *v]).collect();
        table(&points, delta.abs(), 0.0).copysign(angle)
    }
}

/// The evaluation-fixed parts of one solve.
pub(crate) struct Context<'a> {
    pub(crate) system: &'a System,
    pub(crate) polars: &'a [Polar],
    pub(crate) commands: &'a Commands,
    pub(crate) section: &'a SectionSettings,
    pub(crate) epsilon: f64,
    /// U, the speed in ρ's denominator: the greater of the datum's air speed and the fastest
    /// strip's onset.
    pub(crate) speed: f64,
}

impl Context<'_> {
    fn epsilon(&self) -> Option<f64> {
        self.system.bounded.then_some(self.epsilon)
    }

    fn polar(&self, i: usize) -> &Polar {
        &self.polars[self.system.strips[i].polar]
    }

    fn terms(&self, i: usize) -> ControlTerms {
        let s = &self.system.strips[i];
        control_terms(self.system, s, &self.polars[s.polar], self.commands)
    }

    /// The control terms, the onset-only line of each strip, and the linear system M Γ = rhs:
    /// M_ij = δ_ij + k_i (A_ij · n̂_i), rhs_i = k_i |V_s| (α_onset + α_geo − α_L0).
    fn linearize(&self, w: &mut Work) {
        let n = w.n;
        for i in 0..n {
            let s = &self.system.strips[i];
            let p = self.polar(i);
            w.terms[i] = self.terms(i);
            let (alpha, speed, den) = flow(s, w.onset[i], self.epsilon());
            let (per_cl, k) = if den > 0.0 {
                (0.5 * s.chord * speed * speed / den, 0.5 * s.chord * p.lift_slope * speed / den)
            } else {
                (0.0, 0.0)
            };
            let angle = alpha + (s.incidence + w.terms[i].angle) - p.alpha_zero_lift;
            w.lines[i] = Line {
                speed,
                per_cl,
                k,
                line: p.lift_slope * angle,
                cap_max: p.cl_max + w.terms[i].cl_max_increment + w.terms[i].upper,
                cap_min: p.cl_min + w.terms[i].lower,
            };
            for j in 0..n {
                let delta = if i == j { 1.0 } else { 0.0 };
                w.matrix[i * n + j] = delta + k * dot(w.influence[i * n + j], s.normal);
            }
            w.rhs[i] = k * speed * angle;
        }
    }

    fn induce(&self, w: &mut Work) {
        let n = w.n;
        for i in 0..n {
            let mut v = [0.0; 3];
            for j in 0..n {
                v = add(v, scale(w.influence[i * n + j], w.gamma[j]));
            }
            w.induced[i] = v;
        }
    }

    /// D's G at w.gamma, on the full polar, into w.g; the strips outside their attached range
    /// into `sets[row]`. Returns their count.
    fn full(&self, w: &mut Work, row: usize) -> u32 {
        self.induce(w);
        let n = w.n;
        let mut outside = 0;
        for i in 0..n {
            let s = &self.system.strips[i];
            let p = self.polar(i);
            let v = add(w.onset[i], w.induced[i]);
            let (alpha, speed, den) = flow(s, v, self.epsilon());
            let alpha_e = alpha + (s.incidence + w.terms[i].angle);
            let c = p.section(alpha_e, &w.terms[i], self.section);
            w.alpha_e[i] = alpha_e;
            w.coefficients[i] = c;
            w.g[i] = if den > 0.0 { 0.5 * s.chord * speed * speed * c.cl / den } else { 0.0 };
            let out = !p.attached(alpha_e, &w.terms[i]);
            w.sets[row * n + i] = i8::from(out);
            outside += u32::from(out);
        }
        outside
    }

    /// B's G at w.gamma, the capped attached line, into w.g; the capped set into `sets[row]`
    /// (+1 at cl_max, −1 at cl_min). Returns its size.
    fn bounded(&self, w: &mut Work, row: usize) -> u32 {
        self.induce(w);
        let n = w.n;
        let mut capped = 0;
        for i in 0..n {
            let s = &self.system.strips[i];
            let l = w.lines[i];
            let line = if l.speed > 0.0 {
                l.line - self.polar(i).lift_slope * dot(w.induced[i], s.normal) / l.speed
            } else {
                0.0
            };
            let set = if line >= l.cap_max {
                1
            } else if line <= l.cap_min {
                -1
            } else {
                0
            };
            w.g[i] = l.per_cl * clamp(line, l.cap_min, l.cap_max);
            w.sets[row * n + i] = set;
            capped += u32::from(set != 0);
        }
        capped
    }

    /// ρ, the largest |Γ − G(Γ)| over ½ U c. A NaN anywhere makes it NaN, so the check on it
    /// fails closed by itself (m7-strip-b.md, section 8). For finite values it's `f64::max`'s.
    fn residual(&self, w: &Work) -> f64 {
        let mut worst: f64 = 0.0;
        for i in 0..w.n {
            let diff = (w.gamma[i] - w.g[i]).abs();
            if diff != 0.0 {
                let r = diff / (0.5 * self.speed * self.system.strips[i].chord);
                // Once NaN, it stays NaN: `r > NaN` is false.
                if r.is_nan() || r > worst {
                    worst = r;
                }
            }
        }
        worst
    }

    /// Factors M with the rows of `sets[row]`'s strips made identity rows.
    fn factor_with(&self, w: &mut Work, row: usize) {
        let n = w.n;
        w.lu.copy_from_slice(&w.matrix);
        for i in 0..n {
            if w.sets[row * n + i] != 0 {
                for j in 0..n {
                    w.lu[i * n + j] = if i == j { 1.0 } else { 0.0 };
                }
            }
        }
        factor(&mut w.lu, n, &mut w.pivots);
    }

    /// B's exact solve with `sets[row]`'s strips fixed at their caps' circulation.
    fn solve_capped(&self, w: &mut Work, row: usize) {
        let n = w.n;
        self.factor_with(w, row);
        for i in 0..n {
            let l = w.lines[i];
            w.gamma[i] = match w.sets[row * n + i] {
                1 => l.per_cl * l.cap_max,
                -1 => l.per_cl * l.cap_min,
                _ => w.rhs[i],
            };
        }
        solve_factored(&w.lu, n, &w.pivots, &mut w.gamma);
    }

    fn solve_bounded(&self, w: &mut Work, updates: u32, start: Start) -> SolveReport {
        let n = w.n;
        let updates = updates as usize;
        assert!(updates <= B_UPDATES_MAX, "B runs at most {B_UPDATES_MAX} updates");
        let mut report = SolveReport::default();
        let mut count = 0;
        match start {
            Start::Linear => {
                w.sets[..n].fill(0);
                self.solve_capped(w, 0);
                report.factorizations += 1;
                count = 1;
            }
            Start::Zero => w.gamma.fill(0.0),
            Start::Decoupled => {
                w.gamma.fill(0.0);
                self.bounded(w, 0);
                w.gamma.copy_from_slice(&w.g);
            }
        }
        report.status = Status::StillChanging;
        for _ in 0..updates {
            report.iterations += 1;
            self.bounded(w, count);
            if count > 0 && w.sets[count * n..(count + 1) * n] == w.sets[(count - 1) * n..count * n] {
                report.status = Status::Settled;
                break;
            }
            self.solve_capped(w, count);
            report.factorizations += 1;
            count += 1;
        }
        if report.status != Status::Settled && count > 1 {
            let last = &w.sets[(count - 1) * n..count * n];
            if (0..count - 1).any(|h| &w.sets[h * n..(h + 1) * n] == last) {
                report.status = Status::Cycle;
            }
        }
        report.active = self.bounded(w, B_UPDATES_MAX);
        report.residual = self.residual(w);
        report.residual_half = report.residual;
        report
    }

    /// The check (proposal 1): every diagonal entry of M positive and every row strictly
    /// dominant. Returns whether it passes, the least margin, (Mᵢᵢ − Σⱼ≠ᵢ |Mᵢⱼ|) / Mᵢᵢ (NaN if any
    /// is), and whether an off-diagonal entry is positive.
    pub(crate) fn check(w: &Work) -> (bool, f64, bool) {
        let n = w.n;
        let (mut passes, mut least, mut positive) = (true, f64::INFINITY, false);
        for i in 0..n {
            let diagonal = w.matrix[i * n + i];
            let mut off = 0.0;
            for j in 0..n {
                if j != i {
                    let m = w.matrix[i * n + j];
                    off += m.abs();
                    positive |= m > 0.0;
                }
            }
            let margin = (diagonal - off) / diagonal;
            let dominant = diagonal > 0.0 && margin > 0.0;
            passes &= dominant;
            if margin.is_nan() || margin < least {
                least = margin;
            }
        }
        (passes, least, positive)
    }

    /// The fallback (proposal 1): `sweeps` sweeps of projected Gauss–Seidel on M Γ = rhs, in
    /// strip order from the current Γ, each Γᵢ clamped between its caps' circulations.
    fn fallback(&self, w: &mut Work, sweeps: u32) {
        let n = w.n;
        for _ in 0..sweeps {
            for i in 0..n {
                let l = w.lines[i];
                let mut r = w.rhs[i];
                for j in 0..n {
                    if j != i {
                        r -= w.matrix[i * n + j] * w.gamma[j];
                    }
                }
                let (lo, hi) = (l.per_cl * l.cap_min, l.per_cl * l.cap_max);
                w.gamma[i] = clamp(r / w.matrix[i * n + i], lo.min(hi), hi.max(lo));
            }
        }
    }

    /// B as proposed's updates (proposal 1): B's, from the start, except that when an update
    /// returns a set seen before other than the last (a cycle), the fallback runs from the
    /// current Γ, at most `runs` times, the set is taken again from its Γ, and the updates go
    /// on. Past `runs`, a cycle goes on as B's updates do. The status is the end's.
    fn solve_checked(&self, w: &mut Work, updates: u32, sweeps: u32, runs: u32, start: Start) -> SolveReport {
        let n = w.n;
        let updates = updates as usize;
        assert!(updates <= B_UPDATES_MAX, "B runs at most {B_UPDATES_MAX} updates");
        let mut report = SolveReport::default();
        let mut count = 0;
        match start {
            Start::Linear => {
                w.sets[..n].fill(0);
                self.solve_capped(w, 0);
                report.factorizations += 1;
                count = 1;
            }
            Start::Zero => w.gamma.fill(0.0),
            Start::Decoupled => {
                w.gamma.fill(0.0);
                self.bounded(w, 0);
                w.gamma.copy_from_slice(&w.g);
            }
        }
        report.status = Status::StillChanging;
        for _ in 0..updates {
            report.iterations += 1;
            self.bounded(w, count);
            if count > 0 && w.sets[count * n..(count + 1) * n] == w.sets[(count - 1) * n..count * n] {
                report.status = Status::Settled;
                break;
            }
            if report.fallbacks < runs
                && count > 1
                && (0..count - 1).any(|h| w.sets[h * n..(h + 1) * n] == w.sets[count * n..(count + 1) * n])
            {
                self.fallback(w, sweeps);
                report.fallbacks += 1;
                self.bounded(w, count);
            }
            self.solve_capped(w, count);
            report.factorizations += 1;
            count += 1;
        }
        if report.status != Status::Settled && count > 1 {
            let last = &w.sets[(count - 1) * n..count * n];
            if (0..count - 1).any(|h| &w.sets[h * n..(h + 1) * n] == last) {
                report.status = Status::Cycle;
            }
        }
        report.active = self.bounded(w, B_UPDATES_MAX);
        report.residual = self.residual(w);
        report.residual_half = report.residual;
        report
    }

    fn solve_damped(&self, w: &mut Work, omega: f64, iterations: u32, start: Start) -> SolveReport {
        let n = w.n;
        let mut report = SolveReport { status: Status::Iterated, ..SolveReport::default() };
        // sets[0]: the strips outside now; sets[1]: those M_C was factored with.
        let mut factored = false;
        match start {
            Start::Linear => {
                w.sets[n..2 * n].fill(0);
                w.lu.copy_from_slice(&w.matrix);
                factor(&mut w.lu, n, &mut w.pivots);
                w.gamma.copy_from_slice(&w.rhs);
                solve_factored(&w.lu, n, &w.pivots, &mut w.gamma);
                report.factorizations += 1;
                factored = true;
            }
            Start::Zero => w.gamma.fill(0.0),
            Start::Decoupled => {
                w.gamma.fill(0.0);
                self.full(w, 0);
                w.gamma.copy_from_slice(&w.g);
            }
        }
        let half = iterations / 2;
        for it in 0..iterations {
            self.full(w, 0);
            if it == half {
                report.residual_half = self.residual(w);
            }
            if !factored || w.sets[..n] != w.sets[n..2 * n] {
                w.sets.copy_within(..n, n);
                self.factor_with(w, 1);
                report.factorizations += 1;
                factored = true;
            }
            for i in 0..n {
                w.step[i] = w.g[i] - w.gamma[i];
            }
            solve_factored(&w.lu, n, &w.pivots, &mut w.step);
            for i in 0..n {
                w.gamma[i] += omega * w.step[i];
            }
            report.iterations += 1;
        }
        report.active = self.full(w, 0);
        report.residual = self.residual(w);
        if iterations == half {
            report.residual_half = report.residual;
        }
        report
    }

    /// Solves the system at `w.onset`, then fills each strip's record but its forces. Only B as
    /// proposed fails.
    pub(crate) fn solve(
        &self,
        w: &mut Work,
        formulation: Formulation,
        start: Start,
    ) -> Result<SolveReport, Why> {
        if w.n == 0 {
            return Ok(SolveReport::default());
        }
        self.linearize(w);
        let checked = matches!(formulation, Formulation::Checked { .. });
        let report = match formulation {
            Formulation::Bounded { updates } => self.solve_bounded(w, updates, start),
            Formulation::Checked { updates, sweeps, runs } => {
                // Proposal 3: the check before any update, and only a settled set.
                let (passes, margin, positive) = Self::check(w);
                if !passes {
                    return Err(Why::Check);
                }
                let mut report = self.solve_checked(w, updates, sweeps, runs, start);
                report.margin = margin;
                report.positive_off_diagonal = positive;
                match report.status {
                    Status::Settled => report,
                    Status::Cycle => return Err(Why::Cycle),
                    Status::StillChanging | Status::Iterated => return Err(Why::StillChanging),
                }
            }
            Formulation::Damped { omega, iterations } => self.solve_damped(w, omega, iterations, start),
        };
        // The section at the effective angle the solution gives, on the full polar.
        self.full(w, 0);
        for i in 0..w.n {
            let c = w.coefficients[i];
            w.records[i] = StripRecord {
                onset: w.onset[i],
                induced: w.induced[i],
                alpha_e: w.alpha_e[i],
                cl: c.cl,
                cd: c.cd,
                cm: c.cm,
                circulation: w.gamma[i],
                ..StripRecord::default()
            };
        }
        if checked {
            // Proposal 3: Γ and every coefficient finite, then ρ ≤ 10⁻⁶.
            let finite = (0..w.n).all(|i| {
                let r = &w.records[i];
                w.gamma[i].is_finite()
                    && w.induced[i].iter().all(|x| x.is_finite())
                    && [r.alpha_e, r.cl, r.cd, r.cm].iter().all(|x| x.is_finite())
            });
            if !finite {
                return Err(Why::NonFinite);
            }
            if report.residual > B_RESIDUAL || report.residual.is_nan() {
                return Err(Why::Residual);
            }
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aircraft::trainer;
    use crate::strips::cases::at_counts;
    use crate::strips::fade::the_profile;
    use crate::strips::geometry::{WING, prepare};

    /// B's follow-up (m7-strip-b.md, section 8): a NaN in Γ makes the residual NaN, so the
    /// solve's residual check fails on it by itself, without the finiteness checks before it.
    /// The residual is called directly, as the finiteness checks would otherwise stop the solve.
    #[test]
    fn the_residual_carries_a_nan() {
        let (d, area) = the_profile();
        let p =
            prepare(&at_counts(&d, 16, 8, 8), area, trainer().prop_diameter).expect("the profile prepares");
        let system = &p.systems[WING];
        let (commands, section) = (Commands::default(), SectionSettings::default());
        let context = Context {
            system,
            polars: &p.polars,
            commands: &commands,
            section: &section,
            epsilon: 0.0,
            speed: 40.0,
        };
        let mut w = Work::new(system);
        let n = w.n;
        let fails = |r: f64| r > B_RESIDUAL || r.is_nan();

        // Finite: the residual as it was, a running f64::max, to the bit.
        let as_it_was = |w: &Work| {
            (0..n).fold(0.0_f64, |worst, i| {
                let diff = (w.gamma[i] - w.g[i]).abs();
                if diff == 0.0 { worst } else { worst.max(diff / (0.5 * 40.0 * system.strips[i].chord)) }
            })
        };
        for i in 0..n {
            w.gamma[i] = 0.25 * i as f64;
            w.g[i] = 1.0 / (1.0 + i as f64);
        }
        assert_eq!(context.residual(&w).to_bits(), as_it_was(&w).to_bits());

        // Every strip's Γ NaN.
        w.gamma.fill(f64::NAN);
        let r = context.residual(&w);
        assert!(r.is_nan() && fails(r), "every Γ NaN: the residual is {r}");

        // One strip's Γ NaN among finite differences: first, middle and last.
        for k in [0, n / 2, n - 1] {
            w.gamma.fill(0.0);
            w.g.fill(1.0);
            w.gamma[k] = f64::NAN;
            let r = context.residual(&w);
            assert!(r.is_nan() && fails(r), "strip {k}'s Γ NaN: the residual is {r}");
        }
    }

    #[test]
    fn the_lu_solves_a_pivoting_system() {
        let n = 3;
        let m = [0.0, 2.0, 1.0, 1.0, 1.0, 1.0, 4.0, -1.0, 2.0];
        let x = [1.0, -2.0, 0.5];
        let mut b: Vec<f64> = (0..n).map(|i| (0..n).map(|j| m[i * n + j] * x[j]).sum()).collect();
        let mut a = m.to_vec();
        let mut piv = vec![0; n];
        factor(&mut a, n, &mut piv);
        solve_factored(&a, n, &piv, &mut b);
        for i in 0..n {
            assert!((b[i] - x[i]).abs() < 1e-14, "{b:?}");
        }
    }
}
