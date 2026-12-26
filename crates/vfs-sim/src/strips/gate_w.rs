//! Gate W, the propwash (m7-strip-step3.md, "Gate W"), with slice gates 3 and E extended to
//! thrust and memory. Written and committed before step 3's code, and run once.
//!
//! Items 1, 5 and 6 run B as proposed and D at ω 0.2; item 4 runs both at gate 3's three
//! counts; the rest is at the profile's own counts.
use sha2::{Digest, Sha256};
use vfs_core::flight_model::StripAerodynamicsState;
use vfs_core::math::{DEG, Vec3};

use super::cases::{COUNTS, Case, at_counts, dynamic_pressure, gate_4, input as case_input};
use super::checks::{Grid, coefficients, flight, ground_at};
use super::evaluate::{Commands, Downwash, Input, Scratch, Settings, evaluate_with, try_evaluate_with};
use super::fade::record_bits;
use super::flight::Harness;
use super::gate_h::the_harness;
use super::gate3::{Symmetry, mirrored};
use super::gate5::{all_bits, as_memory, near};
use super::geometry::{FIN, Prepared, Propwash, TAIL, prepare};
use super::lag::{targets, try_targets};
use super::legacy::Legacy;
use super::profile;
use super::propwash::{SAMPLES, increment, induced_velocity, share, slipstream_radius};
use crate::aircraft::trainer;

fn formulations() -> [(&'static str, Settings); 2] {
    [("B", Settings::bounded()), ("D at ω 0.2", Settings::damped(0.2))]
}

fn report(failures: &[String]) {
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}

/// Step 2's outputs on gate 4's 87 free-air cases at the profile's counts, B as proposed then
/// D at ω 0.2, every case's force, moment, warning, strip records and wake values as bits,
/// little-endian, into SHA-256. Computed on step 2's code at d8786cc, and the same on the commit
/// that adds these gates, whose `Instant` mode is step 2's code with the thrust unread.
///
/// Moved by the flaps' profile commit, whose cases include flaps 30° (m7-strip-flaps.md, section
/// 5). It was ae20f2bc…, which 07d11e08's tree still gives with the old profile; the new digest
/// is item 1's on 07d11e08 with the new profile file copied in, the same at both thrusts.
///
/// Moved again by the rudder's certified travel, which eight of the cases reach
/// (m7-control-travels.md). It was 0e62fcb6…, which 07d11e08 still gives with the approved
/// profile and cases; the new digest is 07d11e08's with the new profile and `cases.rs` copied in.
///
/// Moved again by the profile's revision (m7-strip-profile-revision.md). It was 51b8b93f…, which
/// 07d11e08 still gives with that travel's profile and `cases.rs`; the new digest is the same
/// tree's with the revised profile (c053377b… with the revision's part A alone).
///
/// Moved again by the second revision's four tables (m7-strip-profile-revision-2.md), which step 2's
/// tree can't read. It was 0f0a8530…, which this tree still gives with the four left out (its gate R1,
/// revision2.rs); the new digest is this tree's with them.
const STEP_2_SHA256: &str = "8882c178b000d84d0819156ca5d8add1fccb3f65709e4a695fb193006d4f509e";

// Item 1. Zero thrust is step 2.
#[test]
fn gate_w_item_1_zero_thrust_is_step_2() {
    let (digests, mut f) = item_1_on(&the_harness());
    for (thrust, digest) in digests {
        if digest != STEP_2_SHA256 {
            f.push(format!("thrust {thrust}: the outputs' digest {digest} isn't step 2's {STEP_2_SHA256}"));
        }
    }
    report(&f);
}

/// Each thrust with its outputs' digest, and every case where a Δu isn't 0.0.
pub(super) fn item_1_on(h: &Harness) -> (Vec<(f64, String)>, Vec<String>) {
    let p = &h.p;
    let mut digests = Vec::new();
    let free: Vec<Case> = gate_4().into_iter().filter(|c| c.height.is_none()).collect();
    assert_eq!(free.len(), 87);
    let mut f = Vec::new();
    for thrust in [0.0, -500.0] {
        let mut hash = Sha256::new();
        for (name, settings) in formulations() {
            let mut s = Scratch::new(p);
            for case in &free {
                let input = Input { thrust_n: thrust, ..case_input(p, case) };
                let out = evaluate_with(p, &settings, &input, Downwash::Instant, &mut s);
                if s.increment.iter().flatten().any(|&du| du.to_bits() != 0.0f64.to_bits()) {
                    f.push(format!("{name}, thrust {thrust}: {}: a Δu isn't 0.0", case.name));
                }
                let bits = record_bits(&out, &s)
                    .into_iter()
                    .chain(s.tail_wake.iter().chain(&s.fin_wake).map(|x| x.to_bits()));
                for b in bits {
                    hash.update(b.to_le_bytes());
                }
            }
        }
        let digest = format!("{:x}", hash.finalize());
        println!("item 1, thrust {thrust}: {digest}");
        digests.push((thrust, digest));
    }
    (digests, f)
}

// Item 2. Momentum theory.
#[test]
fn gate_w_item_2_momentum_theory() {
    let (density, radius) = (1.225, 0.5 * trainer().prop_diameter);
    let area = std::f64::consts::PI * radius * radius;
    let mut f = Vec::new();
    for thrust in [200.0, 800.0, 1600.0] {
        for forward in [0.0, 20.0, 40.0] {
            let vi = induced_velocity(thrust, forward, density, radius);
            let at = format!("T {thrust}, V₀ {forward}");
            let t = 2.0 * density * area * vi * (forward + vi);
            if !near(t, thrust, 1e-12 * thrust) {
                f.push(format!("{at}: 2ρA v_i (V₀ + v_i) {t}"));
            }
            if increment(vi, radius, 0.0).to_bits() != vi.to_bits() {
                f.push(format!("{at}: Δu(0) {} against v_i {vi}", increment(vi, radius, 0.0)));
            }
            let far = increment(vi, radius, 100.0 * radius);
            if !near(far, 2.0 * vi, 1e-4 * 2.0 * vi) {
                f.push(format!("{at}: Δu(100R) {far} against 2 v_i {}", 2.0 * vi));
            }
            let flux = (forward + vi) * radius * radius;
            for xi in [0.5, 2.0, 6.4] {
                let (du, rs) = (increment(vi, radius, xi), slipstream_radius(vi, forward, radius, xi));
                let got = (forward + du) * rs * rs;
                if !near(got, flux, 1e-12 * flux) {
                    f.push(format!("{at}, ξ {xi}: flux {got} against {flux}"));
                }
            }
            println!(
                "item 2, {at}: v_i {vi:.6}, Δu(2) {:.6}, R_s(2) {:.6}",
                increment(vi, radius, 2.0),
                slipstream_radius(vi, forward, radius, 2.0)
            );
        }
    }
    report(&f);
}

// Item 3. The share.
#[test]
fn gate_w_item_3_the_share() {
    let (d, _) = profile::strip_profile();
    let disk = Propwash {
        hub: d.propwash.hub_m,
        radius: 0.5 * trainer().prop_diameter,
        band: d.propwash.edge_band_m,
    };
    assert_eq!(SAMPLES, 8, "8 samples per strip");
    let (b, r_s) = (disk.band, 0.9);
    let [x, y, z] = [-4.0, disk.hub[1], disk.hub[2]];
    let mut f = Vec::new();
    // Wholly inside R_s − b/2 and wholly outside R_s + b/2, spanwise and upright.
    for (what, a, e, want) in [
        ("spanwise, inside", [x, y + 0.1, z], [x, y + 0.44, z], 1.0),
        ("upright, inside", [x, y, z - 0.6], [x, y, z - 0.79], 1.0),
        ("spanwise, outside", [x, y + 1.01, z], [x, y + 1.35, z], 0.0),
        ("upright, outside", [x, y + 0.3, z - 1.0], [x, y + 0.3, z - 1.5], 0.0),
    ] {
        let got = share(&disk, a, e, r_s);
        if got.to_bits() != f64::to_bits(want) {
            f.push(format!("{what}: share {got}, not {want}"));
        }
    }
    // Moved across the edge in 1 mm steps, from wholly inside to wholly outside.
    let limit = 1.5 * 0.001 / b + 1e-15;
    for (what, at) in [
        (
            "spanwise",
            Box::new(|t: f64| ([x, y + t, z], [x, y + t + 0.34, z])) as Box<dyn Fn(f64) -> (Vec3, Vec3)>,
        ),
        ("upright", Box::new(|t: f64| ([x, y, z + t], [x, y, z + t + 0.25]))),
    ] {
        let mut last = None;
        let mut steepest: f64 = 0.0;
        for k in 0..=1000 {
            let (a, e) = at(0.4 + k as f64 * 0.001);
            let s = share(&disk, a, e, r_s);
            if let Some(prev) = last {
                let change: f64 = s - prev;
                steepest = steepest.max(change.abs());
                if !near(change, 0.0, limit) {
                    f.push(format!("{what}: step {k} changes the share by {change}"));
                }
            }
            last = Some(s);
        }
        let ends = (share(&disk, at(0.4).0, at(0.4).1, r_s), last.unwrap());
        if ends != (1.0, 0.0) {
            f.push(format!("{what}: the sweep runs from {} to {}, not 1 to 0", ends.0, ends.1));
        }
        println!("item 3, {what}: the steepest 1 mm step {steepest:.3e}, the limit {limit:.3e}");
    }
    report(&f);
}

/// A memory mirrored (gate 3): the half-tails' strips exchanged, each with the strip at its
/// mirrored reference point, and the fin's sidewash negated.
pub(crate) fn mirrored_memory(p: &Prepared, m: &StripAerodynamicsState) -> StripAerodynamicsState {
    let tail = &p.systems[TAIL].strips;
    let pair = |i: usize| {
        let r = tail[i].reference;
        let found: Vec<usize> = (0..tail.len())
            .filter(|&j| {
                let q = tail[j].reference;
                (q[0] - r[0]).abs() <= 1e-12 && (q[1] + r[1]).abs() <= 1e-12 && (q[2] - r[2]).abs() <= 1e-12
            })
            .collect();
        assert_eq!(found.len(), 1, "tail strip {i}'s mirror");
        found[0]
    };
    assert!(p.systems[FIN].strips.iter().all(|s| s.reference[1] == 0.0), "the fin on y = 0");
    StripAerodynamicsState {
        tail_downwash_mps: (0..tail.len()).map(|i| m.tail_downwash_mps[pair(i)]).collect(),
        fin_sidewash_mps: m.fin_sidewash_mps.iter().map(|v| -v).collect(),
    }
}

/// A nearby state's: α 1° more.
fn nearby(p: &Prepared, case: &Case, thrust: f64) -> Input {
    Input { thrust_n: thrust, ..case_input(p, &Case { alpha_deg: case.alpha_deg + 1.0, ..case.clone() }) }
}

// Item 4. Symmetry with thrust.
#[test]
fn gate_w_item_4_symmetry_with_thrust() {
    item_4_on(&the_harness());
}

pub(super) fn item_4_on(h: &Harness) {
    let (d, a) = (&h.d, &h.a);
    let q = dynamic_pressure();
    let mut f = Vec::new();
    for (wing, tail, fin) in COUNTS {
        let p = prepare(&at_counts(d, wing, tail, fin), a.wing_area, a.prop_diameter).unwrap();
        let mut s = Scratch::new(&p);
        for (name, settings) in formulations() {
            let mut sym = Symmetry::default();
            for case in gate_4() {
                let input = Input { thrust_n: 800.0, ..case_input(&p, &case) };
                let m = as_memory(&targets(&p, &settings, &nearby(&p, &case, 800.0), &mut s));
                let c =
                    coefficients(&p, &evaluate_with(&p, &settings, &input, Downwash::Lagged(&m), &mut s), q);
                let rm = mirrored_memory(&p, &m);
                let r = evaluate_with(&p, &settings, &mirrored(&input), Downwash::Lagged(&rm), &mut s);
                sym.add(&case.name, c, coefficients(&p, &r, q));
            }
            let what = format!("{name} at {wing}, {tail}, {fin}, thrust 800 N, Lagged");
            println!(
                "item 4, {what}, {} cases: worst {}",
                sym.cases,
                sym.worst.iter().map(|w| format!("{w:.2e}")).collect::<Vec<_>>().join(", ")
            );
            f.extend(sym.failures(&what));
        }
    }
    report(&f);
}

// Item 5. Finiteness.
#[test]
fn gate_w_item_5_finiteness_with_thrust() {
    item_5_on(&the_harness());
}

pub(super) fn item_5_on(h: &Harness) {
    let p = &h.p;
    let full = Legacy::new().static_thrust_of(h);
    let speeds: [f64; 10] = [-20.0, -10.0, -5.0, 0.0, 5.0, 10.0, 20.0, 40.0, 60.0, 80.0];
    let rates = Grid::gate().rates;
    let mut f = Vec::new();
    let mut count = 0;
    for (name, settings) in formulations() {
        let mut s = Scratch::new(p);
        for fraction in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let thrust = fraction * full;
            for u in speeds {
                for hat in &rates {
                    // V₀ from −20 to 80 m/s along the body x-axis; Ω = Ω̂ 2 max(|u|, 5) / b.
                    let scale = 2.0 * f64::max(u.abs(), 5.0) / p.reference.span;
                    let input = Input {
                        velocity: [u, 0.0, 0.0],
                        rates: hat.map(|r| r * scale),
                        thrust_n: thrust,
                        ..flight(p, 0.0, 0.0, 1.0, 0.0, Commands::default())
                    };
                    let at = format!("{name}: thrust {thrust:.1}, u {u}, Ω̂ {hat:?}");
                    let t = match try_targets(p, &settings, &input, &mut s) {
                        Ok(t) => t,
                        Err(e) => {
                            f.push(format!("{at}: the targets failed closed: {e}"));
                            continue;
                        }
                    };
                    let target_values = t.tail.iter().chain(&t.fin).chain(&t.tail_tau).chain(&t.fin_tau);
                    if target_values.clone().any(|x| !x.is_finite()) {
                        f.push(format!("{at}: a target or τ isn't finite"));
                    }
                    let m = as_memory(&t);
                    for downwash in [Downwash::Instant, Downwash::Lagged(&m)] {
                        match try_evaluate_with(p, &settings, &input, downwash, &mut s) {
                            Ok(out) => {
                                let solves = out.solves.iter().flat_map(|r| [r.residual, r.residual_half]);
                                let all = all_bits(&out, &s).into_iter().map(f64::from_bits).chain(solves);
                                if all.clone().any(|x| !x.is_finite()) {
                                    f.push(format!("{at}, {downwash:?}: not finite"));
                                }
                            }
                            Err(e) => f.push(format!("{at}, {downwash:?}: failed closed: {e}")),
                        }
                        count += 1;
                    }
                }
            }
        }
    }
    println!("item 5: static thrust {full:.3} N, {count} evaluations, {} failures", f.len());
    f.truncate(40);
    report(&f);
}

// Item 6. Determinism, with thrust and memory.
#[test]
fn gate_w_item_6_determinism_with_thrust_and_memory() {
    item_6_on(&the_harness());
}

pub(super) fn item_6_on(h: &Harness) {
    let (d, p, a) = (&h.d, &h.p, &h.a);
    let mut f = Vec::new();
    for (name, settings) in formulations() {
        let mut input = flight(
            p,
            12.0 * DEG,
            7.0 * DEG,
            33.0,
            0.15,
            Commands { elevator: 0.3, aileron: -0.4, rudder: 0.6, trim: 0.2, flaps: 0.5 },
        );
        input.ground = Some(ground_at(p, 0.4 * p.reference.span, 10.0 * DEG));
        input.thrust_n = 800.0;
        let near = Input {
            velocity: [input.velocity[0], input.velocity[1] - 1.0, input.velocity[2] + 1.0],
            ..input
        };
        let mut s = Scratch::new(p);
        let m = as_memory(&targets(p, &settings, &near, &mut s));
        let once = |p: &Prepared, s: &mut Scratch| {
            let out = evaluate_with(p, &settings, &input, Downwash::Lagged(&m), s);
            all_bits(&out, s)
        };
        let first = once(p, &mut s);
        if once(p, &mut s) != first {
            f.push(format!("{name}: the same input twice gave different bits"));
        }
        for mut other in [
            flight(p, -30.0 * DEG, 0.0, 60.0, -0.3, Commands::default()),
            flight(p, 80.0 * DEG, 20.0 * DEG, 5.0, 0.4, Commands::default()),
        ] {
            other.thrust_n = 1600.0;
            evaluate_with(p, &settings, &other, Downwash::Lagged(&m), &mut s);
            targets(p, &settings, &other, &mut s);
        }
        if once(p, &mut s) != first {
            f.push(format!("{name}: other evaluations between changed the bits"));
        }
        let fresh = prepare(d, a.wing_area, a.prop_diameter).unwrap();
        let mut t = Scratch::new(&fresh);
        if once(&fresh, &mut t) != first {
            f.push(format!("{name}: a freshly prepared definition gave different bits"));
        }
    }
    report(&f);
}
