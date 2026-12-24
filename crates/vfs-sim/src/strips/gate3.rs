//! Slice gate 3, symmetry (m7-strip-profile.md, "Gate 3"; m7-strip-step2.md, "Slice gate 3"),
//! written and committed before it runs. It runs once the profile freezes: [`gate_3`] on the
//! trainer's profile, from the profile's commit.
//!
//! - The mirror R s: velocity (u, v, w) to (u, −v, w); rates (p, q, r) to (−p, q, −r); the
//!   ailerons' deflections exchanged, which is the aileron command negated, since a mirrored
//!   half's ailerons carry the negated deflection per command; the rudder negated; the
//!   elevator, trim and flaps unchanged; the ground plane's normal mirrored in body axes (bank
//!   negated) and h unchanged.
//! - Expected: CX, CZ and Cm unchanged; CY, Cl and Cn negated, the coefficients about the datum
//!   in body axes.
//! - The cases: gate 4's 93 at 12, 16 and 32 per half, its ground-effect points included, for
//!   B and for D at ω 0.2. Every point of the diagnostic's grid joins them once the formulation
//!   is chosen.
//! - Pass: |C(R s) − R C(s)| ≤ 10⁻¹¹ for each of the six coefficients, at every case.
use vfs_core::flight_model::StripAerodynamicsDefinition;

use super::cases::{COUNTS, at_counts, dynamic_pressure, gate_4, input};
use super::checks::coefficients;
use super::evaluate::{Commands, Ground, Input, Scratch, Settings, evaluate};
use super::geometry::prepare;

/// Gate 3's bound on each coefficient.
pub(crate) const BOUND: f64 = 1e-11;

/// The coefficients' names, in `coefficients`'s order.
pub(crate) const NAMES: [&str; 6] = ["CX", "CY", "CZ", "Cl", "Cm", "Cn"];

/// R s.
pub(crate) fn mirrored(s: &Input) -> Input {
    let flip = |v: [f64; 3]| [v[0], -v[1], v[2]];
    Input {
        point: flip(s.point),
        velocity: flip(s.velocity),
        rates: [-s.rates[0], s.rates[1], -s.rates[2]],
        density: s.density,
        commands: Commands { aileron: -s.commands.aileron, rudder: -s.commands.rudder, ..s.commands },
        ground: s.ground.map(|g| Ground { normal: flip(g.normal), datum_height: g.datum_height }),
        thrust_n: s.thrust_n,
        gradient: None,
    }
}

/// R C: CY, Cl and Cn negated.
pub(crate) fn reflected(c: [f64; 6]) -> [f64; 6] {
    [c[0], -c[1], c[2], -c[3], c[4], -c[5]]
}

/// The worst |C(R s) − R C(s)| of each coefficient over some cases, and where.
#[derive(Clone, Debug, Default)]
pub(crate) struct Symmetry {
    pub(crate) worst: [f64; 6],
    pub(crate) at: [String; 6],
    pub(crate) cases: usize,
}

impl Symmetry {
    pub(crate) fn add(&mut self, name: &str, c: [f64; 6], mirror: [f64; 6]) {
        let r = reflected(c);
        for i in 0..6 {
            // A NaN fails, as it can't be bounded.
            let d = (mirror[i] - r[i]).abs();
            if d.is_nan() || d > self.worst[i] {
                self.worst[i] = if d.is_nan() { f64::INFINITY } else { d };
                self.at[i] = name.to_string();
            }
        }
        self.cases += 1;
    }

    pub(crate) fn failures(&self, what: &str) -> Vec<String> {
        (0..6)
            .filter(|&i| self.worst[i] > BOUND)
            .map(|i| format!("{what}: {} differs by {:.3e} at {}", NAMES[i], self.worst[i], self.at[i]))
            .collect()
    }
}

/// Gate 3 on a definition and its wing area: each count and formulation's worst differences,
/// printed, and every coefficient past the bound.
pub(crate) fn gate_3(d: &StripAerodynamicsDefinition, wing_area: f64, prop_diameter: f64) -> Vec<String> {
    let cases = gate_4();
    let q = dynamic_pressure();
    let mut failures = Vec::new();
    for (wing, tail, fin) in COUNTS {
        let p = prepare(&at_counts(d, wing, tail, fin), wing_area, prop_diameter).unwrap();
        let mut scratch = Scratch::new(&p);
        for (name, settings) in [("B", Settings::bounded()), ("D at ω 0.2", Settings::damped(0.2))] {
            let mut sym = Symmetry::default();
            for case in &cases {
                let s = input(&p, case);
                let c = coefficients(&p, &evaluate(&p, &settings, &s, &mut scratch), q);
                let m = coefficients(&p, &evaluate(&p, &settings, &mirrored(&s), &mut scratch), q);
                sym.add(&case.name, c, m);
            }
            let what = format!("{name} at {wing}, {tail}, {fin}");
            println!(
                "gate 3, {what}, {} cases: {}",
                sym.cases,
                (0..6).map(|i| format!("{} {:.2e}", NAMES[i], sym.worst[i])).collect::<Vec<_>>().join(", ")
            );
            failures.extend(sym.failures(&what));
        }
    }
    failures
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strips::fixture::{PROP_DIAMETER_M, definition};

    #[test]
    fn the_mirror_is_its_own_inverse_and_reflects_the_coefficients() {
        let s = Input {
            point: [0.1, 0.2, 0.3],
            velocity: [39.0, 3.0, 2.5],
            rates: [0.4, -0.2, 0.1],
            density: 1.2,
            commands: Commands { elevator: 0.3, aileron: -0.4, rudder: 0.6, trim: 0.2, flaps: 0.5 },
            ground: Some(Ground { normal: [0.07, -0.5, -0.86], datum_height: 3.0 }),
            thrust_n: 800.0,
            gradient: None,
        };
        let m = mirrored(&s);
        assert_eq!((m.velocity, m.rates, m.thrust_n), ([39.0, -3.0, 2.5], [-0.4, -0.2, -0.1], 800.0));
        assert_eq!((m.commands.aileron, m.commands.rudder, m.commands.elevator), (0.4, -0.6, 0.3));
        let g = m.ground.unwrap();
        assert_eq!((g.normal, g.datum_height), ([0.07, 0.5, -0.86], 3.0));
        let back = mirrored(&m);
        assert_eq!((back.velocity, back.rates, back.point), (s.velocity, s.rates, s.point));
        assert_eq!(reflected(reflected([1.0, 2.0, 3.0, 4.0, 5.0, 6.0])), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let mut sym = Symmetry::default();
        sym.add("NaN", [f64::NAN; 6], [0.0; 6]);
        assert_eq!(sym.failures("x").len(), 6, "a NaN can't pass");
    }

    /// A code check of the evaluator's symmetry on the fixture, not gate 3.
    #[test]
    fn the_fixture_is_symmetric_on_gate_4_s_cases() {
        let (d, area) = definition(16, 8, 8);
        let f = gate_3(&d, area, PROP_DIAMETER_M);
        assert!(f.is_empty(), "{}", f.join("\n"));
    }
}
