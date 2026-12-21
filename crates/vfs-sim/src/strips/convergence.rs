//! Slice gate 4, convergence (m7-strip-profile.md, "Gate 4"; m7-strip-step2.md, "Slice gate 4"
//! and its six amendments), written before it runs. It runs once the profile freezes:
//! [`gate_4`] on the trainer's profile, from the profile's commit.
//!
//! - The counts: 12, 16 and 32 per half, the half-tails and fin at 6, 8 and 16.
//! - The 93 cases of `cases::gate_4`, V 40 m/s at sea level, no propwash.
//! - Measured: the six coefficients and, for each, G at 32. Each strip's force (its section
//!   lift and drag) is split along its onset: the drag is its part along the onset, the lift the
//!   rest, and the section's pitching moment goes with the lift (amendment 1: the onset is the
//!   strip's without its own surface's induced velocity, the wing's wake included on the tail
//!   and fin, as the reference's `contributions` splits it). For each surface (two wing halves,
//!   two half-tails, the fin), its lift's contribution to a coefficient and its drag's are
//!   summed over its strips, and G is the sum of those sums' magnitudes. The wing-height
//!   increment and the body element are in C but not in G.
//! - A case is attached if at all three counts every strip's effective angle is inside its
//!   attached range, α_min to α_max + Δα (amendment 4). Otherwise it's past stall.
//! - Pass, attached, for B and for D at ω 0.2 (amendment 5): |C16 − C32| ≤ 0.025 G + 10⁻⁹ and
//!   |C16 − C32| ≤ |C12 − C32| + 0.002 G.
//! - Past stall, run and reported for both: |C16 − C32| ≤ 0.05 G + 10⁻⁹. It gates the chosen
//!   formulation once the choice is frozen, and runs again then.
//! - Reported (amendment 6): the largest share the dropped wake components would contribute to
//!   a tail or fin strip's |V_s|, over the cases: |d_s| / |V_s|, d_s the wing wake's components
//!   the evaluator drops (all but body z on the tail and body y on the fin) normal to the strip's
//!   span, and the change in |V_s| they would make, relative to it.
use vfs_core::flight_model::StripAerodynamicsDefinition;
use vfs_core::math::{Vec3, add, cross, dot, scale, sub};

use super::cases::{COUNTS, Case, at_counts, dynamic_pressure, gate_4 as cases, input};
use super::checks::coefficients;
use super::evaluate::{Scratch, Settings, evaluate, wake};
use super::gate3::NAMES;
use super::geometry::{FIN, Prepared, TAIL, WING, length, prepare};

/// One case at one count.
#[derive(Clone, Debug)]
pub(crate) struct Measured {
    pub(crate) c: [f64; 6],
    pub(crate) g: [f64; 6],
    pub(crate) attached: bool,
    /// |d_s| / |V_s| and the relative change in |V_s|, the largest over the tail's and fin's
    /// strips.
    pub(crate) dropped: [f64; 2],
}

/// A force and its moment about the datum as the six coefficients' shares.
fn shares(p: &Prepared, q: f64, force: Vec3, moment: Vec3) -> [f64; 6] {
    let r = &p.reference;
    let (qs, qsb, qsc) = (q * r.area, q * r.area * r.span, q * r.area * r.mac);
    [force[0] / qs, force[1] / qs, force[2] / qs, moment[0] / qsb, moment[1] / qsc, moment[2] / qsb]
}

fn span_normal(v: Vec3, axis: Vec3) -> Vec3 {
    sub(v, scale(axis, dot(v, axis)))
}

/// One case's measures at the prepared definition's count.
pub(crate) fn measure(p: &Prepared, settings: &Settings, case: &Case, scratch: &mut Scratch) -> Measured {
    let q = dynamic_pressure();
    let out = evaluate(p, settings, &input(p, case), scratch);
    let c = coefficients(p, &out, q);
    let mut g = [0.0; 6];
    for (k, range) in &p.surfaces {
        let (mut lift, mut drag) = ([0.0; 6], [0.0; 6]);
        for i in range.clone() {
            let strip = &p.systems[*k].strips[i];
            let r = &scratch.work[*k].records[i];
            let f = add(r.lift, r.drag);
            let speed = length(r.onset);
            let along =
                if speed > 0.0 { scale(r.onset, dot(f, r.onset) / (speed * speed)) } else { [0.0; 3] };
            let normal = sub(f, along);
            let l = shares(p, q, normal, add(cross(strip.reference, normal), r.moment));
            let d = shares(p, q, along, cross(strip.reference, along));
            for j in 0..6 {
                lift[j] += l[j];
                drag[j] += d[j];
            }
        }
        for j in 0..6 {
            g[j] += lift[j].abs() + drag[j].abs();
        }
    }
    let attached = (0..3).all(|k| {
        let w = &scratch.work[k];
        p.systems[k]
            .strips
            .iter()
            .enumerate()
            .all(|(i, s)| p.polars[s.polar].attached(w.records[i].alpha_e, w.terms[i].angle_shift))
    });
    let mut dropped: [f64; 2] = [0.0; 2];
    for (k, influence, kept) in [(TAIL, &scratch.wing_at_tail, 2), (FIN, &scratch.wing_at_fin, 1)] {
        for (i, s) in p.systems[k].strips.iter().enumerate() {
            let full = wake(influence, &scratch.work[WING].gamma, i);
            let mut d = full;
            d[kept] = 0.0;
            let (ds, vs) =
                (span_normal(d, s.span_axis), span_normal(scratch.work[k].records[i].onset, s.span_axis));
            let u = length(vs);
            if u > 0.0 {
                dropped[0] = dropped[0].max(length(ds) / u);
                dropped[1] = dropped[1].max((length(add(vs, ds)) - u).abs() / u);
            }
        }
    }
    Measured { c, g, attached, dropped }
}

/// The worst |ΔC| / G of each coefficient over some cases, and where.
#[derive(Clone, Debug, Default)]
struct Worst {
    ratio: [f64; 6],
    at: [String; 6],
}

impl Worst {
    fn add(&mut self, i: usize, ratio: f64, name: &str) {
        if ratio.is_nan() || ratio > self.ratio[i] {
            self.ratio[i] = if ratio.is_nan() { f64::INFINITY } else { ratio };
            self.at[i] = name.to_string();
        }
    }

    fn line(&self) -> String {
        (0..6)
            .map(|i| format!("{} {:.2}% ({})", NAMES[i], 100.0 * self.ratio[i], self.at[i]))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// The attached clause's two checks for one coefficient, as (|C16 − C32| over 2.5% of G, and
/// not within |C12 − C32| + 0.2% of G). A value that isn't finite fails each check it enters, as
/// it can't be bounded (Antigravity's hardening note, 13 December).
pub(crate) fn attached_fails(d16: f64, d12: f64, g: f64) -> [bool; 2] {
    [
        !d16.is_finite() || !g.is_finite() || d16 > 0.025 * g + 1e-9,
        !d16.is_finite() || !d12.is_finite() || !g.is_finite() || d16 > d12 + 0.002 * g,
    ]
}

/// The past-stall clause, reported: |C16 − C32| over 5% of G, or not finite.
pub(crate) fn stall_over(d16: f64, g: f64) -> bool {
    !d16.is_finite() || !g.is_finite() || d16 > 0.05 * g + 1e-9
}

/// Gate 4 on a definition and its wing area: the attached clause's failures, for B and for D at
/// ω 0.2; the past-stall clause and the dropped wake's share are printed, not failed.
pub(crate) fn gate_4(d: &StripAerodynamicsDefinition, wing_area: f64, prop_diameter: f64) -> Vec<String> {
    let cases = cases();
    let mut failures = Vec::new();
    for (name, settings) in [("B", Settings::bounded()), ("D at ω 0.2", Settings::damped(0.2))] {
        // measured[count][case]
        let mut measured: Vec<Vec<Measured>> = Vec::new();
        for (wing, tail, fin) in COUNTS {
            let p = prepare(&at_counts(d, wing, tail, fin), wing_area, prop_diameter).unwrap();
            let mut scratch = Scratch::new(&p);
            measured.push(cases.iter().map(|c| measure(&p, &settings, c, &mut scratch)).collect());
        }
        let (mut attached, mut stalled) = (0, 0);
        let (mut a16, mut a12, mut s16) = (Worst::default(), Worst::default(), Worst::default());
        let mut stalled_over = Vec::new();
        let mut dropped: [f64; 2] = [0.0; 2];
        for (j, case) in cases.iter().enumerate() {
            let (m12, m16, m32) = (&measured[0][j], &measured[1][j], &measured[2][j]);
            for m in [m12, m16, m32] {
                dropped[0] = dropped[0].max(m.dropped[0]);
                dropped[1] = dropped[1].max(m.dropped[1]);
            }
            let is_attached = m12.attached && m16.attached && m32.attached;
            if is_attached {
                attached += 1;
            } else {
                stalled += 1;
            }
            for (i, coefficient) in NAMES.iter().enumerate() {
                let g = m32.g[i];
                let (d16, d12) = ((m16.c[i] - m32.c[i]).abs(), (m12.c[i] - m32.c[i]).abs());
                if is_attached {
                    a16.add(i, d16 / g, &case.name);
                    a12.add(i, d12 / g, &case.name);
                    let [over, growing] = attached_fails(d16, d12, g);
                    if over {
                        failures.push(format!(
                            "{name}, attached, {}: {} |C16 − C32| {d16:.3e} over 0.025 G {:.3e}",
                            case.name,
                            coefficient,
                            0.025 * g
                        ));
                    }
                    if growing {
                        failures.push(format!(
                            "{name}, attached, {}: {} |C16 − C32| {d16:.3e} over |C12 − C32| {d12:.3e} + 0.002 G",
                            case.name, coefficient
                        ));
                    }
                } else {
                    s16.add(i, d16 / g, &case.name);
                    if stall_over(d16, g) {
                        stalled_over.push(format!(
                            "{}: {coefficient} {:.2}% of G",
                            case.name,
                            100.0 * d16 / g
                        ));
                    }
                }
            }
        }
        println!("gate 4, {name}: {attached} cases attached, {stalled} past stall");
        println!("  attached, 16 vs 32, worst in % of G: {}", a16.line());
        println!("  attached, 12 vs 32, worst in % of G: {}", a12.line());
        println!("  past stall, 16 vs 32, worst in % of G (reported): {}", s16.line());
        println!(
            "  past stall over 5% of G (reported, not gated): {}",
            if stalled_over.is_empty() { "none".into() } else { stalled_over.join("; ") }
        );
        println!(
            "  the dropped wake (amendment 6): |d_s| / |V_s| at most {:.3e}, |V_s| changed at most {:.3e}",
            dropped[0], dropped[1]
        );
    }
    failures
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strips::fixture::{PROP_DIAMETER_M, definition};
    use vfs_core::flight_model::LiftingSurfaceKind;

    /// A value that isn't finite, in any argument a clause takes, fails that clause.
    #[test]
    fn a_value_that_is_not_finite_fails_each_clause_it_enters() {
        // Finite and within bounds: both clauses and the past-stall report pass.
        assert_eq!(attached_fails(0.01, 0.02, 1.0), [false, false]);
        assert!(!stall_over(0.01, 1.0));
        // Finite and out of bounds: each fails on its own terms.
        assert_eq!(attached_fails(0.03, 0.05, 1.0), [true, false]);
        assert_eq!(attached_fails(0.02, 0.01, 1.0), [false, true]);
        assert!(stall_over(0.06, 1.0));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(attached_fails(bad, 0.02, 1.0), [true, true], "d16 {bad}");
            assert_eq!(attached_fails(0.01, bad, 1.0), [false, true], "d12 {bad}");
            assert_eq!(attached_fails(0.01, 0.02, bad), [true, true], "G {bad}");
            assert!(stall_over(bad, 1.0), "d16 {bad}");
            assert!(stall_over(0.01, bad), "G {bad}");
        }
    }

    /// The harness on the fixture with its half-tails meeting at the root: a code check, not
    /// gate 4. With the fixture's 0.1 m gap between them, each half's root vortex is more than 8
    /// strips resolve, and CZ and Cm converge at about 5% of G (α −4°, where the tail carries
    /// most of G). Closed, the worst is about 1.4%, as the reference found on the profile.
    #[test]
    fn the_harness_passes_the_fixture_with_its_tail_closed() {
        let (mut d, area) = definition(16, 8, 8);
        for s in &mut d.surfaces {
            if s.kind == LiftingSurfaceKind::HorizontalTail {
                for p in &mut s.panels {
                    p.root_leading_edge_m[1] = 0.0;
                }
            }
        }
        let p = prepare(&d, area, PROP_DIAMETER_M).unwrap();
        let mut scratch = Scratch::new(&p);
        for case in cases() {
            let m = measure(&p, &Settings::bounded(), &case, &mut scratch);
            assert!(m.c.iter().chain(&m.g).chain(&m.dropped).all(|x| x.is_finite()), "{}", case.name);
            assert!(m.g.iter().all(|&g| g > 0.0), "{}: G {:?}", case.name, m.g);
        }
        let f = gate_4(&d, area, PROP_DIAMETER_M);
        assert!(f.is_empty(), "{}", f.join("\n"));
    }
}
