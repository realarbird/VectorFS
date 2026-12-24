//! Slice gate 5, the lags and the memory (m7-strip-step3.md, "Slice gate 5"), on the trainer's
//! frozen profile through `prepare`, `targets`, `advance` and `evaluate`. Written and committed
//! before step 3's code, and run once.
//!
//! Every evaluation is B as proposed (`Settings::bounded()`) except item 6's, which runs D at
//! ω 0.2 as well. h is 1/120 s.
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::{LiftingSurfaceKind, StripAerodynamicsDefinition, StripAerodynamicsState};
use vfs_core::math::DEG;

use super::cases::{Case, gate_4, input as case_input};
use super::checks::{flight, ground_at};
use super::evaluate::{Commands, Downwash, Input, Output, Scratch, Settings, evaluate_with};
use super::gate_h::the_harness;
use super::geometry::{FIN, Prepared, TAIL, prepare};
use super::lag::{Targets, advance, checked_memory, initial_memory, targets};
use super::legacy::Legacy;
use super::profile;
use crate::aircraft::trainer;

/// |got − want| ≤ bound, false for a NaN.
pub(crate) fn near(got: f64, want: f64, bound: f64) -> bool {
    (got - want).abs() <= bound
}

/// The step, s.
pub(crate) const H: f64 = 1.0 / 120.0;

/// The trainer's profile and its prepared form, at the profile's own counts.
pub(crate) fn the_profile() -> (StripAerodynamicsDefinition, Prepared) {
    let (d, _) = profile::strip_profile();
    let a = trainer();
    let p = prepare(&d, a.wing_area, a.prop_diameter).expect("the profile prepares");
    (d, p)
}

/// dᵢ, by the test: the wing's mean quarter-chord x, the area-weighted mean of the wing strips'
/// reference x, less the strip's reference x.
pub(crate) fn distances(p: &Prepared, k: usize) -> Vec<f64> {
    p.systems[k].strips.iter().map(|s| p.reference.mean_point[0] - s.reference[0]).collect()
}

/// A memory of the prepared form's lengths, every tail value `tail` and every fin value `fin`.
pub(crate) fn filled(p: &Prepared, tail: f64, fin: f64) -> StripAerodynamicsState {
    StripAerodynamicsState {
        tail_downwash_mps: vec![tail; p.systems[TAIL].len()],
        fin_sidewash_mps: vec![fin; p.systems[FIN].len()],
    }
}

/// The memory at the targets.
pub(crate) fn as_memory(t: &Targets) -> StripAerodynamicsState {
    StripAerodynamicsState { tail_downwash_mps: t.tail.clone(), fin_sidewash_mps: t.fin.clone() }
}

pub(crate) fn memory_bits(m: &StripAerodynamicsState) -> Vec<u64> {
    m.tail_downwash_mps.iter().chain(&m.fin_sidewash_mps).map(|x| x.to_bits()).collect()
}

pub(crate) fn target_bits(t: &Targets) -> Vec<u64> {
    t.tail.iter().chain(&t.fin).chain(&t.tail_tau).chain(&t.fin_tau).map(|x| x.to_bits()).collect()
}

/// Everything an evaluation writes, step 3's outputs included, as bits.
pub(crate) fn all_bits(out: &Output, s: &Scratch) -> Vec<u64> {
    let mut v: Vec<u64> = out
        .force
        .iter()
        .chain(&out.moment)
        .chain([&out.warning, &out.induced, &out.forward])
        .map(|x| x.to_bits())
        .collect();
    v.extend(force_moment_records(out, s).into_iter().skip(6));
    for k in 0..3 {
        v.extend(s.share[k].iter().chain(&s.increment[k]).map(|x| x.to_bits()));
    }
    let lags = s.tail_wake.iter().chain(&s.fin_wake).chain(&s.tail_tau).chain(&s.fin_tau);
    v.extend(lags.chain(&s.tail_used).chain(&s.fin_used).map(|x| x.to_bits()));
    v
}

/// The force, the moment and every strip's record, as bits (item 6's comparison).
pub(crate) fn force_moment_records(out: &Output, s: &Scratch) -> Vec<u64> {
    let mut v: Vec<u64> = out.force.iter().chain(&out.moment).map(|x| x.to_bits()).collect();
    for w in &s.work {
        for r in &w.records {
            let vectors = r.onset.iter().chain(&r.induced).chain(&r.lift).chain(&r.drag).chain(&r.moment);
            v.extend(vectors.map(|x| x.to_bits()));
            v.extend([r.alpha_e, r.cl, r.cd, r.cm, r.circulation].map(f64::to_bits));
        }
    }
    v
}

/// Still air at rest at sea level, nothing moving, with `thrust`.
fn rest(thrust: f64) -> Input {
    Input {
        point: [0.0; 3],
        velocity: [0.0; 3],
        rates: [0.0; 3],
        density: 1.225,
        commands: Commands::default(),
        ground: None,
        thrust_n: thrust,
        gradient: None,
    }
}

fn report(failures: &[String]) {
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}

/// The lags as (name, system, targets, time constants), for the loops.
fn lags(t: &Targets) -> [(&'static str, usize, &[f64], &[f64]); 2] {
    [("tail", TAIL, &t.tail, &t.tail_tau), ("fin", FIN, &t.fin, &t.fin_tau)]
}

fn values(m: &StripAerodynamicsState, k: usize) -> &[f64] {
    if k == TAIL { &m.tail_downwash_mps } else { &m.fin_sidewash_mps }
}

// Item 1. The step response is exact.
#[test]
fn gate_5_item_1_the_step_response_is_exact() {
    item_1_on(&the_harness());
}

pub(super) fn item_1_on(h: &super::flight::Harness) {
    let p = &h.p;
    let settings = Settings::bounded();
    let (speed, alpha) = (40.0, 4.0 * DEG);
    // V 40 m/s, α 4°, β 0, no rotation and thrust 0.
    let input = flight(p, alpha, 0.0, speed, 0.0, Commands::default());
    assert_eq!((input.rates, input.thrust_n, input.velocity[1]), ([0.0; 3], 0.0, 0.0));
    let v_cos_alpha = speed * fdlibm::cos(alpha);
    assert_eq!(input.velocity[0], v_cos_alpha);
    let t = targets(p, &settings, &input, &mut Scratch::new(p));
    let mut f = Vec::new();
    for (name, k, target, tau) in lags(&t) {
        let d = distances(p, k);
        assert_eq!((target.len(), tau.len()), (d.len(), d.len()), "{name}");
        for (i, di) in d.iter().enumerate() {
            let want = di / v_cos_alpha;
            if !near(tau[i], want, 1e-15 * want) {
                f.push(format!("{name} {i}: τ {} against d / (V cos α) {want}", tau[i]));
            }
        }
    }
    let within = |got: f64, want: f64, target: f64| (got - want).abs() <= 1e-13 * target.abs() + 1e-15;
    // n steps of h from memory 0, n up to 240.
    let mut m = filled(p, 0.0, 0.0);
    for n in 1..=240 {
        m = advance(&m, &t, H);
        for (name, k, target, tau) in lags(&t) {
            for (i, &l) in values(&m, k).iter().enumerate() {
                let want = target[i] * (1.0 - fdlibm::exp(-(n as f64 * H) / tau[i]));
                if !within(l, want, target[i]) {
                    f.push(format!("{name} {i}, step {n}: {l} against {want}"));
                }
            }
        }
    }
    // One step of 2h against two of h.
    let zero = filled(p, 0.0, 0.0);
    let (once, twice) = (advance(&zero, &t, 2.0 * H), advance(&advance(&zero, &t, H), &t, H));
    for (name, k, target, _) in lags(&t) {
        for (i, (&a, &b)) in values(&once, k).iter().zip(values(&twice, k)).enumerate() {
            if !within(a, b, target[i]) {
                f.push(format!("{name} {i}: one step of 2h {a}, two of h {b}"));
            }
        }
    }
    // Starting at the target, one step returns it to the bit.
    let at = as_memory(&t);
    if memory_bits(&advance(&at, &t, H)) != memory_bits(&at) {
        f.push("a step from the target moved it".into());
    }
    println!("item 1: tail targets {:.6?}…, τ {:.6?}…; {} failures", &t.tail[..2], &t.tail_tau[..2], f.len());
    report(&f);
}

// Item 2. At rest, thrust 0; and at rest with thrust.
#[test]
fn gate_5_item_2_at_rest() {
    item_2_on(&the_harness());
}

pub(super) fn item_2_on(h: &super::flight::Harness) {
    let (d, p) = (&h.d, &h.p);
    let settings = Settings::bounded();
    let minimum = d.lag.minimum_airspeed_mps;
    let mut f = Vec::new();
    for ground in [None, Some(ground_at(p, 0.2 * p.reference.span, 0.0))] {
        let input = Input { ground, ..rest(0.0) };
        let t = targets(p, &settings, &input, &mut Scratch::new(p));
        let after = advance(&filled(p, 1.0, 1.0), &t, H);
        for (name, k, target, tau) in lags(&t) {
            for (i, di) in distances(p, k).iter().enumerate() {
                if target[i] != 0.0 {
                    f.push(format!("{name} {i} ({ground:?}): target {} at rest", target[i]));
                }
                let want_tau = di / minimum;
                if tau[i].to_bits() != want_tau.to_bits() {
                    f.push(format!("{name} {i} ({ground:?}): τ {} against d / U_min {want_tau}", tau[i]));
                }
                let want = fdlibm::exp(-H / want_tau);
                if values(&after, k)[i].to_bits() != want.to_bits() {
                    f.push(format!(
                        "{name} {i} ({ground:?}): from 1, {} against exp(−h/τ) {want}",
                        values(&after, k)[i]
                    ));
                }
            }
        }
    }
    // At rest with the propeller's static full-power thrust, the legacy's where its factor is 1.
    let thrust = Legacy::new().static_thrust_of(h);
    let input = rest(thrust);
    let mut s = Scratch::new(p);
    evaluate_with(p, &settings, &input, Downwash::Instant, &mut s);
    let t = targets(p, &settings, &input, &mut Scratch::new(p));
    for (name, k, _, tau) in lags(&t) {
        for (i, di) in distances(p, k).iter().enumerate() {
            let speed = (s.share[k][i] * s.increment[k][i]).max(minimum);
            let want = di / speed;
            if !near(tau[i], want, 1e-15 * want) {
                f.push(format!(
                    "{name} {i}, thrust {thrust} N: τ {} against d / max(s Δu, U_min) {want} (s {}, Δu {})",
                    tau[i], s.share[k][i], s.increment[k][i]
                ));
            }
        }
    }
    println!(
        "item 2: static thrust {thrust:.3} N; tail τ {:.4?}; fin τ {:.4?}; {} failures",
        t.tail_tau,
        t.fin_tau,
        f.len()
    );
    report(&f);
}

/// A scripted integrator's use of the memory (item 3): its stages read the memory, and only an
/// acceptance stores the update.
struct Harness<'a> {
    p: &'a Prepared,
    settings: Settings,
    memory: StripAerodynamicsState,
    scratch: Scratch,
}

impl Harness<'_> {
    fn stage(&mut self, input: &Input) -> Output {
        evaluate_with(self.p, &self.settings, input, Downwash::Lagged(&self.memory), &mut self.scratch)
    }

    fn accept(&mut self, input: &Input, h: f64) {
        let t = targets(self.p, &self.settings, input, &mut self.scratch);
        self.memory = advance(&self.memory, &t, h);
    }
}

/// A state in item 3's and item 5's set: α, β, q and thrust.
fn state(p: &Prepared, alpha_deg: f64, beta_deg: f64, q: f64, thrust: f64) -> Input {
    let mut input = flight(p, alpha_deg * DEG, beta_deg * DEG, 40.0, 0.0, Commands::default());
    input.rates = [0.0, q, 0.0];
    input.thrust_n = thrust;
    input
}

// Item 3. Nothing is committed but an accepted step's update.
#[test]
fn gate_5_item_3_only_an_acceptance_commits() {
    item_3_on(&the_harness());
}

pub(super) fn item_3_on(flown: &super::flight::Harness) {
    let p = &flown.p;
    let settings = Settings::bounded();
    let start = state(p, 3.0, 2.0, 0.05, 1600.0);
    let memory = initial_memory(p, &settings, &start, &mut Scratch::new(p));
    let before = memory_bits(&memory);
    let mut h = Harness { p, settings, memory, scratch: Scratch::new(p) };
    // Four stages at four different states, then a rejection.
    for x in [
        state(p, 3.5, 2.0, 0.08, 1500.0),
        state(p, 4.5, 1.0, 0.12, 1200.0),
        state(p, 6.0, -1.0, 0.2, 900.0),
        state(p, 5.0, 0.0, -0.1, 0.0),
    ] {
        h.stage(&x);
    }
    let mut f = Vec::new();
    if memory_bits(&h.memory) != before {
        f.push("four stages and a rejection changed the memory".into());
    }
    // An acceptance stores the update, and only it.
    let accepted = state(p, 4.0, 1.5, 0.1, 1400.0);
    let want = advance(&h.memory, &targets(p, &settings, &accepted, &mut Scratch::new(p)), H);
    h.accept(&accepted, H);
    if memory_bits(&h.memory) != memory_bits(&want) {
        f.push("the acceptance's memory isn't advance(memory, targets(accepted), h)".into());
    }
    if memory_bits(&h.memory) == before {
        f.push("the acceptance left the memory as it was".into());
    }
    report(&f);
}

/// Item 4's ramp: step k at α 4°/s × k h, pitching at 4°/s, 40 m/s, thrust 1,600 N.
fn ramp(p: &Prepared, k: usize) -> Input {
    let rate = 4.0 * DEG;
    let mut input = flight(p, rate * (k as f64 * H), 0.0, 40.0, 0.0, Commands::default());
    input.rates = [0.0, rate, 0.0];
    input.thrust_n = 1600.0;
    input
}

/// Steps `from` to `to` of the ramp from `memory`: each step's output, evaluated in `Lagged`
/// mode at its state, and the memory its acceptance stores, as bits.
fn run(
    p: &Prepared,
    memory: &mut StripAerodynamicsState,
    from: usize,
    to: usize,
) -> Vec<(Vec<u64>, Vec<u64>)> {
    let settings = Settings::bounded();
    let mut scratch = Scratch::new(p);
    let mut steps = Vec::new();
    for k in from..=to {
        let input = ramp(p, k);
        let out = evaluate_with(p, &settings, &input, Downwash::Lagged(memory), &mut scratch);
        let bits = all_bits(&out, &scratch);
        let t = targets(p, &settings, &input, &mut scratch);
        *memory = advance(memory, &t, H);
        steps.push((bits, memory_bits(memory)));
    }
    steps
}

// Item 4. Resume.
#[test]
fn gate_5_item_4_a_resumed_run_is_the_uninterrupted_run() {
    item_4_on(&the_harness());
}

pub(super) fn item_4_on(h: &super::flight::Harness) {
    let (d, p) = (&h.d, &h.p);
    let settings = Settings::bounded();
    let initial = initial_memory(p, &settings, &ramp(p, 0), &mut Scratch::new(p));
    // The uninterrupted run.
    let mut memory = initial.clone();
    let whole = run(p, &mut memory, 1, 240);
    // 120 steps, the memory encoded and decoded as JSON, then 120 more from a fresh preparation.
    let mut memory = initial;
    let first = run(p, &mut memory, 1, 120);
    let json = serde_json::to_string(&memory).expect("the memory encodes");
    drop(memory);
    let mut resumed: StripAerodynamicsState = serde_json::from_str(&json).expect("the memory decodes");
    let fresh = prepare(d, h.a.wing_area, h.a.prop_diameter).expect("the profile prepares");
    let rest = run(&fresh, &mut resumed, 121, 240);
    let mut f = Vec::new();
    for (k, (a, b)) in whole.iter().zip(first.iter().chain(&rest)).enumerate() {
        if a.0 != b.0 {
            f.push(format!("step {}: the outputs differ", k + 1));
        }
        if a.1 != b.1 {
            f.push(format!("step {}: the memories differ", k + 1));
        }
    }
    assert_eq!(whole.len(), 240);
    let last = &whole[239].1;
    println!(
        "item 4: 240 steps; the last memory's first tail and fin values {:e}, {:e}; {} failures",
        f64::from_bits(last[0]),
        f64::from_bits(last[p.systems[TAIL].len()]),
        f.len()
    );
    report(&f);
}

// Item 5. One way.
#[test]
fn gate_5_item_5_the_targets_don_t_depend_on_the_memory() {
    item_5_on(&the_harness());
}

pub(super) fn item_5_on(h: &super::flight::Harness) {
    let p = &h.p;
    let settings = Settings::bounded();
    let mut f = Vec::new();
    for ground in [None, Some(ground_at(p, 0.2 * p.reference.span, 0.0))] {
        let input = Input { ground, ..state(p, 6.0, 3.0, 0.1, 1600.0) };
        let t = targets(p, &settings, &input, &mut Scratch::new(p));
        let mut s = Scratch::new(p);
        let mut seen = Vec::new();
        for m in [filled(p, 0.0, 0.0), filled(p, 3.0, -2.0)] {
            evaluate_with(p, &settings, &input, Downwash::Lagged(&m), &mut s);
            let reported = Targets {
                tail: s.tail_wake.clone(),
                fin: s.fin_wake.clone(),
                tail_tau: s.tail_tau.clone(),
                fin_tau: s.fin_tau.clone(),
            };
            seen.push(target_bits(&reported));
            // targets() itself, after an evaluation under this memory in the same scratch.
            seen.push(target_bits(&targets(p, &settings, &input, &mut s)));
        }
        if seen.iter().any(|b| *b != target_bits(&t)) {
            f.push(format!("the targets differ under two memories ({ground:?})"));
        }
    }
    report(&f);
}

// Item 6. Step 2 unchanged.
#[test]
fn gate_5_item_6_lagged_at_the_targets_is_instant() {
    item_6_on(&the_harness());
}

pub(super) fn item_6_on(h: &super::flight::Harness) {
    let p = &h.p;
    let free: Vec<Case> = gate_4().into_iter().filter(|c| c.height.is_none()).collect();
    assert_eq!(free.len(), 87);
    let mut f = Vec::new();
    let mut count = 0;
    for (name, settings) in [("B", Settings::bounded()), ("D at ω 0.2", Settings::damped(0.2))] {
        let mut s = Scratch::new(p);
        for height in [None, Some(0.2), Some(0.5)] {
            for case in &free {
                let input = case_input(p, &Case { height, ..case.clone() });
                assert_eq!(input.thrust_n, 0.0);
                let m = as_memory(&targets(p, &settings, &input, &mut s));
                let instant = evaluate_with(p, &settings, &input, Downwash::Instant, &mut s);
                let a = force_moment_records(&instant, &s);
                let lagged = evaluate_with(p, &settings, &input, Downwash::Lagged(&m), &mut s);
                if force_moment_records(&lagged, &s) != a {
                    f.push(format!("{name}: {} at h/b {height:?}: Lagged isn't Instant", case.name));
                }
                count += 1;
            }
        }
    }
    println!("item 6: {count} comparisons, {} failures", f.len());
    report(&f);
}

// Item 7. checked_memory.
#[test]
fn gate_5_item_7_checked_memory_refuses_and_accepts() {
    let (d, p) = the_profile();
    let count = |kind| d.surfaces.iter().filter(|s| s.kind == kind).map(|s| s.strips as usize).sum::<usize>();
    assert_eq!((count(LiftingSurfaceKind::HorizontalTail), count(LiftingSurfaceKind::Fin)), (16, 8));
    let zeros = filled(&p, 0.0, 0.0);
    assert_eq!(memory_bits(&zeros).len(), 24);
    assert!(checked_memory(&d, &zeros).is_ok(), "the profile's 24 zeros");
    let mut refusals: Vec<(String, StripAerodynamicsState)> = Vec::new();
    for n in [15, 17] {
        refusals.push((
            format!("a tail of {n}"),
            StripAerodynamicsState { tail_downwash_mps: vec![0.0; n], ..zeros.clone() },
        ));
    }
    for n in [7, 9] {
        refusals.push((
            format!("a fin of {n}"),
            StripAerodynamicsState { fin_sidewash_mps: vec![0.0; n], ..zeros.clone() },
        ));
    }
    // −∞ too (Antigravity's review of 07d11e08, bus 66dfba85, non-blocking).
    for (what, x) in
        [("a NaN", f64::NAN), ("an infinity", f64::INFINITY), ("a negative infinity", f64::NEG_INFINITY)]
    {
        let mut m = zeros.clone();
        m.tail_downwash_mps[5] = x;
        refusals.push((format!("{what} in the tail"), m));
        let mut m = zeros.clone();
        m.fin_sidewash_mps[3] = x;
        refusals.push((format!("{what} in the fin"), m));
    }
    let accepted: Vec<&str> =
        refusals.iter().filter(|(_, m)| checked_memory(&d, m).is_ok()).map(|(w, _)| w.as_str()).collect();
    assert!(accepted.is_empty(), "accepted: {accepted:?}");
}
