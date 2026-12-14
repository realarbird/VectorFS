//! The ground images' fade by the legs' angle (docs/design/m7-strip-fade.md): gates F1, F3(a)
//! and F4, written and committed with the fade's code before they run. F2 and F3(b) judge B as
//! admitted, so they come with B's gates (the note's order, step 3).
//!
//! Every draw is SplitMix64, as `tick_identity.rs` implements it, seeded 0x5EED_FADE. Each gate
//! starts its own stream at that seed and draws in the order its text lists (disclosed in the
//! note's step 2 section): one stream through F2 to F4 would tie F4's landing draws to F2 and
//! F3(b), which run later, with B's gates.
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::math::{DEG, Vec3, dot};

use super::cases::{self, COUNTS, LEGACY_WING_POINT, at_counts};
use super::checks::{flight, ground_at};
use super::diagnostic::{self, STARTS, formulations};
use super::evaluate::{
    Commands, Ground, Input, LEG_FADE, Output, Scratch, Settings, evaluate, legs_angle, legs_weight,
};
use super::geometry::{Prepared, prepare};
use super::profile;
use super::solve::{SolveReport, Status};
use crate::aircraft::trainer;

/// The gates' seed (the note's section 3). B1's 0x5EED_B001 and the exploration's 0x5EED_E0E3
/// to 0x5EED_E0E5 aren't used.
const SEED: u64 = 0x5EED_FADE;
/// The flows' speed, m/s, and sea level's density, kg/m³.
const SPEED: f64 = 40.0;
const DENSITY: f64 = 1.225;

/// SplitMix64, as `tick_identity.rs` has it.
struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [a, b), from the top 53 bits.
    fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * ((self.next() >> 11) as f64 / 9_007_199_254_740_992.0)
    }

    /// A standard normal, by Box and Muller from two uniforms, with fdlibm's log and cos. The
    /// first is taken as 1 − u, in (0, 1], so its log is finite.
    fn normal(&mut self) -> f64 {
        let u = 1.0 - self.uniform(0.0, 1.0);
        let v = self.uniform(0.0, 1.0);
        (-2.0 * fdlibm::log(u)).sqrt() * fdlibm::cos(2.0 * std::f64::consts::PI * v)
    }

    /// A flow (the note's section 3): the six numbers (V, ω b/2) uniform on the unit sphere in
    /// six dimensions, scaled to 40 m/s; then the elevator, aileron, rudder and trim uniform in
    /// [−1, 1], and the flaps in [0, 1]. Sea level, at the datum.
    fn flow(&mut self, span: f64, ground: Option<Ground>) -> Input {
        let g: [f64; 6] = std::array::from_fn(|_| self.normal());
        let length = g.iter().map(|x| x * x).sum::<f64>().sqrt();
        let u = g.map(|x| SPEED * x / length);
        let commands = Commands {
            elevator: self.uniform(-1.0, 1.0),
            aileron: self.uniform(-1.0, 1.0),
            rudder: self.uniform(-1.0, 1.0),
            trim: self.uniform(-1.0, 1.0),
            flaps: self.uniform(0.0, 1.0),
        };
        Input {
            point: [0.0; 3],
            velocity: [u[0], u[1], u[2]],
            rates: [u[3], u[4], u[5]].map(|w| w * 2.0 / span),
            density: DENSITY,
            commands,
            ground,
        }
    }
}

/// The scan's plane (the note's section 3, "The planes"): bank φ and the scan's own angle θ,
/// not Euler angles, the upward normal (sin θ cos φ, −sin φ, −cos θ cos φ) and the legacy wing
/// point h/b spans above it. With the lowest bound segment end's height above it.
fn plane(p: &Prepared, theta: f64, phi: f64, h: f64) -> (Ground, f64) {
    let normal =
        [fdlibm::sin(theta) * fdlibm::cos(phi), -fdlibm::sin(phi), -fdlibm::cos(theta) * fdlibm::cos(phi)];
    let g = Ground { normal, datum_height: h * p.reference.span - dot(normal, LEGACY_WING_POINT) };
    let lowest = p
        .systems
        .iter()
        .flat_map(|s| &s.strips)
        .flat_map(|t| [t.a, t.b])
        .map(|e| dot(normal, e) + g.datum_height)
        .fold(f64::INFINITY, f64::min);
    (g, lowest)
}

/// The force, the moment, the warning and every strip's record, as bits.
fn record_bits(out: &Output, s: &Scratch) -> Vec<u64> {
    let mut v: Vec<u64> =
        out.force.iter().chain(&out.moment).chain([&out.warning]).map(|x| x.to_bits()).collect();
    for w in &s.work {
        for r in &w.records {
            let vectors = r.onset.iter().chain(&r.induced).chain(&r.lift).chain(&r.drag).chain(&r.moment);
            v.extend(vectors.map(|x| x.to_bits()));
            v.extend([r.alpha_e, r.cl, r.cd, r.cm, r.circulation].map(f64::to_bits));
        }
    }
    v
}

/// Every solve's report, as bits.
fn report_bits(out: &Output) -> Vec<u64> {
    let status = |s: Status| match s {
        Status::Settled => 0,
        Status::Cycle => 1,
        Status::StillChanging => 2,
        Status::Iterated => 3,
    };
    out.solves
        .iter()
        .flat_map(|r: &SolveReport| {
            [
                r.residual.to_bits(),
                r.residual_half.to_bits(),
                u64::from(r.iterations),
                u64::from(r.factorizations),
                u64::from(r.active),
                status(r.status),
            ]
        })
        .collect()
}

fn the_profile() -> (vfs_core::flight_model::StripAerodynamicsDefinition, f64) {
    (profile::strip_profile().0, trainer().wing_area)
}

// F1. The fade is continuous in the legs' angle.

/// F1 on an angle and a weight, so its mutations can stand in for either.
fn f1(angle: fn(Vec3) -> f64, weight: fn(f64, (f64, f64)) -> f64) -> Vec<String> {
    let mut f = Vec::new();
    let (from, to) = LEG_FADE;
    let v = |psi: f64| weight(psi, LEG_FADE);
    if v(from).to_bits() != 1.0f64.to_bits() || v(to).to_bits() != 0.0f64.to_bits() {
        f.push(format!("v(ψ₀) {:e} and v(ψ₁) {:e}, not 1 and 0", v(from), v(to)));
    }
    for d in -90..=90 {
        let psi = f64::from(d) * DEG;
        let want = if d <= 25 {
            Some(1.0f64)
        } else if d >= 40 {
            Some(0.0)
        } else {
            None
        };
        if let Some(want) = want
            && v(psi).to_bits() != want.to_bits()
        {
            f.push(format!("v at {d}° is {:e}, not exactly {want}", v(psi)));
        }
    }
    // 10,001 evenly spaced angles over [ψ₀ − 1°, ψ₁ + 1°].
    let (a, b) = (from - DEG, to + DEG);
    let at = |i: u32| a + (b - a) * f64::from(i) / 10_000.0;
    let slope = 1.5 / (to - from);
    let (mut rises, mut steep, mut worst) = (0, 0, 0.0f64);
    for i in 0..10_000 {
        let (x0, x1) = (at(i), at(i + 1));
        let change = v(x1) - v(x0);
        let bound = slope * (x1 - x0) + 1e-15;
        worst = worst.max(change.abs() / bound);
        if change > 0.0 {
            rises += 1;
        }
        if change.abs() > bound {
            steep += 1;
        }
    }
    println!(
        "F1: over 10,001 angles, {rises} rises, {steep} steps past the bound, the largest at {worst:.6} of it"
    );
    if rises > 0 || steep > 0 {
        f.push(format!("over 10,001 angles: {rises} rises and {steep} changes over the bound"));
    }
    // The sign: the plane pitched θ nose-up against the body, bank 0.
    let mut largest = 0.0f64;
    for d in -89..=89 {
        let theta = f64::from(d) * DEG;
        let psi = angle([fdlibm::sin(theta), 0.0, -fdlibm::cos(theta)]);
        largest = largest.max((psi - theta).abs());
        if (psi - theta).abs() > 1e-12 {
            f.push(format!("at θ {d}°, ψ is {:.15}°", psi / DEG));
        }
    }
    println!("F1: ψ against θ from −89° to 89°, the largest difference {largest:.3e} rad");
    f
}

#[test]
fn fade_f1_is_continuous_in_the_legs_angle() {
    let f = f1(legs_angle, legs_weight);
    assert!(f.is_empty(), "F1:\n{}", f.join("\n"));
}

#[test]
fn fade_f1_fails_with_the_angle_s_sign_flipped() {
    assert!(!f1(|n| -legs_angle(n), legs_weight).is_empty());
}

#[test]
fn fade_f1_fails_with_a_step_at_psi_0() {
    assert!(!f1(legs_angle, |psi, (from, _)| if psi <= from { 1.0 } else { 0.0 }).is_empty());
}

/// The band is in every formulation's settings, B's and D's (the note's section 2, "The code").
#[test]
fn fade_every_formulation_carries_the_band() {
    assert_eq!(LEG_FADE, (25.0 * DEG, 40.0 * DEG));
    for (name, s) in formulations() {
        assert_eq!(s.leg_fade, Some(LEG_FADE), "{name}");
    }
}

// F3(a). The scan's failing cells, past the fade, are free air's.

/// The scan's failing cells as (bank, θ, h/b), in the note's order. The last, (180°, −35°,
/// 0.3), is inside the band and only in F3(b).
const CELLS: [(f64, f64, f64); 15] = [
    (0.0, 50.0, 0.5),
    (0.0, 60.0, 0.5),
    (0.0, 70.0, 0.5),
    (0.0, 80.0, 0.5),
    (0.0, 80.0, 1.0),
    (0.0, 90.0, 0.5),
    (0.0, 90.0, 1.0),
    (0.0, 90.0, 1.5),
    (30.0, 80.0, 0.5),
    (30.0, 90.0, 0.5),
    (180.0, -90.0, 0.5),
    (180.0, -90.0, 1.0),
    (180.0, -90.0, 1.5),
    (180.0, -60.0, 0.5),
    (180.0, -35.0, 0.3),
];

/// F3(a) under B and under D at ω 0.1 as `settings` gives them from their own settings.
fn f3a(settings: fn(Settings) -> Settings) -> Vec<String> {
    let mut f = Vec::new();
    let (d, area) = the_profile();
    let p = prepare(&at_counts(&d, 16, 8, 8), area).unwrap();
    let b = p.reference.span;
    let mut rng = SplitMix(SEED);
    let (mut ground_scratch, mut free_scratch) = (Scratch::new(&p), Scratch::new(&p));
    let mut compared = 0;
    for &(bank, theta, h) in &CELLS[..14] {
        let (g, lowest) = plane(&p, theta * DEG, bank * DEG, h);
        let psi = legs_angle(g.normal);
        if lowest <= 0.0 || psi < LEG_FADE.1 {
            f.push(format!("({bank}°, {theta}°, {h}): lowest end {lowest}, ψ {:.3}°", psi / DEG));
            continue;
        }
        let mut differ = 0;
        for _ in 0..300 {
            let input = rng.flow(b, Some(g));
            for (name, s) in [("B", Settings::bounded()), ("D at ω 0.1", Settings::damped(0.1))] {
                let s = settings(s);
                let over = evaluate(&p, &s, &input, &mut ground_scratch);
                let free = evaluate(&p, &s, &Input { ground: None, ..input }, &mut free_scratch);
                compared += 1;
                if record_bits(&over, &ground_scratch) != record_bits(&free, &free_scratch) {
                    differ += 1;
                    if differ <= 3 {
                        f.push(format!("({bank}°, {theta}°, {h}), {name}: not free air's"));
                    }
                }
            }
        }
        println!("F3(a): bank {bank}°, θ {theta}°, h/b {h}: ψ {:.3}°, {differ} of 600 differ", psi / DEG);
    }
    println!("F3(a): {compared} evaluations compared with free air's");
    f
}

#[test]
#[ignore = "gate F3(a): 16,800 evaluations under B and D at ω 0.1; by hand, in release, once"]
fn fade_f3a_the_scan_s_failing_cells_past_the_fade_are_free_air_s() {
    let f = f3a(|s| s);
    assert!(f.is_empty(), "F3(a):\n{}", f.join("\n"));
}

#[test]
#[ignore = "F3(a)'s mutation: as long as the gate; by hand, in release, with it"]
fn fade_f3a_fails_with_the_fade_off() {
    assert!(!f3a(|s| Settings { leg_fade: None, ..s }).is_empty());
}

// F4. The slice's landing attitudes are bit-identical.

/// One F4 comparison: `settings(s)` against `s` without the fade, on fresh scratch each.
struct Compare<'a> {
    p: &'a Prepared,
    with: Scratch,
    without: Scratch,
    compared: usize,
    differ: Vec<String>,
}

impl<'a> Compare<'a> {
    fn new(p: &'a Prepared) -> Self {
        Self { p, with: Scratch::new(p), without: Scratch::new(p), compared: 0, differ: Vec::new() }
    }

    fn one(
        &mut self,
        s: Settings,
        settings: fn(Settings) -> Settings,
        input: &Input,
        what: impl Fn() -> String,
    ) {
        let a = evaluate(self.p, &settings(s), input, &mut self.with);
        let b = evaluate(self.p, &Settings { leg_fade: None, ..s }, input, &mut self.without);
        self.compared += 1;
        let same = record_bits(&a, &self.with) == record_bits(&b, &self.without)
            && report_bits(&a) == report_bits(&b);
        if !same {
            self.differ.push(what());
        }
    }
}

/// F4 under B with K_B 16 and D at ω 0.05, 0.1 and 0.2, as `settings` gives them from their own
/// settings, against `leg_fade: None`.
fn f4(settings: fn(Settings) -> Settings) -> Vec<String> {
    let (d, area) = the_profile();
    let mut f = Vec::new();
    let mut report = |what: &str, c: Compare| {
        println!("F4: {what}: {} evaluations, {} differ", c.compared, c.differ.len());
        f.extend(c.differ.into_iter().take(5).map(|x| format!("{what}: {x}")));
    };

    // The diagnostic's ground slice, each point from the three starts, at the profile's counts.
    let p = prepare(&at_counts(&d, 16, 8, 8), area).unwrap();
    let mut c = Compare::new(&p);
    let points = diagnostic::slice();
    for (name, s) in formulations() {
        for pt in &points {
            let input = diagnostic::input(&p, pt);
            for start in STARTS {
                c.one(Settings { start, ..s }, settings, &input, || {
                    format!("{name}, {}, {start:?}", pt.label())
                });
            }
        }
    }
    report("the diagnostic's ground slice", c);

    // Slice gate 4's cases with a height, at its three counts.
    for (wing, tail, fin) in COUNTS {
        let q = prepare(&at_counts(&d, wing, tail, fin), area).unwrap();
        let mut c = Compare::new(&q);
        for case in cases::gate_4().iter().filter(|c| c.height.is_some()) {
            let input = cases::input(&q, case);
            for (name, s) in formulations() {
                c.one(s, settings, &input, || format!("{name}, {}", case.name));
            }
        }
        report(&format!("slice gate 4's ground cases at ({wing}, {tail}, {fin})"), c);
    }

    // Item 6's ground checks (checks::ground), on the profile as prepared there: free air's bits
    // from 2 b, the fade's and the floor's ends at ±1e-9 b, and h/b 0.1. Pitch 0.
    let q = prepare(&d, area).unwrap();
    let b = q.reference.span;
    let base = flight(&q, 6.0 * DEG, 0.0, 40.0, 0.0, Commands::default());
    let g60 = ground_at(&q, 0.0, 60.0 * DEG);
    let least = q
        .systems
        .iter()
        .flat_map(|sy| &sy.strips)
        .flat_map(|st| [st.a, st.b])
        .map(|e| g60.datum_height + dot(g60.normal, e))
        .fold(f64::INFINITY, f64::min);
    let mut grounds = vec![(2.0 * b, 0.0), (2.5 * b, 0.0), (4.0 * b, 0.0), (0.1 * b, 0.0)];
    for (h, bank) in [(1.5 * b, 0.0), (2.0 * b, 0.0)] {
        grounds.extend([(h - 1e-9 * b, bank), (h + 1e-9 * b, bank)]);
    }
    let mut c = Compare::new(&q);
    for (name, s) in formulations() {
        let floor_start = s.floor - least;
        let ends = [(floor_start - 1e-9 * b, 60.0 * DEG), (floor_start + 1e-9 * b, 60.0 * DEG)];
        for &(h, bank) in grounds.iter().chain(&ends) {
            let input = Input { ground: Some(ground_at(&q, h, bank)), ..base };
            c.one(s, settings, &input, || format!("{name}, h {h}, bank {:.0}°", bank / DEG));
        }
    }
    report("item 6's ground checks", c);

    // 2,000 landing draws: θ in [−10°, 20°], bank in [−30°, 30°], h/b in [0.1, 0.3], drawn again
    // until clear of the plane; then a flow.
    let mut rng = SplitMix(SEED);
    let span = p.reference.span;
    let mut draws = Vec::with_capacity(2_000);
    let mut redrawn = 0;
    while draws.len() < 2_000 {
        let theta = rng.uniform(-10.0, 20.0) * DEG;
        let bank = rng.uniform(-30.0, 30.0) * DEG;
        let h = rng.uniform(0.1, 0.3);
        let (g, lowest) = plane(&p, theta, bank, h);
        if lowest <= 0.0 {
            redrawn += 1;
            continue;
        }
        draws.push((theta, bank, h, rng.flow(span, Some(g))));
    }
    let psi_max =
        draws.iter().map(|d| legs_angle(d.3.ground.unwrap().normal)).fold(f64::NEG_INFINITY, f64::max);
    println!("F4: landing draws: 2,000, {redrawn} drawn again, the largest ψ {:.3}°", psi_max / DEG);
    let mut c = Compare::new(&p);
    for (name, s) in formulations() {
        for (k, (theta, bank, h, input)) in draws.iter().enumerate() {
            c.one(s, settings, input, || {
                format!("{name}, draw {k}: θ {:.3}°, bank {:.3}°, h/b {h:.3}", theta / DEG, bank / DEG)
            });
        }
    }
    report("the landing draws", c);
    f
}

#[test]
#[ignore = "gate F4: 47,000 evaluations under B and D; by hand, in release, once"]
fn fade_f4_the_slice_s_landing_attitudes_are_bit_identical() {
    let f = f4(|s| s);
    assert!(f.is_empty(), "F4:\n{}", f.join("\n"));
}

#[test]
#[ignore = "F4's mutation: as long as the gate; by hand, in release, with it"]
fn fade_f4_fails_with_psi_0_at_10_degrees() {
    assert!(!f4(|s| Settings { leg_fade: Some((10.0 * DEG, LEG_FADE.1)), ..s }).is_empty());
}
