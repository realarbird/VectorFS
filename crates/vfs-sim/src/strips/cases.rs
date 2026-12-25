//! Gate 4's 93 cases (m7-strip-profile.md, "Gate 4"; m7-strip-step2.md, slice gate 4's
//! amendments 2 and 3), shared by gate 3, gate 4 and the cost, and the definition at gate 4's
//! counts.
//!
//! - V 40 m/s at sea-level standard density, no propwash, trim neutral but where stated.
//! - A control angle is the reference's: aileron x° is the command −x/20, elevator x° is −x/25,
//!   rudder x° is +x over its travel, flaps x° are x/30, and trim ±1 is the command ±1.
//! - The rudder's travel is the certified 16°10' since m7-control-travels.md. The eight cases at
//!   full pedal, ±25° until then, moved to it; the ones at ±10° are the same angles.
//! - Rates are body rates: p̂ = p b / 2V, q̂ = q c̄ / 2V, r̂ = r b / 2V.
//! - The ground cases fly a level path with the wings level: the plane's upward normal in body
//!   axes is (sin α, 0, −cos α), and h is the legacy wing point's height above it.
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::{LiftingSurfaceKind, StripAerodynamicsDefinition};
use vfs_core::math::{DEG, Vec3, dot};

use super::evaluate::{Commands, Ground, Input};
use super::geometry::Prepared;

/// Gate 4's speed, m/s.
pub(crate) const SPEED: f64 = 40.0;
/// The rudder's travel each way: 16°10' (m7-control-travels.md).
pub(crate) const RUDDER_TRAVEL_DEG: f64 = 16.0 + 10.0 / 60.0;
/// Sea-level standard density, kg/m³.
pub(crate) const DENSITY: f64 = 1.225;
/// The legacy wing point, body axes, m (amendment 3).
pub(crate) const LEGACY_WING_POINT: Vec3 = [0.12, 0.0, -0.75];
/// The wing's, half-tails' and fin's strip counts: gate 4's three.
pub(crate) const COUNTS: [(u32, u32, u32); 3] = [(12, 6, 6), (16, 8, 8), (32, 16, 16)];

/// One of gate 4's cases, in the note's own terms.
#[derive(Clone, Debug, Default)]
pub(crate) struct Case {
    pub(crate) name: String,
    pub(crate) alpha_deg: f64,
    pub(crate) beta_deg: f64,
    /// p̂, q̂ and r̂.
    pub(crate) rates: [f64; 3],
    pub(crate) aileron_deg: f64,
    pub(crate) elevator_deg: f64,
    pub(crate) rudder_deg: f64,
    pub(crate) flaps_deg: f64,
    pub(crate) trim: f64,
    /// h/b, for a ground-effect case.
    pub(crate) height: Option<f64>,
}

/// The case with its name in the note's terms.
pub(crate) fn named(mut c: Case) -> Case {
    let mut parts = vec![format!("α {}°", c.alpha_deg)];
    let mut add = |what: &str, v: f64, unit: &str| {
        if v != 0.0 {
            parts.push(format!("{what} {}{unit}", (v * 100.0).round() / 100.0));
        }
    };
    add("β", c.beta_deg, "°");
    add("p̂", c.rates[0], "");
    add("q̂", c.rates[1], "");
    add("r̂", c.rates[2], "");
    add("aileron", c.aileron_deg, "°");
    add("elevator", c.elevator_deg, "°");
    add("rudder", c.rudder_deg, "°");
    add("flaps", c.flaps_deg, "°");
    add("trim", c.trim, "");
    if let Some(h) = c.height {
        parts.push(format!("h/b {h}"));
    }
    c.name = parts.join(", ");
    c
}

/// The 93 cases, in the note's order.
pub(crate) fn gate_4() -> Vec<Case> {
    let at = |alpha_deg: f64, flaps_deg: f64| Case { alpha_deg, flaps_deg, ..Case::default() };
    let mut cases = Vec::new();
    // Base points.
    for (flaps, alphas) in [
        (0.0, &[-4.0, 0.0, 4.0, 8.0, 12.0][..]),
        (10.0, &[-4.0, 0.0, 4.0, 8.0][..]),
        (30.0, &[-4.0, 0.0, 4.0][..]),
    ] {
        for &alpha in alphas {
            cases.push(at(alpha, flaps));
        }
    }
    // One factor at a time about α 0, 4 and 8°, flaps 0.
    for alpha in [0.0, 4.0, 8.0] {
        let base = at(alpha, 0.0);
        for beta_deg in [5.0, -5.0, 10.0, -10.0] {
            cases.push(Case { beta_deg, ..base.clone() });
        }
        for (axis, hat) in [(0, 0.05), (1, 0.02), (2, 0.05)] {
            for sign in [1.0, -1.0] {
                let mut rates = [0.0; 3];
                rates[axis] = sign * hat;
                cases.push(Case { rates, ..base.clone() });
            }
        }
        for v in [10.0, -10.0, 20.0, -20.0] {
            cases.push(Case { aileron_deg: v, ..base.clone() });
        }
        for v in [10.0, -10.0, 25.0, -25.0] {
            cases.push(Case { elevator_deg: v, ..base.clone() });
        }
        for v in [10.0, -10.0, RUDDER_TRAVEL_DEG, -RUDDER_TRAVEL_DEG] {
            cases.push(Case { rudder_deg: v, ..base.clone() });
        }
        for trim in [1.0, -1.0] {
            cases.push(Case { trim, ..base.clone() });
        }
    }
    // Combined.
    cases.push(Case { beta_deg: 10.0, aileron_deg: 20.0, rudder_deg: -RUDDER_TRAVEL_DEG, ..at(4.0, 0.0) });
    cases.push(Case { rates: [0.05, 0.0, 0.05], aileron_deg: -20.0, elevator_deg: -25.0, ..at(8.0, 0.0) });
    cases.push(Case { beta_deg: -10.0, rudder_deg: RUDDER_TRAVEL_DEG, ..at(0.0, 30.0) });
    // Ground effect.
    for (alpha, flaps) in [(4.0, 0.0), (0.0, 30.0)] {
        for h in [0.1, 0.2, 0.5] {
            cases.push(Case { height: Some(h), ..at(alpha, flaps) });
        }
    }
    cases.into_iter().map(named).collect()
}

/// A case's commands, by amendment 2.
pub(crate) fn commands(c: &Case) -> Commands {
    Commands {
        aileron: -c.aileron_deg / 20.0,
        elevator: -c.elevator_deg / 25.0,
        rudder: c.rudder_deg / RUDDER_TRAVEL_DEG,
        flaps: c.flaps_deg / 30.0,
        trim: c.trim,
    }
}

/// A case's input: the datum's velocity through the air, its body rates, its commands and, in
/// ground effect, the plane under a level path with the wings level.
pub(crate) fn input(p: &Prepared, c: &Case) -> Input {
    let (alpha, beta) = (c.alpha_deg * DEG, c.beta_deg * DEG);
    let r = &p.reference;
    let velocity = [
        SPEED * fdlibm::cos(alpha) * fdlibm::cos(beta),
        SPEED * fdlibm::sin(beta),
        SPEED * fdlibm::sin(alpha) * fdlibm::cos(beta),
    ];
    let rates = [
        c.rates[0] * 2.0 * SPEED / r.span,
        c.rates[1] * 2.0 * SPEED / r.mac,
        c.rates[2] * 2.0 * SPEED / r.span,
    ];
    let ground = c.height.map(|h| {
        let normal = [fdlibm::sin(alpha), 0.0, -fdlibm::cos(alpha)];
        Ground { normal, datum_height: h * r.span - dot(normal, LEGACY_WING_POINT) }
    });
    Input {
        point: [0.0; 3],
        velocity,
        rates,
        density: DENSITY,
        commands: commands(c),
        ground,
        thrust_n: 0.0,
        gradient: None,
    }
}

/// The dynamic pressure of gate 4's flow, Pa.
pub(crate) fn dynamic_pressure() -> f64 {
    0.5 * DENSITY * SPEED * SPEED
}

/// The definition with the wing halves at `wing` strips, the half-tails at `tail` and the fin at
/// `fin`.
pub(crate) fn at_counts(
    d: &StripAerodynamicsDefinition,
    wing: u32,
    tail: u32,
    fin: u32,
) -> StripAerodynamicsDefinition {
    let mut d = d.clone();
    for s in &mut d.surfaces {
        s.strips = match s.kind {
            LiftingSurfaceKind::Wing => wing,
            LiftingSurfaceKind::HorizontalTail => tail,
            LiftingSurfaceKind::Fin => fin,
        };
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_4_s_grid_is_its_93_cases() {
        let cases = gate_4();
        assert_eq!(cases.len(), 93);
        assert_eq!(cases.iter().filter(|c| c.height.is_some()).count(), 6);
        // Every case is distinct.
        let mut names: Vec<&str> = cases.iter().map(|c| c.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 93);
        // The full commands at the ends of the grid's angles.
        let ends = commands(&Case {
            aileron_deg: 20.0,
            elevator_deg: -25.0,
            rudder_deg: RUDDER_TRAVEL_DEG,
            flaps_deg: 30.0,
            trim: -1.0,
            ..Case::default()
        });
        assert_eq!(
            (ends.aileron, ends.elevator, ends.rudder, ends.flaps, ends.trim),
            (-1.0, 1.0, 1.0, 1.0, -1.0)
        );
    }
}
