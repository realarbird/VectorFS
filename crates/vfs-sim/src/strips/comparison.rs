//! The legacy comparison (m7-strip-step2.md, "The legacy comparison"). Reported, not gated. The
//! profile commit binds it to the profile, and it runs once, for B and for D at ω 0.2, at the
//! profile's counts (16, 8 and 8). The setup is `legacy`'s.
//!
//! Readings, stated before any run:
//! - **The sweeps.** α from −6° to 20° every 1° at flaps 0, 10 and 30. β ±10° and each rate and
//!   control of gate 4's one-factor list about α 0, 4 and 8° at flaps 0, as that list is: p̂ and
//!   r̂ ±0.05, q̂ ±0.02 (p̂ = p b / 2V, q̂ = q c̄ / 2V with the legacy's b and c̄), the aileron at
//!   10° and 20°, the elevator and rudder at 10° and 25°, the trim at ±1, each of either sign.
//!   Both evaluators get the same commands, the legacy's: so 10° of aileron is the command 0.5,
//!   10° of elevator or rudder 0.4.
//! - **The derivatives** are central differences: CL_α and Cm_α from α ±1° about 0, per rad;
//!   the β derivatives from ±10°, per rad; the rate derivatives per unit hat. A control's power
//!   is per unit command from its 10° points, and at full command from ±1.
//! - CL is the force along (sin α, 0, −cos α) over q S, and CD the force against the velocity.
//!   CD at CL 0.3 is interpolated linearly along the flaps-0 sweep.
//! - **CL_max**: the sweep's largest, refined every 0.1° within 1° of it. Its angle is where
//!   that is.
//! - **The warning's onset**: the least α on a 0.01° grid from −6° to 20° where the warning is
//!   above 0 (the legacy's systems sound it at `stall > 0`); the speed is 1 g's at that α,
//!   √(2 m g / (ρ S CL)), with the dry mass and each evaluator's own CL.
//! - **Flaps 30 with and without the controls' Δcm**: Cm and CD at α 0, 4 and 8°. The legacy's
//!   flap drag, 0.03 × fraction², has no counterpart in the strips: the known gap.
//! - **The Cn_β margin** (25% of the legacy's) is checked at α 0, 4 and 8°.
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::StripAerodynamicsDefinition;
use vfs_core::math::{DEG, dot};

use super::cases::{DENSITY, SPEED, at_counts};
use super::evaluate::{Scratch, Settings};
use super::geometry::prepare;
use super::legacy::{Legacy, Point, Sample, strips};
use super::section::SectionSettings;

/// Standard gravity, m/s².
const G: f64 = 9.80665;
/// The Cn_β margin, a quarter of the legacy's (the lead's answer 6).
pub(crate) const CN_BETA_MARGIN: f64 = 0.25;

/// CL and CD at a point from its body coefficients.
pub(crate) fn wind(x: &Point, c: &[f64; 6]) -> (f64, f64) {
    let (a, b) = (x.alpha_deg * DEG, x.beta_deg * DEG);
    let force = [c[0], c[1], c[2]];
    let lift = [fdlibm::sin(a), 0.0, -fdlibm::cos(a)];
    let along = [fdlibm::cos(a) * fdlibm::cos(b), fdlibm::sin(b), fdlibm::sin(a) * fdlibm::cos(b)];
    (dot(force, lift), -dot(force, along))
}

/// Flaps 10° and 30° as the legacy's command.
fn flaps(deg: f64) -> f64 {
    deg / 30.0
}

/// One evaluator's reported values, in a fixed order with their names.
pub(crate) type Values = Vec<(String, f64)>;

/// An evaluator: a point's coefficients and warning.
pub(crate) type Evaluator<'a> = dyn FnMut(&Point) -> Sample + 'a;

/// Every reported value for one evaluator. `span` and `chord` turn the hats into rates;
/// `mass` and `area` give the 1 g speed.
pub(crate) fn values(e: &mut Evaluator, span: f64, chord: f64, mass: f64, area: f64) -> Values {
    let mut v: Values = Vec::new();
    let at =
        |alpha_deg: f64, flaps_deg: f64| Point { alpha_deg, flaps: flaps(flaps_deg), ..Point::default() };
    let rad = 1.0 / DEG;
    // The α sweeps.
    for flaps_deg in [0.0, 10.0, 30.0] {
        let sweep: Vec<(Point, Sample)> = (-6..=20)
            .map(|k| {
                let x = at(f64::from(k), flaps_deg);
                (x, e(&x))
            })
            .collect();
        let cl = |k: i32| wind(&sweep[(k + 6) as usize].0, &sweep[(k + 6) as usize].1.c).0;
        let cm = |k: i32| sweep[(k + 6) as usize].1.c[4];
        v.push((format!("CL at α 0, flaps {flaps_deg}"), cl(0)));
        v.push((format!("Cm at α 0, flaps {flaps_deg}"), cm(0)));
        if flaps_deg == 0.0 {
            v.push(("CL_α at α 0, per rad".into(), (cl(1) - cl(-1)) / 2.0 * rad));
            v.push(("Cm_α at α 0, per rad".into(), (cm(1) - cm(-1)) / 2.0 * rad));
            let lift_drag: Vec<(f64, f64)> = sweep.iter().map(|(x, s)| wind(x, &s.c)).collect();
            let cd = lift_drag
                .windows(2)
                .find(|w| (w[0].0 - 0.3) * (w[1].0 - 0.3) <= 0.0 && w[0].0 != w[1].0)
                .map_or(f64::NAN, |w| w[0].1 + (w[1].1 - w[0].1) * (0.3 - w[0].0) / (w[1].0 - w[0].0));
            v.push(("CD at CL 0.3, flaps 0".into(), cd));
        }
        // CL_max, refined.
        let k = (-6..=20).max_by(|&a, &b| cl(a).total_cmp(&cl(b))).unwrap();
        let (mut best, mut angle) = (f64::NEG_INFINITY, f64::NAN);
        for t in -10..=10 {
            let alpha = f64::from(k) + f64::from(t) / 10.0;
            if !(-6.0..=20.0).contains(&alpha) {
                continue;
            }
            let x = at(alpha, flaps_deg);
            let c = wind(&x, &e(&x).c).0;
            if c > best {
                (best, angle) = (c, alpha);
            }
        }
        v.push((format!("CL_max, flaps {flaps_deg}"), best));
        v.push((format!("CL_max's α, flaps {flaps_deg}, deg"), angle));
    }
    v.push((
        "ΔCL at α 0 for flaps 10".into(),
        lookup(&v, "CL at α 0, flaps 10") - lookup(&v, "CL at α 0, flaps 0"),
    ));
    v.push((
        "ΔCL at α 0 for flaps 30".into(),
        lookup(&v, "CL at α 0, flaps 30") - lookup(&v, "CL at α 0, flaps 0"),
    ));
    // The warning's onset.
    for flaps_deg in [0.0, 30.0] {
        let onset = (-600..=2000).map(|k| f64::from(k) / 100.0).find(|&a| e(&at(a, flaps_deg)).warning > 0.0);
        let (alpha, speed) = match onset {
            Some(a) => {
                let x = at(a, flaps_deg);
                let cl = wind(&x, &e(&x).c).0;
                (a, (2.0 * mass * G / (DENSITY * area * cl)).sqrt())
            }
            None => (f64::NAN, f64::NAN),
        };
        v.push((format!("warning onset α, flaps {flaps_deg}, deg"), alpha));
        v.push((format!("warning onset 1 g speed, flaps {flaps_deg}, m/s"), speed));
    }
    // One factor at a time about α 0, 4 and 8°.
    for alpha_deg in [0.0, 4.0, 8.0] {
        let base = at(alpha_deg, 0.0);
        let mut diff = |plus: Point, minus: Point, j: usize, per: f64| (e(&plus).c[j] - e(&minus).c[j]) / per;
        let beta = |b: f64| Point { beta_deg: b, ..base };
        let per_beta = 20.0 * DEG;
        for (name, j) in [("CY_β", 1), ("Cl_β", 3), ("Cn_β", 5)] {
            v.push((format!("{name} at α {alpha_deg}, per rad"), diff(beta(10.0), beta(-10.0), j, per_beta)));
        }
        let rate = |axis: usize, hat: f64| {
            let mut r = [0.0; 3];
            r[axis] = hat * 2.0 * SPEED / if axis == 1 { chord } else { span };
            Point { rates: r, ..base }
        };
        for (name, axis, hat, j) in [
            ("Cl_p", 0, 0.05, 3),
            ("Cn_p", 0, 0.05, 5),
            ("Cm_q", 1, 0.02, 4),
            ("Cl_r", 2, 0.05, 3),
            ("Cn_r", 2, 0.05, 5),
        ] {
            v.push((
                format!("{name} at α {alpha_deg}, per unit hat"),
                diff(rate(axis, hat), rate(axis, -hat), j, 2.0 * hat),
            ));
        }
        type Set = fn(Point, f64) -> Point;
        let controls: [(&str, Set, f64, usize); 5] = [
            ("aileron → Cl", |x, c| Point { aileron: c, ..x }, 0.5, 3),
            ("elevator → Cm", |x, c| Point { elevator: c, ..x }, 0.4, 4),
            ("rudder → Cn", |x, c| Point { rudder: c, ..x }, 0.4, 5),
            ("rudder → CY", |x, c| Point { rudder: c, ..x }, 0.4, 1),
            ("trim → Cm", |x, c| Point { trim: c, ..x }, 1.0, 4),
        ];
        for (name, set, small, j) in controls {
            if small != 1.0 {
                v.push((
                    format!("{name} at α {alpha_deg}, per command from 10°"),
                    diff(set(base, small), set(base, -small), j, 2.0 * small),
                ));
            }
            v.push((
                format!("{name} at α {alpha_deg}, per command at full"),
                diff(set(base, 1.0), set(base, -1.0), j, 2.0),
            ));
        }
    }
    // Flaps 30.
    for alpha_deg in [0.0, 4.0, 8.0] {
        let x = at(alpha_deg, 30.0);
        let s = e(&x);
        v.push((format!("Cm at α {alpha_deg}, flaps 30"), s.c[4]));
        v.push((format!("CD at α {alpha_deg}, flaps 30"), wind(&x, &s.c).1));
    }
    v
}

/// A value by name.
pub(crate) fn lookup(v: &Values, name: &str) -> f64 {
    v.iter().find(|(n, _)| n == name).map_or(f64::NAN, |(_, x)| *x)
}

/// The comparison's columns: the legacy, then B and D at ω 0.2, then each without the controls'
/// Δcm (its flaps-30 Cm alone is reported).
pub(crate) struct Comparison {
    pub(crate) columns: Vec<(&'static str, Values)>,
}

/// Runs the comparison on a definition at 16, 8 and 8.
pub(crate) fn compare(d: &StripAerodynamicsDefinition, wing_area: f64, prop_diameter: f64) -> Comparison {
    let legacy = Legacy::new();
    let (span, chord, mass) = (legacy.a.wing_span, legacy.a.chord, legacy.mass());
    let cg = legacy.cg();
    let p = prepare(&at_counts(d, 16, 8, 8), wing_area, prop_diameter).expect("the definition prepares");
    let mut columns =
        vec![("legacy", values(&mut |x: &Point| legacy.sample(x), span, chord, mass, legacy.a.wing_area))];
    let without =
        |s: Settings| Settings { section: SectionSettings { controls_moment: false, ..s.section }, ..s };
    for (name, settings) in [
        ("B", Settings::bounded()),
        ("D at ω 0.2", Settings::damped(0.2)),
        ("B without Δcm", without(Settings::bounded())),
        ("D at ω 0.2 without Δcm", without(Settings::damped(0.2))),
    ] {
        let mut scratch = Scratch::new(&p);
        let mut e = |x: &Point| strips(&p, &settings, &mut scratch, cg, x);
        columns.push((name, values(&mut e, span, chord, mass, wing_area)));
    }
    Comparison { columns }
}

impl Comparison {
    /// The table, and the Cn_β margin at each α.
    pub(crate) fn report(&self) -> Vec<String> {
        let mut out = Vec::new();
        let names: Vec<&str> = self.columns.iter().map(|(n, _)| *n).collect();
        out.push(format!("{:<52} {}", "", names.iter().map(|n| format!("{n:>24}")).collect::<String>()));
        for (i, (name, _)) in self.columns[0].1.iter().enumerate() {
            let without = name.contains("flaps 30") && name.starts_with("Cm at α");
            let row: String = self
                .columns
                .iter()
                .map(|(c, v)| {
                    if c.ends_with("without Δcm") && !without {
                        format!("{:>24}", "")
                    } else {
                        format!("{:>+24.6}", v[i].1)
                    }
                })
                .collect();
            out.push(format!("{name:<52} {row}"));
        }
        for alpha in [0.0, 4.0, 8.0] {
            let name = format!("Cn_β at α {alpha}, per rad");
            let l = lookup(&self.columns[0].1, &name);
            for (c, v) in &self.columns[1..3] {
                let s = lookup(v, &name);
                let off = (s - l).abs() / l.abs();
                out.push(format!(
                    "Cn_β margin at α {alpha}, {c}: strips {s:+.6}, legacy {l:+.6}, off by {:.1}% of the legacy's{}",
                    100.0 * off,
                    if off > CN_BETA_MARGIN { ": beyond the margin, so a sourced fuselage term is proposed before slice 4" } else { "" }
                ));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strips::fixture::{PROP_DIAMETER_M, definition};

    #[test]
    fn the_legacy_sits_at_sea_level_with_fuel_0_and_no_thrust() {
        let legacy = Legacy::new();
        let s = legacy.sample(&Point { alpha_deg: 4.0, ..Point::default() });
        assert!(s.c.iter().all(|c| c.is_finite()));
        let mass = crate::aerodynamics::mass_properties(&legacy.a, 0.0);
        assert_eq!(legacy.mass(), mass.mass);
        assert_eq!(legacy.cg(), mass.cg);
    }

    #[test]
    fn wind_axes_read_lift_and_drag() {
        let x = Point { alpha_deg: 30.0, ..Point::default() };
        let (a, s, c) = (30.0 * DEG, fdlibm::sin(30.0 * DEG), fdlibm::cos(30.0 * DEG));
        // A pure lift of 1 and a pure drag of 0.1, in body axes.
        let body = [s * 1.0 - c * 0.1, 0.0, -c * 1.0 - s * 0.1, 0.0, 0.0, 0.0];
        let (cl, cd) = wind(&x, &body);
        assert!((cl - 1.0).abs() < 1e-15 && (cd - 0.1).abs() < 1e-15, "{cl} {cd} at {a}");
    }

    /// A code check on the fixture: every value is computed and finite where it should be.
    #[test]
    fn the_comparison_runs_on_the_fixture() {
        let (d, area) = definition(16, 8, 8);
        let c = compare(&d, area, PROP_DIAMETER_M);
        assert_eq!(c.columns.len(), 5);
        let n = c.columns[0].1.len();
        assert!(c.columns.iter().all(|(_, v)| v.len() == n));
        for (name, v) in &c.columns[..3] {
            for (what, x) in v {
                assert!(x.is_finite() || what.contains("warning"), "{name}: {what} is {x}");
            }
        }
        println!("{}", c.report().join("\n"));
    }
}
