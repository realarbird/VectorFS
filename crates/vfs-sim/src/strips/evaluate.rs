//! One evaluation (m7-strip-step2.md, items 4 to 7): the onsets, the ground's images, the three
//! solves in order (the wing alone, then the tail, then the fin) and the forces and moments.
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::{StripAerodynamicsState, StripControl};
use vfs_core::math::{DEG, Mat3, Vec3, add, clamp, cross, dot, mat_vec, scale, smoothstep, sub};

use super::geometry::{FIN, Prepared, Strip, System, TAIL, WING, length};
use super::propwash::{increment, induced_velocity, share, slipstream_radius};
use super::section::{SectionSettings, table};
use super::solve::{Context, Formulation, SolveReport, Start, Why, Work};
use super::vortex::{AFT, Mirror};

/// The five commands (item 3), clamped: the elevator, aileron, rudder and trim in [−1, 1], the
/// flaps in [0, 1].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Commands {
    pub(crate) elevator: f64,
    pub(crate) aileron: f64,
    pub(crate) rudder: f64,
    pub(crate) trim: f64,
    pub(crate) flaps: f64,
}

impl Commands {
    pub(crate) fn of(&self, kind: StripControl) -> f64 {
        match kind {
            StripControl::Elevator => clamp(self.elevator, -1.0, 1.0),
            StripControl::Aileron => clamp(self.aileron, -1.0, 1.0),
            StripControl::Rudder => clamp(self.rudder, -1.0, 1.0),
            StripControl::Trim => clamp(self.trim, -1.0, 1.0),
            StripControl::Flaps => clamp(self.flaps, 0.0, 1.0),
        }
    }
}

/// The ground plane (item 4): its upward unit normal in body axes, and the datum's height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ground {
    pub(crate) normal: Vec3,
    pub(crate) datum_height: f64,
}

/// One evaluation's inputs (item 4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Input {
    /// A body point P and its velocity through the air, body axes.
    pub(crate) point: Vec3,
    pub(crate) velocity: Vec3,
    /// p, q and r.
    pub(crate) rates: Vec3,
    pub(crate) density: f64,
    pub(crate) commands: Commands,
    pub(crate) ground: Option<Ground>,
    /// The propeller's thrust along the body x-axis, N, as the legacy computes it (step 3,
    /// item 1). Negative thrust gives no propwash.
    pub(crate) thrust_n: f64,
    /// J, the air's velocity gradient about the point P, body axes, 1/s (docs/design/
    /// m7-strip-step5.md, item 5): the air at r moves J (r - P) faster than at P. It's read at
    /// each strip, not by the body element or the propeller's hub. None in uniform air.
    pub(crate) gradient: Option<Mat3>,
}

/// Where the tail's downwash and the fin's sidewash come from (m7-strip-step3.md, item 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Downwash<'a> {
    /// Step 2's: the wake values computed in the same evaluation.
    Instant,
    /// The memory's lagged values, borrowed, so an evaluation can't change them.
    Lagged(&'a StripAerodynamicsState),
}

/// The evaluator's numbers, test-only until the diagnostic's choice (item 8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Settings {
    pub(crate) formulation: Formulation,
    pub(crate) start: Start,
    /// The images fade out from 1.5 to 2 spans of the wing's mean point's height.
    pub(crate) fade_spans: (f64, f64),
    /// The images fade out as the real legs head into the plane, from ψ₀ to ψ₁, radians
    /// (m7-strip-fade.md). `None` only as gate F4's reference and in the fade's mutations.
    pub(crate) leg_fade: Option<(f64, f64)>,
    /// d_min, the image floor (question 4).
    pub(crate) floor: f64,
    /// The floor's d counts the fin's root image's ends too. Off, as reading 3 has it; on only
    /// in the ground slice's exploration (the lead's answer 5, 13 December).
    pub(crate) floor_counts_root_images: bool,
    /// The fin's own images get their own floor, from the fin's bound segments and its root
    /// image (m7-strip-b.md, proposal 2). On in B as proposed only.
    pub(crate) fin_own_floor: bool,
    /// ε, the tail's and fin's bound (question 5).
    pub(crate) epsilon: f64,
    pub(crate) section: SectionSettings,
}

/// The legs' fade's band, ψ₀ 25° and ψ₁ 40°, Estimated (m7-strip-fade.md, section 2).
pub(crate) const LEG_FADE: (f64, f64) = (25.0 * DEG, 40.0 * DEG);

/// ψ, the angle at which the real legs, along body −x, head into the plane whose upward unit
/// normal is `normal`: sin ψ = −n̂ · aft. Positive with the nose above the plane.
pub(crate) fn legs_angle(normal: Vec3) -> f64 {
    fdlibm::asin(clamp(-dot(normal, AFT), -1.0, 1.0))
}

/// v(ψ): 1 at and below ψ₀, 0 at and above ψ₁, and 1 − smoothstep between, written as three
/// branches so the ends are exact by construction (the lead's note 2).
pub(crate) fn legs_weight(psi: f64, (from, to): (f64, f64)) -> f64 {
    if psi <= from {
        1.0
    } else if psi >= to {
        0.0
    } else {
        1.0 - smoothstep(from, to, psi)
    }
}

/// K(ω) = ⌈ln 1e-8 / ln(1 − ω)⌉ (item 5).
pub(crate) fn damped_iterations(omega: f64) -> u32 {
    fdlibm::ceil(fdlibm::log(1e-8) / fdlibm::log(1.0 - omega)) as u32
}

impl Settings {
    fn with(formulation: Formulation) -> Self {
        Self {
            formulation,
            start: Start::Linear,
            fade_spans: (1.5, 2.0),
            leg_fade: Some(LEG_FADE),
            floor: 0.25,
            floor_counts_root_images: false,
            fin_own_floor: false,
            epsilon: 0.03,
            section: SectionSettings::default(),
        }
    }
    /// B as proposed (m7-strip-b.md, proposals 1 to 3): K_B 24, the fallback's 50 sweeps at
    /// most 4 times, the check, the fin's own floor, and failing closed.
    pub(crate) fn bounded() -> Self {
        Self { fin_own_floor: true, ..Self::with(Formulation::Checked { updates: 24, sweeps: 50, runs: 4 }) }
    }
    /// Frozen B, the reference B's gates measure against (m7-strip-b.md, section 5): step 2's B,
    /// with K_B = 16, no fallback, no check and the floor as it stands.
    pub(crate) fn frozen_bounded() -> Self {
        Self::with(Formulation::Bounded { updates: 16 })
    }
    /// D at ω, with K(ω).
    pub(crate) fn damped(omega: f64) -> Self {
        Self::with(Formulation::Damped { omega, iterations: damped_iterations(omega) })
    }
}

/// What an evaluation returns besides the per-strip records and the wake (item 7).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Output {
    /// The force and the moment about the datum, body axes.
    pub(crate) force: Vec3,
    pub(crate) moment: Vec3,
    pub(crate) warning: f64,
    /// The wing's, the tail's and the fin's.
    pub(crate) solves: [SolveReport; 3],
    /// The propwash's v_i at the disk and V₀, the hub's forward speed clamped at 0, m/s (step 3,
    /// item 5).
    pub(crate) induced: f64,
    pub(crate) forward: f64,
}

/// An evaluation of B as proposed that fails closed (m7-strip-b.md, proposal 3): the system,
/// the wing, tail or fin by index, or [`FORCES`] for the sum of the forces, and the reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) system: usize,
    pub(crate) why: Why,
}

/// A failure's system when the sum of the forces and moments isn't finite while every strip's
/// is: the body element's.
pub(crate) const FORCES: usize = 3;

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.system {
            FORCES => write!(f, "the forces' sum isn't finite: {:?}", self.why),
            k => write!(
                f,
                "the {} solve fails: {:?}",
                ["wing's", "tail's", "fin's"].get(k).unwrap_or(&"?"),
                self.why
            ),
        }
    }
}

/// The caller-owned storage an evaluation writes into (item 1).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Scratch {
    pub(crate) work: [Work; 3],
    /// The wing's wake targets: body z at each tail strip, body y at each fin strip.
    pub(crate) tail_wake: Vec<f64>,
    pub(crate) fin_wake: Vec<f64>,
    pub(crate) wing_at_tail: Vec<Vec3>,
    pub(crate) wing_at_fin: Vec<Vec3>,
    /// Step 3's outputs (item 5): each strip's share of the slipstream and Δu, by system and
    /// strip; each lag's τᵢ; and the downwash and sidewash the tail and fin used.
    pub(crate) share: [Vec<f64>; 3],
    pub(crate) increment: [Vec<f64>; 3],
    pub(crate) tail_tau: Vec<f64>,
    pub(crate) fin_tau: Vec<f64>,
    pub(crate) tail_used: Vec<f64>,
    pub(crate) fin_used: Vec<f64>,
}

impl Scratch {
    pub(crate) fn new(p: &Prepared) -> Self {
        Self {
            work: [Work::new(&p.systems[WING]), Work::new(&p.systems[TAIL]), Work::new(&p.systems[FIN])],
            tail_wake: vec![0.0; p.systems[TAIL].len()],
            fin_wake: vec![0.0; p.systems[FIN].len()],
            wing_at_tail: p.wing_at_tail.clone(),
            wing_at_fin: p.wing_at_fin.clone(),
            share: p.systems.each_ref().map(|s| vec![0.0; s.len()]),
            increment: p.systems.each_ref().map(|s| vec![0.0; s.len()]),
            tail_tau: vec![0.0; p.systems[TAIL].len()],
            fin_tau: vec![0.0; p.systems[FIN].len()],
            tail_used: vec![0.0; p.systems[TAIL].len()],
            fin_used: vec![0.0; p.systems[FIN].len()],
        }
    }
}

/// The ground's images in use: the plane (lowered by the floor), the fin's own images' plane
/// (lowered by its own floor in B as proposed, else the same), the legs' direction and the
/// fade's weight w(h) v(ψ) > 0.
#[derive(Clone, Copy)]
struct Images {
    mirror: Mirror,
    fin: Mirror,
    aft: Vec3,
    weight: f64,
}

fn images(p: &Prepared, s: &Settings, ground: Option<Ground>) -> Option<Images> {
    let g = ground?;
    let plane = Mirror { normal: g.normal, datum_height: g.datum_height };
    let b = p.reference.span;
    let h = plane.height(p.reference.mean_point);
    let mut weight = 1.0 - smoothstep(s.fade_spans.0 * b, s.fade_spans.1 * b, h);
    // The legs' fade multiplies the height's before the test for 0 (m7-strip-fade.md).
    if let Some(band) = s.leg_fade {
        weight *= legs_weight(legs_angle(g.normal), band);
    }
    if weight == 0.0 {
        return None;
    }
    let mut least = f64::INFINITY;
    for system in &p.systems {
        for strip in &system.strips {
            least = least.min(plane.height(strip.a)).min(plane.height(strip.b));
        }
        if s.floor_counts_root_images {
            for [a, b] in system.root_images.iter().flatten() {
                least = least.min(plane.height(*a)).min(plane.height(*b));
            }
        }
    }
    let lowered = (s.floor - least).max(0.0);
    let mirror = Mirror { normal: g.normal, datum_height: g.datum_height + lowered };
    // Proposal 2: the fin's own images in the plane lowered by max(0, d_min − d_fin), d_fin
    // the least height of the fin's bound segments' ends and its root image's.
    let fin = if s.fin_own_floor {
        let system = &p.systems[FIN];
        let mut least = f64::INFINITY;
        for strip in &system.strips {
            least = least.min(plane.height(strip.a)).min(plane.height(strip.b));
        }
        for [a, b] in system.root_images.iter().flatten() {
            least = least.min(plane.height(*a)).min(plane.height(*b));
        }
        Mirror { normal: g.normal, datum_height: g.datum_height + (s.floor - least).max(0.0) }
    } else {
        mirror
    };
    Some(Images { mirror, fin, aft: mirror.direction(AFT), weight })
}

/// Adds the images of `source`'s strips at `points` to `out`, [i n + j].
fn add_images(source: &System, points: &[Strip], images: &Images, weighted: bool, out: &mut [Vec3]) {
    let n = source.len();
    for (i, target) in points.iter().enumerate() {
        for j in 0..n {
            let v = source.image_at(j, target.control_point, &images.mirror, images.aft, weighted);
            out[i * n + j] = add(out[i * n + j], scale(v, images.weight));
        }
    }
}

pub(crate) fn wake(influence: &[Vec3], gamma: &[f64], i: usize) -> Vec3 {
    let n = gamma.len();
    let mut v = [0.0; 3];
    for j in 0..n {
        v = add(v, scale(influence[i * n + j], gamma[j]));
    }
    v
}

/// One evaluation, for the gates that predate failing closed: a failure fails them, here, by
/// panicking with it. Frozen B and D never fail. Step 2's `Instant` mode.
pub(crate) fn evaluate(p: &Prepared, s: &Settings, input: &Input, scratch: &mut Scratch) -> Output {
    evaluate_with(p, s, input, Downwash::Instant, scratch)
}

/// [`evaluate`] in a mode (m7-strip-step3.md, item 1).
pub(crate) fn evaluate_with(
    p: &Prepared,
    s: &Settings,
    input: &Input,
    downwash: Downwash,
    scratch: &mut Scratch,
) -> Output {
    try_evaluate_with(p, s, input, downwash, scratch)
        .unwrap_or_else(|f| panic!("the evaluation failed closed: {f}"))
}

/// One evaluation. B as proposed fails closed (m7-strip-b.md, proposal 3): an error that names
/// the system and the reason, and no force or moment. Step 2's `Instant` mode.
pub(crate) fn try_evaluate(
    p: &Prepared,
    s: &Settings,
    input: &Input,
    scratch: &mut Scratch,
) -> Result<Output, Failure> {
    try_evaluate_with(p, s, input, Downwash::Instant, scratch)
}

/// The flow an evaluation's stages share: the rotation, the datum's velocity through the air,
/// the propwash's v_i and V₀ (m7-strip-step3.md, item 2), and U, ρ's speed.
#[derive(Debug, Clone, Copy)]
struct Flow {
    omega: Vec3,
    datum: Vec3,
    induced: f64,
    forward: f64,
    speed: f64,
    /// `Input::gradient` and the point P it's about.
    gradient: Option<(Mat3, Vec3)>,
}

impl Flow {
    /// A body point's velocity through the air: the datum's plus ω × r. Without the air's
    /// gradient, which only the strips read ([`Flow::at_strip`]).
    fn moving(&self, r: Vec3) -> Vec3 {
        add(self.datum, cross(self.omega, r))
    }

    /// A strip's velocity through the air at its reference point `r`: [`Flow::moving`]'s, less
    /// the air's own there over its at P.
    fn at_strip(&self, r: Vec3) -> Vec3 {
        self.less_the_gradient(self.moving(r), r)
    }

    fn less_the_gradient(&self, v: Vec3, r: Vec3) -> Vec3 {
        match &self.gradient {
            None => v,
            Some((j, about)) => sub(v, mat_vec(*j, sub(r, *about))),
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The tables read at atan2(w, u), as the revision's gate R7 has it fail.
    pub(crate) static JUMPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The body's tables' angle, asin(w / |V|), of the datum's velocity through the air. It's α without
/// a sideslip, and unlike atan2(w, u) it doesn't jump as w crosses 0 in a wind from behind.
pub(crate) fn table_angle(v: Vec3) -> f64 {
    #[cfg(test)]
    if JUMPS.with(std::cell::Cell::get) {
        return fdlibm::atan2(v[2], v[0]);
    }
    fdlibm::atan2(v[2], fdlibm::sqrt(v[0] * v[0] + v[1] * v[1]))
}

/// The body in a sideslip (m7-strip-profile-revision-2.md, changes 1 and 2): its push, N, at the
/// side force's point, and its yaw about the body z-axis, N m. By the datum's velocity through the air
/// alone: the rotation gives it nothing.
pub(crate) fn body_in_a_sideslip(p: &Prepared, density: f64, datum: Vec3) -> (Vec3, f64) {
    let angle = table_angle(datum);
    let pressure = 0.5 * density * p.reference.area * datum[1];
    let push = -pressure * length(datum) * table(&p.body.side_force, angle, 0.0);
    let yaw = pressure * datum[0] * p.reference.span * table(&p.body.yaw, angle, 0.0);
    ([0.0, push, 0.0], yaw)
}

/// The aft-going propwash at strip `i` of system `k`, s Δu, or None without one.
fn propwash_at(flow: &Flow, scratch: &Scratch, k: usize, i: usize) -> Option<f64> {
    (flow.induced != 0.0).then(|| scratch.share[k][i] * scratch.increment[k][i])
}

/// U, ρ's speed: the greater of the datum's air speed and the fastest strip's onset, its propwash
/// included. At rest with the propeller turning, the datum's own can be of rounding size without
/// being 0, and ρ would divide the propwash's rounding error by it (m7-strip-r4-residual.md). Only
/// ρ reads U. A NaN in the datum or at any strip makes it NaN, so the solve fails closed;
/// `f64::max` would drop it.
fn residual_speed(p: &Prepared, flow: &Flow, scratch: &Scratch) -> f64 {
    let mut fastest = length(flow.datum);
    for (k, system) in p.systems.iter().enumerate() {
        for (i, strip) in system.strips.iter().enumerate() {
            let mut v = flow.at_strip(strip.reference);
            if let Some(wash) = propwash_at(flow, scratch, k, i) {
                v[0] += wash;
            }
            let speed = length(v);
            // Once NaN, it stays NaN: `speed > NaN` is false.
            if speed.is_nan() || speed > fastest {
                fastest = speed;
            }
        }
    }
    fastest
}

/// An evaluation's first stage, and all of `targets` (m7-strip-step3.md, items 2 and 3): the
/// ground's images, the propwash's share and Δu at every strip, U, the wing solved alone, and at
/// each tail and fin strip the wake's target and the lag's τᵢ.
fn wing_stage(
    p: &Prepared,
    s: &Settings,
    input: &Input,
    scratch: &mut Scratch,
) -> Result<(Flow, SolveReport), Failure> {
    let omega = input.rates;
    // The datum's velocity through the air; a strip's onset is that plus ω × r.
    let datum = sub(input.velocity, cross(omega, input.point));
    let gradient = input.gradient.map(|j| (j, input.point));
    let mut flow = Flow { omega, datum, induced: 0.0, forward: 0.0, speed: 0.0, gradient };

    let images = images(p, s, input.ground);
    for k in 0..3 {
        scratch.work[k].influence.copy_from_slice(&p.systems[k].influence);
    }
    scratch.wing_at_tail.copy_from_slice(&p.wing_at_tail);
    scratch.wing_at_fin.copy_from_slice(&p.wing_at_fin);
    if let Some(img) = &images {
        for k in 0..3 {
            // The fin's own images in the fin's plane; the wing's at the fin stay the wing's.
            let own = if k == FIN { Images { mirror: img.fin, ..*img } } else { *img };
            add_images(&p.systems[k], &p.systems[k].strips, &own, false, &mut scratch.work[k].influence);
        }
        add_images(&p.systems[WING], &p.systems[TAIL].strips, img, false, &mut scratch.wing_at_tail);
        add_images(&p.systems[WING], &p.systems[FIN].strips, img, true, &mut scratch.wing_at_fin);
    }

    // The propwash (item 2): V₀, the hub's forward speed clamped at 0, v_i from momentum theory,
    // and each strip's Δu at its reference point's ξ and share of the slipstream there.
    if let Some(disk) = &p.propwash {
        let forward = flow.moving(disk.hub)[0];
        flow.forward = if forward <= 0.0 { 0.0 } else { forward };
        flow.induced = induced_velocity(input.thrust_n, flow.forward, input.density, disk.radius);
        for (k, system) in p.systems.iter().enumerate() {
            for (i, strip) in system.strips.iter().enumerate() {
                let xi = disk.hub[0] - strip.reference[0];
                let radius = slipstream_radius(flow.induced, flow.forward, disk.radius, xi);
                scratch.increment[k][i] = increment(flow.induced, disk.radius, xi);
                scratch.share[k][i] = share(disk, strip.a, strip.b, radius);
            }
        }
    }

    flow.speed = residual_speed(p, &flow, scratch);

    // The wing, alone.
    for (i, strip) in p.systems[WING].strips.iter().enumerate() {
        let mut onset = scale(flow.at_strip(strip.reference), -1.0);
        if let Some(wash) = propwash_at(&flow, scratch, WING, i) {
            onset[0] -= wash;
        }
        scratch.work[WING].onset[i] = onset;
    }
    let context = Context {
        system: &p.systems[WING],
        polars: &p.polars,
        commands: &input.commands,
        section: &s.section,
        epsilon: s.epsilon,
        speed: flow.speed,
    };
    let report = context
        .solve(&mut scratch.work[WING], s.formulation, s.start)
        .map_err(|why| Failure { system: WING, why })?;

    // The targets: the downwash (body z) at each tail strip and the sidewash (body y) at each fin
    // strip. τᵢ = dᵢ / max(Uᵢ, U_min), Uᵢ the aft-going speed of the strip's onset without the
    // wake term (item 3).
    for i in 0..p.systems[TAIL].len() {
        scratch.tail_wake[i] = wake(&scratch.wing_at_tail, &scratch.work[WING].gamma, i)[2];
    }
    for i in 0..p.systems[FIN].len() {
        scratch.fin_wake[i] = wake(&scratch.wing_at_fin, &scratch.work[WING].gamma, i)[1];
    }
    if let Some(lag) = &p.lag {
        for (k, distances) in [(TAIL, &lag.tail_distance), (FIN, &lag.fin_distance)] {
            for (i, strip) in p.systems[k].strips.iter().enumerate() {
                let u = flow.at_strip(strip.reference)[0] + scratch.share[k][i] * scratch.increment[k][i];
                let tau = distances[i] / if u > lag.minimum_speed { u } else { lag.minimum_speed };
                if k == TAIL {
                    scratch.tail_tau[i] = tau;
                } else {
                    scratch.fin_tau[i] = tau;
                }
            }
        }
    }
    Ok((flow, report))
}

/// The targets at a state (m7-strip-step3.md, item 3): the wing solved alone, then the wake
/// products and τᵢ, as an evaluation's first stage computes them.
pub(crate) fn try_wing_targets(
    p: &Prepared,
    s: &Settings,
    input: &Input,
    scratch: &mut Scratch,
) -> Result<(), Failure> {
    wing_stage(p, s, input, scratch).map(|_| ())
}

/// [`try_evaluate`] in a mode (m7-strip-step3.md, item 1). In `Lagged` mode the memory must
/// be one `checked_memory` accepts for the definition.
pub(crate) fn try_evaluate_with(
    p: &Prepared,
    s: &Settings,
    input: &Input,
    downwash: Downwash,
    scratch: &mut Scratch,
) -> Result<Output, Failure> {
    let r = stages(p, s, input, downwash, scratch);
    #[cfg(test)]
    {
        super::tap::evaluation(&r);
        whole_wind::count(&r);
        super::jump_180::see(p, input, scratch, &r);
    }
    r
}

/// [`try_evaluate_with`]'s work: the three stages, then the forces.
fn stages(
    p: &Prepared,
    s: &Settings,
    input: &Input,
    downwash: Downwash,
    scratch: &mut Scratch,
) -> Result<Output, Failure> {
    let (flow, wing) = wing_stage(p, s, input, scratch)?;
    let (omega, datum) = (flow.omega, flow.datum);
    let context = |k: usize| Context {
        system: &p.systems[k],
        polars: &p.polars,
        commands: &input.commands,
        section: &s.section,
        epsilon: s.epsilon,
        speed: flow.speed,
    };
    let mut solves = [SolveReport::default(); 3];
    solves[WING] = wing;

    // The tail, in the wing's downwash (body z): this evaluation's, or the memory's.
    for (i, strip) in p.systems[TAIL].strips.iter().enumerate() {
        let w = match downwash {
            Downwash::Instant => scratch.tail_wake[i],
            Downwash::Lagged(m) => m.tail_downwash_mps[i],
        };
        scratch.tail_used[i] = w;
        let mut onset = add(scale(flow.at_strip(strip.reference), -1.0), [0.0, 0.0, w]);
        if let Some(wash) = propwash_at(&flow, scratch, TAIL, i) {
            onset[0] -= wash;
        }
        scratch.work[TAIL].onset[i] = onset;
    }
    solves[TAIL] = context(TAIL)
        .solve(&mut scratch.work[TAIL], s.formulation, s.start)
        .map_err(|why| Failure { system: TAIL, why })?;

    // The fin: the datum's lateral velocity scaled, then the rotation and the air's gradient, then
    // the sidewash, then the propwash, which the factor doesn't scale.
    let angle = table_angle(datum);
    let factor = p.fin_sideslip_factor * table(&p.fin_sideslip_fade, angle, 1.0);
    let side = [datum[0], factor * datum[1], datum[2]];
    for (i, strip) in p.systems[FIN].strips.iter().enumerate() {
        let w = match downwash {
            Downwash::Instant => scratch.fin_wake[i],
            Downwash::Lagged(m) => m.fin_sidewash_mps[i],
        };
        scratch.fin_used[i] = w;
        let v = flow.less_the_gradient(add(side, cross(omega, strip.reference)), strip.reference);
        let mut onset = add(scale(v, -1.0), [0.0, w, 0.0]);
        if let Some(wash) = propwash_at(&flow, scratch, FIN, i) {
            onset[0] -= wash;
        }
        scratch.work[FIN].onset[i] = onset;
    }
    solves[FIN] = context(FIN)
        .solve(&mut scratch.work[FIN], s.formulation, s.start)
        .map_err(|why| Failure { system: FIN, why })?;

    // The forces, surface by surface in definition order, then the body element.
    let mut force = [0.0; 3];
    let mut moment = [0.0; 3];
    for (k, range) in &p.surfaces {
        for i in range.clone() {
            let strip = &p.systems[*k].strips[i];
            #[cfg(test)]
            let terms = scratch.work[*k].terms[i];
            let r = &mut scratch.work[*k].records[i];
            let v = add(r.onset, r.induced);
            let vs = sub(v, scale(strip.span_axis, dot(v, strip.span_axis)));
            let u = length(vs);
            if u > 0.0 {
                let qcl = 0.5 * input.density * u * u * strip.chord * strip.length;
                #[cfg(test)]
                let qcl = {
                    let whole = whole_wind::over_the_span(r.onset, strip.span_axis, dot(v, v) / (u * u));
                    let clear = if *k == FIN { tail_wake::clear(&flow, i) } else { 1.0 };
                    qcl * whole_wind::factor(*k, r.alpha_e, &p.polars[strip.polar], &terms, whole) * clear
                };
                r.lift = scale(cross(vs, strip.span_axis), qcl * r.cl / u);
                r.drag = scale(vs, qcl * r.cd / u);
                r.moment = scale(strip.span_axis, qcl * strip.chord * r.cm);
            } else {
                r.lift = [0.0; 3];
                r.drag = [0.0; 3];
                r.moment = [0.0; 3];
            }
            let f = add(r.lift, r.drag);
            force = add(force, f);
            moment = add(moment, add(cross(strip.reference, f), r.moment));
        }
    }
    #[cfg(test)]
    if let Some([f, m]) = tail_wake::low_rudder(&flow, input) {
        force = add(force, f);
        moment = add(moment, m);
    }
    let body = &p.body;
    let vd = flow.moving(body.drag_point);
    let drag = scale(vd, -0.5 * input.density * length(vd) * body.drag_area);
    force = add(force, drag);
    moment = add(moment, cross(body.drag_point, drag));
    let roll = 0.5
        * input.density
        * body.wing_height_roll
        * datum[0]
        * datum[1]
        * p.reference.area
        * p.reference.span;
    moment = add(moment, [roll, 0.0, 0.0]);
    if !(body.side_force.is_empty() && body.yaw.is_empty()) {
        let (push, yaw) = body_in_a_sideslip(p, input.density, datum);
        force = add(force, push);
        moment = add(moment, add(cross(body.side_point, push), [0.0, 0.0, yaw]));
    }

    // Proposal 3: every strip's force and moment finite, then their sum's.
    if matches!(s.formulation, Formulation::Checked { .. }) {
        let finite = |v: &Vec3| v.iter().all(|x| x.is_finite());
        for (k, work) in scratch.work.iter().enumerate() {
            if !work.records.iter().all(|r| finite(&r.lift) && finite(&r.drag) && finite(&r.moment)) {
                return Err(Failure { system: k, why: Why::NonFinite });
            }
        }
        if !(finite(&force) && finite(&moment)) {
            return Err(Failure { system: FORCES, why: Why::NonFinite });
        }
    }

    let warning = match p.warning {
        Some(w) => {
            let strip = &p.systems[w.system].strips[w.strip];
            let terms = scratch.work[w.system].terms[w.strip];
            let stall = p.polars[strip.polar].alpha_max + terms.angle_shift;
            smoothstep(stall - w.margin, stall, scratch.work[w.system].records[w.strip].alpha_e)
        }
        None => 0.0,
    };
    Ok(Output { force, moment, warning, solves, induced: flow.induced, forward: flow.forward })
}

/// The trial rule of m7-pitch-in-the-turn.md: a strip past its stall feels the whole wind's pressure
/// and not only the part across its span. Off, unless a test asks. The solve never sees it.
#[cfg(test)]
pub(crate) mod whole_wind {
    use vfs_core::math::{DEG, clamp, dot};

    use super::super::section::{ControlTerms, Polar};
    use super::{Failure, Output, Vec3, fdlibm};

    /// It comes in linearly from the greatest lift's angle to this far past it.
    pub(crate) const FADE: f64 = 5.0 * DEG;

    thread_local! {
        /// Which of the wing, the tail and the fin have it.
        pub(crate) static ON: std::cell::Cell<[bool; 3]> = const { std::cell::Cell::new([false; 3]) };
        /// The second test's rule: the wind's true angle to the surface, not the strip's own.
        pub(crate) static TRUE_ANGLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        /// The rule as offered: the whole wind's ratio from the oncoming wind alone.
        pub(crate) static ONCOMING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        /// What this thread's evaluations came to since it was last set.
        pub(crate) static SEEN: std::cell::Cell<Seen> =
            const { std::cell::Cell::new(Seen { stalled: [0; 3], refused: 0, worst: 0.0 }) };
    }

    /// The strip evaluations past the stall on the wing, the tail and the fin, with the rule on or
    /// off; the evaluations the solver refused; and the largest residual of the others.
    #[derive(Debug, Clone, Copy, Default)]
    pub(crate) struct Seen {
        pub(crate) stalled: [u64; 3],
        pub(crate) refused: u64,
        pub(crate) worst: f64,
    }

    /// One evaluation, for [`SEEN`].
    pub(super) fn count(r: &Result<Output, Failure>) {
        let mut seen = SEEN.with(std::cell::Cell::get);
        match r {
            Ok(o) => seen.worst = o.solves.iter().fold(seen.worst, |w, s| w.max(s.residual)),
            Err(_) => seen.refused += 1,
        }
        SEEN.with(|s| s.set(seen));
    }

    /// The whole wind's pressure over the part across the span: `with_induced`, or the oncoming
    /// wind's own under [`ONCOMING`]. Finite wherever that wind isn't all along the span.
    pub(super) fn over_the_span(onset: Vec3, span: Vec3, with_induced: f64) -> f64 {
        if !ONCOMING.with(std::cell::Cell::get) {
            return with_induced;
        }
        let (whole, along) = (dot(onset, onset), dot(onset, span));
        whole / (whole - along * along)
    }

    /// 0 while the strip flies, 1 from [`FADE`] past its stall.
    pub(crate) fn share(alpha_e: f64, polar: &Polar, terms: &ControlTerms) -> f64 {
        let [low, high] = polar.stalls(terms);
        let past = (alpha_e - high).max(low - alpha_e);
        clamp(past / FADE, 0.0, 1.0)
    }

    /// What multiplies the pressure across the span; `whole` is the whole wind's over it.
    pub(super) fn factor(k: usize, alpha_e: f64, polar: &Polar, terms: &ControlTerms, whole: f64) -> f64 {
        let share = share(alpha_e, polar, terms);
        if share == 0.0 {
            return 1.0;
        }
        let mut seen = SEEN.with(std::cell::Cell::get);
        seen.stalled[k] += 1;
        SEEN.with(|s| s.set(seen));
        if !ON.with(std::cell::Cell::get)[k] {
            return 1.0;
        }
        let ratio =
            if TRUE_ANGLE.with(std::cell::Cell::get) { true_angle(alpha_e, polar, whole) } else { 1.0 };
        1.0 + share * (whole * ratio - 1.0)
    }

    /// C_N at the wind's angle γ to the surface over C_N at the strip's own α: sin γ = sin α / √whole,
    /// on α's own side of the vertical.
    fn true_angle(alpha: f64, polar: &Polar, whole: f64) -> f64 {
        let normal = |a: f64| {
            let c = polar.at(a);
            c.cl * fdlibm::cos(a) + c.cd * fdlibm::sin(a)
        };
        let near = fdlibm::asin(clamp(fdlibm::sin(alpha) / fdlibm::sqrt(whole), -1.0, 1.0));
        let back = fdlibm::cos(alpha) < 0.0;
        let gamma = if back { std::f64::consts::PI.copysign(alpha) - near } else { near };
        normal(gamma) / normal(alpha)
    }
}

/// The tailplane's wake over the fin, and the rudder below the tailplane (docs/design/
/// m7-fin-shielding.md, "The form"). Neither is there unless a test sets it. The solve sees neither.
#[cfg(test)]
pub(crate) mod tail_wake {
    use vfs_core::math::{DEG, add, clamp, cross, dot, scale};

    use super::{Flow, Input, Vec3, fdlibm, length};

    /// Below this angle a strip's share comes in linearly from nothing at the stall, °.
    const FROM: usize = 40;

    /// Each fin strip's share in NASA TM 4009's ellipse, at each whole degree from [`FROM`] to 180.
    #[derive(Debug, Clone)]
    pub(crate) struct Wake {
        /// Where the wind's angle is taken, and the tailplane's stall, °.
        pub(crate) at: Vec3,
        pub(crate) stall: f64,
        pub(crate) shares: Vec<Vec<f64>>,
    }

    /// A strip's two edges, root first: z, the leading edge's x and the trailing edge's.
    pub(crate) type Edges = [Vec3; 2];

    impl Wake {
        /// Behind a tailplane whose chord on the centerline has its leading edge at `nose` and is `chord` long.
        pub(crate) fn new(nose: Vec3, chord: f64, stall: f64, strips: &[Edges]) -> Self {
            let at_degree =
                |a: usize| strips.iter().map(|s| inside(nose, chord, a as f64 * DEG, s)).collect();
            Self {
                at: add(nose, [-0.25 * chord, 0.0, 0.0]),
                stall,
                shares: (FROM..=180).map(at_degree).collect(),
            }
        }

        /// Strip `i`'s share in the wake with the wind at `alpha`, °.
        pub(crate) fn share(&self, i: usize, alpha: f64) -> f64 {
            if alpha.is_nan() || alpha <= self.stall {
                return 0.0;
            }
            let from = FROM as f64;
            if alpha < from {
                return self.shares[0][i] * (alpha - self.stall) / (from - self.stall);
            }
            let k = ((alpha - from) as usize).min(self.shares.len() - 2);
            let t = alpha - from - k as f64;
            self.shares[k][i] + t * (self.shares[k + 1][i] - self.shares[k][i])
        }
    }

    /// The share of a strip's area in the ellipse at `alpha`: 3.8c sin α along the wind from 1.4c sin α
    /// ahead of the chord's middle, and √2 c sin α across it.
    pub(crate) fn inside(nose: Vec3, chord: f64, alpha: f64, [root, tip]: &Edges) -> f64 {
        const N: usize = 60;
        let (sin, cos) = (fdlibm::sin(alpha), fdlibm::cos(alpha));
        let (half_length, half_width) = (1.9 * chord * sin, 0.5 * std::f64::consts::SQRT_2 * chord * sin);
        let middle = 0.5 * chord * sin;
        let (mut all, mut shaded) = (0.0, 0.0);
        for j in 0..N {
            let t = (j as f64 + 0.5) / N as f64;
            let [z, front, back] = std::array::from_fn(|k| root[k] + t * (tip[k] - root[k]));
            for q in 0..N {
                let x = front + (back - front) * (q as f64 + 0.5) / N as f64;
                let (aft, up) = (nose[0] - 0.5 * chord - x, nose[2] - z);
                let along = (aft * cos + up * sin - middle) / half_length;
                let across = (up * cos - aft * sin) / half_width;
                all += front - back;
                if along * along + across * across <= 1.0 {
                    shaded += front - back;
                }
            }
        }
        shaded / all
    }

    /// The rudder below the tailplane, a flat plate: its area, its middle and the rudder's travel, rad.
    #[derive(Debug, Clone, Copy)]
    pub(crate) struct Plate {
        pub(crate) area: f64,
        pub(crate) at: Vec3,
        pub(crate) travel: f64,
    }

    thread_local! {
        pub(crate) static WAKE: std::cell::RefCell<Option<Wake>> = const { std::cell::RefCell::new(None) };
        pub(crate) static PLATE: std::cell::Cell<Option<Plate>> = const { std::cell::Cell::new(None) };
        /// The plate's force and its moment about the datum, as last evaluated.
        pub(crate) static GAVE: std::cell::Cell<[Vec3; 2]> = const { std::cell::Cell::new([[0.0; 3]; 2]) };
    }

    /// The wind's angle at `at`, °, from the motion and the turning.
    fn wind_angle(flow: &Flow, at: Vec3) -> f64 {
        let v = flow.at_strip(at);
        fdlibm::atan2(v[2], v[0]) / DEG
    }

    /// The share of fin strip `i` outside the wake: 1 without one.
    pub(super) fn clear(flow: &Flow, i: usize) -> f64 {
        WAKE.with(|w| w.borrow().as_ref().map_or(1.0, |w| 1.0 - w.share(i, wind_angle(flow, w.at))))
    }

    /// Figure 26's shape, set to a square plate's 1.17 at 90°: °, C_N.
    const SQUARE: [[f64; 2]; 6] =
        [[0.0, 0.0], [10.0, 0.71], [20.0, 1.14], [35.0, 1.57], [38.0, 1.17], [90.0, 1.17]];

    fn square_plate(degrees: f64) -> f64 {
        let k = SQUARE.iter().skip(1).position(|p| degrees <= p[0]).unwrap_or(SQUARE.len() - 2);
        let ([a, x], [b, y]) = (SQUARE[k], SQUARE[k + 1]);
        x + (y - x) * (degrees - a) / (b - a)
    }

    /// The plate's force, and its moment about the datum.
    pub(super) fn low_rudder(flow: &Flow, input: &Input) -> Option<[Vec3; 2]> {
        let plate = PLATE.with(std::cell::Cell::get)?;
        let v = scale(flow.at_strip(plate.at), -1.0);
        let speed = length(v);
        // The rudder's command turns the plate as it turns the fin's sections.
        let turned = plate.travel * input.commands.rudder;
        let square = [fdlibm::sin(turned), fdlibm::cos(turned), 0.0];
        let sine = if speed > 0.0 { clamp(dot(v, square) / speed, -1.0, 1.0) } else { 0.0 };
        let c = square_plate(fdlibm::asin(sine.abs()) / DEG).copysign(sine);
        let f = scale(square, 0.5 * input.density * speed * speed * plate.area * c);
        let gave = [f, cross(plate.at, f)];
        GAVE.with(|g| g.set(gave));
        Some(gave)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strips::explore_r4::{RPM, at_the_ground, input as parked_input, parked};
    use crate::strips::gate_h::the_harness;
    use crate::strips::geometry::{Body, Reference};
    use crate::strips::section::tests::thin_airfoil;
    use vfs_core::math::DEG;

    /// U6 (m7-strip-r4-residual.md): U is NaN with a NaN in the datum's velocity, or with a finite
    /// datum in any one strip's onset or propwash, and each such evaluation fails closed.
    #[test]
    fn u6_a_nan_in_the_air_makes_u_nan_and_fails_closed() {
        let h = the_harness();
        let env = at_the_ground();
        let base = parked_input(&h, &env, &parked(&h, &env, 0.0, 0.0, RPM));
        let base = Input { velocity: [20.0, 0.0, 1.0], ..base };
        let mut scratch = h.scratch();
        // An evaluation that passes, so `scratch` holds its propwash and its flow is this one.
        let out = try_evaluate(&h.p, &h.settings, &base, &mut scratch).expect("the base evaluates");
        assert!(out.induced > 0.0, "with propwash");
        let datum = sub(base.velocity, cross(base.rates, base.point));
        let (induced, forward) = (out.induced, out.forward);
        let flow = Flow { omega: base.rates, datum, induced, forward, speed: 0.0, gradient: None };
        let u = residual_speed(&h.p, &flow, &scratch);
        assert!(u.is_finite() && u > length(datum), "the propwash's strips are faster: {u}");

        // The datum's, in each component.
        for axis in 0..3 {
            let mut velocity = base.velocity;
            velocity[axis] = f64::NAN;
            let datum = sub(velocity, cross(base.rates, base.point));
            assert!(residual_speed(&h.p, &Flow { datum, ..flow }, &scratch).is_nan(), "datum axis {axis}");
            let i = Input { velocity, ..base };
            assert!(try_evaluate(&h.p, &h.settings, &i, &mut h.scratch()).is_err(), "datum axis {axis}");
        }
        // One strip's onset, then one strip's propwash, the datum finite: each system's first,
        // middle and last strip.
        for k in 0..3 {
            let n = h.p.systems[k].len();
            for i in [0, n / 2, n - 1] {
                let mut p = h.p.clone();
                p.systems[k].strips[i].reference = [f64::NAN; 3];
                assert!(residual_speed(&p, &flow, &scratch).is_nan(), "system {k}, strip {i}'s onset");
                assert!(
                    try_evaluate(&p, &h.settings, &base, &mut h.scratch()).is_err(),
                    "system {k}, strip {i}'s onset"
                );
                let mut one = scratch.clone();
                one.share[k][i] = f64::NAN;
                assert!(residual_speed(&h.p, &flow, &one).is_nan(), "system {k}, strip {i}'s propwash");
            }
        }
        // Every strip's propwash, from the thrust.
        let i = Input { thrust_n: f64::NAN, ..base };
        assert!(try_evaluate(&h.p, &h.settings, &i, &mut h.scratch()).is_err(), "a NaN thrust");
    }

    /// U7: at exact rest with the propeller stopped U is 0, and every solve's ρ is 0, not 0 / 0.
    #[test]
    fn u7_at_exact_rest_without_propwash_the_residual_is_0() {
        let h = the_harness();
        let env = at_the_ground();
        let i = parked_input(&h, &env, &parked(&h, &env, 0.0, 0.0, 0.0));
        assert_eq!((i.velocity, i.rates, i.thrust_n), ([0.0; 3], [0.0; 3], 0.0), "exact rest");
        let mut scratch = h.scratch();
        let out = try_evaluate(&h.p, &h.settings, &i, &mut scratch).expect("it evaluates at rest");
        let flow = Flow {
            omega: i.rates,
            datum: i.velocity,
            induced: 0.0,
            forward: 0.0,
            speed: 0.0,
            gradient: None,
        };
        assert_eq!(residual_speed(&h.p, &flow, &scratch).to_bits(), 0.0f64.to_bits());
        assert_eq!(out.solves.map(|r| r.residual.to_bits()), [0.0f64.to_bits(); 3]);
    }

    /// A wing of `n` strips per half, chord `chord(y)`, with dihedral `dihedral`, its strips
    /// from the left tip to the right tip as the reference's `planar()` and `wing()` order them.
    fn wing(n: usize, dihedral: f64, chord: impl Fn(f64) -> f64) -> Prepared {
        let (width, t) = (5.5 / n as f64, fdlibm::tan(dihedral));
        let mut strips = Vec::new();
        for side in [-1.0, 1.0] {
            let ks: Vec<usize> = if side < 0.0 { (0..n).rev().collect() } else { (0..n).collect() };
            for k in ks {
                let (y0, y1) = (k as f64 * width, (k + 1) as f64 * width);
                let (ya, yb) = if side < 0.0 { (-y1, -y0) } else { (y0, y1) };
                let (a, b) = ([0.0, ya, -ya.abs() * t], [0.0, yb, -yb.abs() * t]);
                strips.push(Strip::new(
                    a,
                    b,
                    scale(add(a, b), 0.5),
                    sub(b, a),
                    chord(0.5 * (y0 + y1)),
                    0.0,
                    0,
                ));
            }
        }
        let m = strips.len();
        let area = strips.iter().map(|s| s.chord * s.length).sum();
        let reference = Reference { area, span: 11.0, mac: 1.0, mean_point: [0.0; 3] };
        let systems = [System::new(strips, Vec::new(), false, None), System::empty(), System::empty()];
        Prepared::new(
            systems,
            vec![(WING, 0..m)],
            vec![thin_airfoil()],
            reference,
            Body::default(),
            1.0,
            None,
        )
    }

    fn circulations(p: &Prepared, alpha: f64, beta: f64, rates: Vec3) -> Vec<f64> {
        let input = Input {
            point: [0.0; 3],
            velocity: [
                fdlibm::cos(alpha) * fdlibm::cos(beta),
                fdlibm::sin(beta),
                fdlibm::sin(alpha) * fdlibm::cos(beta),
            ],
            rates,
            density: 1.0,
            commands: Commands::default(),
            ground: None,
            thrust_n: 0.0,
            gradient: None,
        };
        let mut scratch = Scratch::new(p);
        let out = evaluate(p, &Settings::bounded(), &input, &mut scratch);
        assert_eq!(out.solves[WING].iterations, 1, "{:?}", out.solves[WING]);
        scratch.work[WING].gamma.clone()
    }

    /// B's first solve is the reference script's linear solve (`system`, `lu_solve`). Checked on
    /// two wings outside gate 2's list, against the script's own numbers (computed once with
    /// docs/design/m7-strip-reference.py's `planar`, `Strip`, `onset` and `solve`).
    #[test]
    fn the_linear_solve_is_the_reference_script_s() {
        let check = |what: &str, g: &[f64], want: &[(usize, f64)], sum: f64| {
            for &(i, v) in want {
                assert!((g[i] / v - 1.0).abs() < 1e-12, "{what} strip {i}: {} against {v}", g[i]);
            }
            let total: f64 = g.iter().sum();
            assert!((total / sum - 1.0).abs() < 1e-12, "{what} sum {total} against {sum}");
        };
        let c0 = 4.0 * 11.0 / (std::f64::consts::PI * 6.0);
        let elliptic =
            wing(8, 0.0, |y| c0 * fdlibm::sqrt((1.0 - (2.0 * y / 11.0) * (2.0 * y / 11.0)).max(0.0)));
        let want = [
            (0, 0.03719264297237327),
            (3, 0.07989822172743644),
            (8, 0.0960890218445938),
            (15, 0.03719264297237328),
        ];
        check("elliptic A 6", &circulations(&elliptic, 1.0 * DEG, 0.0, [0.0; 3]), &want, 1.2276139173926037);
        let dihedral = wing(6, 3.0 * DEG, |_| 1.6);
        let want = [
            (0, -0.05046423055590754),
            (2, 0.04965381058280539),
            (5, 0.258033115217843),
            (6, 0.3370735698486525),
            (11, 0.46849192639152365),
        ];
        let g = circulations(&dihedral, 4.0 * DEG, 3.0 * DEG, [0.02, 0.0, 0.0]);
        check("dihedral, β 3°, p 0.02", &g, &want, 3.2546591998438283);
    }

    /// Attached flow, outside gate 2's wings: B settles at its first update with a residual of
    /// rounding, and D at ω 0.2 converges at the damping's rate to near B's circulation.
    #[test]
    fn both_formulations_settle_in_attached_flow() {
        let c0 = 4.0 * 11.0 / (std::f64::consts::PI * 6.0);
        let p =
            wing(8, 3.0 * DEG, |y| c0 * fdlibm::sqrt((1.0 - (2.0 * y / 11.0) * (2.0 * y / 11.0)).max(0.0)));
        let input = Input {
            point: [0.0; 3],
            velocity: [40.0 * fdlibm::cos(4.0 * DEG), 0.0, 40.0 * fdlibm::sin(4.0 * DEG)],
            rates: [0.0; 3],
            density: 1.225,
            commands: Commands::default(),
            ground: None,
            thrust_n: 0.0,
            gradient: None,
        };
        let mut b = Scratch::new(&p);
        let rb = evaluate(&p, &Settings::bounded(), &input, &mut b).solves[WING];
        assert_eq!(
            (rb.status, rb.iterations, rb.factorizations, rb.active),
            (crate::strips::solve::Status::Settled, 1, 1, 0)
        );
        assert!(rb.residual < 1e-13, "{rb:?}");
        let mut d = Scratch::new(&p);
        let rd = evaluate(&p, &Settings::damped(0.2), &input, &mut d).solves[WING];
        assert_eq!((rd.iterations, rd.factorizations, rd.active), (83, 1, 0));
        assert!(rd.residual < 1e-8 && rd.residual <= rd.residual_half, "{rd:?}");
        for (gb, gd) in b.work[WING].gamma.iter().zip(&d.work[WING].gamma) {
            assert!((gd / gb - 1.0).abs() < 5e-3, "{gb} {gd}");
        }
    }

    /// In attached flow each formulation reaches one solution from all three starts.
    #[test]
    fn every_start_reaches_the_same_attached_solution() {
        let p = wing(8, 3.0 * DEG, |_| 1.6);
        let input = Input {
            point: [0.0; 3],
            velocity: [40.0 * fdlibm::cos(6.0 * DEG), 2.0, 40.0 * fdlibm::sin(6.0 * DEG)],
            rates: [0.1, 0.0, 0.05],
            density: 1.225,
            commands: Commands::default(),
            ground: None,
            thrust_n: 0.0,
            gradient: None,
        };
        for base in [Settings::bounded(), Settings::damped(0.2)] {
            let mut first: Option<Vec<f64>> = None;
            for start in [Start::Linear, Start::Zero, Start::Decoupled] {
                let settings = Settings { start, ..base };
                let mut scratch = Scratch::new(&p);
                let r = evaluate(&p, &settings, &input, &mut scratch).solves[WING];
                assert!(r.residual < 1e-8, "{start:?}: {r:?}");
                let g = scratch.work[WING].gamma.clone();
                match &first {
                    None => first = Some(g),
                    Some(f) => {
                        for (a, b) in f.iter().zip(&g) {
                            assert!((a - b).abs() <= 1e-8 * a.abs().max(1e-3), "{start:?}: {a} {b}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn k_is_stated_by_the_damping() {
        assert_eq!([0.05, 0.1, 0.2].map(damped_iterations), [360, 175, 83]);
    }
}
