//! Step 3a's validation of a strip definition (docs/design/m7-strip-step3a.md): step 1's item 3
//! refusal list, as Antigravity's review amends it, and step 3's fields' bounds. Step 7 widens Q1
//! and adds T1 (docs/design/m7-strip-step7.md). Dead in production until its admission.
//!
//! The second profile revision's four tables add C10, R8 and R9 (docs/design/
//! m7-strip-profile-revision-2.md).
//!
//! `checked_definition` is the plan's 43 checks and those four, one function each, called in the plan's order.
//! A later check relies on the earlier ones: the comparisons with `==` on finiteness, the strip
//! edges on the panels, E1 and N3 on everything.
use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI, SQRT_2};

use vfs_core::flight_model::{
    LiftingSurfaceDefinition, LiftingSurfaceKind, PanelDefinition, StripAerodynamicsDefinition, StripControl,
};
use vfs_core::math::DEG;
use vfs_core::types::AircraftDefinition;

use super::geometry::{Prepared, build, panel_span};
use crate::error::SimError;

type Checked = Result<(), SimError>;

/// Refuses with `message` if `refused`.
fn refuse(refused: bool, message: &'static str) -> Checked {
    if refused { Err(SimError::InvalidInput(message)) } else { Ok(()) }
}

/// Refuses a strip definition the evaluator can't take (the plan's checks, in its order).
pub(crate) fn checked_definition(a: &AircraftDefinition, d: &StripAerodynamicsDefinition) -> Checked {
    checked_prepared(a, d).map(drop)
}

/// [`checked_definition`], and what its last checks built: `prepare`'s own, since N3 refuses all that
/// `prepare` does beyond `build`. Of `a` the checks and `prepare` read the wing's area and the
/// propeller's diameter alone, which `kept` relies on.
pub(super) fn checked_prepared(
    a: &AircraftDefinition,
    d: &StripAerodynamicsDefinition,
) -> Result<Prepared, SimError> {
    a1_aircraft(a)?;
    f1_finite(d)?;
    s1_ids(d)?;
    s2_a_wing(d)?;
    s3_strip_counts(d)?;
    s4_mirror_names(d)?;
    s5_one_mirror_each(d)?;
    m1_pairs(d)?;
    p1_panels(d)?;
    p2_chords(d)?;
    p3_spans(d)?;
    p4_directions(d)?;
    p5_contiguous(d)?;
    p6_strip_edges(d)?;
    p7_polars_named(d)?;
    w1_wing_area(a, d)?;
    c1_placement(d)?;
    c2_once(d)?;
    c3_spans(d)?;
    c4_chord_fractions(d)?;
    c5_deflections(d)?;
    c6_angles(d)?;
    c7_trim_tables(d)?;
    c8_large_deflection(d)?;
    c9_cl_max_increment(d)?;
    q1_ids(d)?;
    q2_reynolds_numbers(d)?;
    q3_lengths(d)?;
    q4_ends(d)?;
    q5_increasing(d)?;
    q6_values(d)?;
    q7_ends_equal(d)?;
    c10_lift_limit_change(d)?; // It reads the polars, so it follows their checks.
    r1_drag_area(d)?;
    r2_wing_height(d)?;
    r3_half_width(d)?;
    r4_sideslip_factor(d)?;
    r5_warning_surface(d)?;
    r6_warning_station(d)?;
    r7_warning_margin(d)?;
    r8_body_in_a_sideslip(d)?;
    r9_fin_fade(d)?;
    n1_edge_band(a, d)?;
    n2_minimum_airspeed(d)?;
    t1_propeller(d)?;
    let built = build(d, a.wing_area, a.prop_diameter);
    e1_prepares(&built)?;
    n3_aft_of_the_wing(&built)?;
    built.map_err(|_| SimError::InvalidInput("strip aerodynamics"))
}

/// A surface's span S: its panels' spans summed in panel order, as `prepare` sums them.
fn span(s: &LiftingSurfaceDefinition) -> f64 {
    let mut total = 0.0;
    for p in &s.panels {
        total += panel_span(p);
    }
    total
}

/// A panel's spanwise step, (Δy, Δz) of its leading edges.
fn step(p: &PanelDefinition) -> [f64; 2] {
    [p.tip_leading_edge_m[1] - p.root_leading_edge_m[1], p.tip_leading_edge_m[2] - p.root_leading_edge_m[2]]
}

fn controls(
    d: &StripAerodynamicsDefinition,
) -> impl Iterator<Item = (&LiftingSurfaceDefinition, &vfs_core::flight_model::ControlSpanDefinition)> {
    d.surfaces.iter().flat_map(|s| s.controls.iter().map(move |c| (s, c)))
}

fn increasing(table: &[[f64; 2]]) -> bool {
    table.windows(2).all(|w| w[0][0] < w[1][0])
}

// The aircraft.

fn a1_aircraft(a: &AircraftDefinition) -> Checked {
    let positive = |x: f64| x.is_finite() && x > 0.0;
    refuse(
        !(positive(a.wing_area) && positive(a.prop_diameter)),
        "strip definition A1: the aircraft's wing area or propeller diameter isn't finite and positive",
    )
}

// Finiteness.

fn f1_finite(d: &StripAerodynamicsDefinition) -> Checked {
    let mut numbers: Vec<f64> = Vec::new();
    for s in &d.surfaces {
        for p in &s.panels {
            numbers.extend(p.root_leading_edge_m);
            numbers.extend(p.tip_leading_edge_m);
            numbers.extend([p.root_chord_m, p.tip_chord_m, p.root_incidence_rad, p.tip_incidence_rad]);
        }
        for c in &s.controls {
            numbers.extend([
                c.span_start_m,
                c.span_end_m,
                c.chord_fraction,
                c.deflection_per_command_rad,
                c.angle_per_command_rad,
            ]);
            numbers.extend(c.large_deflection.iter().flatten());
            numbers.extend(c.cl_max_increment.iter().flatten());
            numbers.extend(c.lift_limit_change.iter().flatten());
        }
    }
    numbers.push(d.body.drag_area_m2);
    numbers.extend(d.body.drag_point_m);
    numbers.push(d.body.wing_height_roll_per_rad);
    numbers.extend(d.body.side_force_per_rad.iter().chain(&d.body.yaw_per_rad).flatten());
    numbers.extend(d.body.side_force_point_m.iter().flatten());
    numbers.extend([d.interference.fuselage_half_width_m, d.interference.fin_sideslip_factor]);
    numbers.extend(d.interference.fin_sideslip_fade.iter().flatten());
    numbers.extend([d.stall_warning.span_station_m, d.stall_warning.margin_rad]);
    for p in &d.polars {
        numbers.push(p.reynolds_number);
        numbers.extend(p.alpha_rad.iter().chain(&p.cl).chain(&p.cd).chain(&p.cm_quarter_chord));
    }
    numbers.extend(d.propwash.hub_m);
    numbers.push(d.propwash.edge_band_m);
    numbers.push(d.lag.minimum_airspeed_mps);
    numbers.extend([d.propeller.thrust_factor, d.propeller.power_factor, d.propeller.standing_thrust_factor]);
    refuse(!numbers.iter().all(|x| x.is_finite()), "strip definition F1: a number isn't finite")
}

// Surfaces.

fn s1_ids(d: &StripAerodynamicsDefinition) -> Checked {
    let mut seen = BTreeSet::new();
    let bad = d.surfaces.iter().any(|s| s.id.is_empty() || !seen.insert(s.id.as_str()));
    refuse(bad, "strip definition S1: a surface id is empty or repeated")
}

fn s2_a_wing(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        !d.surfaces.iter().any(|s| s.kind == LiftingSurfaceKind::Wing),
        "strip definition S2: no surface is a wing",
    )
}

fn s3_strip_counts(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        d.surfaces.iter().any(|s| s.strips == 0 || s.strips > 64),
        "strip definition S3: a strip count is outside 1 to 64",
    )
}

fn surface<'a>(d: &'a StripAerodynamicsDefinition, id: &str) -> Option<&'a LiftingSurfaceDefinition> {
    d.surfaces.iter().find(|s| s.id == id)
}

fn s4_mirror_names(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = d.surfaces.iter().any(|s| match &s.mirror_of {
        None => false,
        Some(m) => *m == s.id || surface(d, m).is_none_or(|t| t.mirror_of.is_some()),
    });
    refuse(bad, "strip definition S4: a mirror names no surface, itself or a mirrored surface")
}

fn s5_one_mirror_each(d: &StripAerodynamicsDefinition) -> Checked {
    let mut named = BTreeSet::new();
    let bad = d.surfaces.iter().filter_map(|s| s.mirror_of.as_deref()).any(|m| !named.insert(m));
    refuse(bad, "strip definition S5: two surfaces mirror the same one")
}

// Mirroring.

/// Whether `s` is `t`'s mirror: section 4's list differs (y and the ailerons' deflection and
/// angle negated), and everything else is equal by f64 `==`.
fn mirrors(s: &LiftingSurfaceDefinition, t: &LiftingSurfaceDefinition) -> bool {
    let point = |a: [f64; 3], b: [f64; 3]| a[0] == b[0] && a[1] == -b[1] && a[2] == b[2];
    let panels = s.panels.len() == t.panels.len()
        && s.panels.iter().zip(&t.panels).all(|(p, q)| {
            point(p.root_leading_edge_m, q.root_leading_edge_m)
                && point(p.tip_leading_edge_m, q.tip_leading_edge_m)
                && p.root_chord_m == q.root_chord_m
                && p.tip_chord_m == q.tip_chord_m
                && p.root_incidence_rad == q.root_incidence_rad
                && p.tip_incidence_rad == q.tip_incidence_rad
                && p.polar == q.polar
        });
    let controls = s.controls.len() == t.controls.len()
        && s.controls.iter().zip(&t.controls).all(|(c, e)| {
            let sign = if c.control == StripControl::Aileron { -1.0 } else { 1.0 };
            c.control == e.control
                && c.span_start_m == e.span_start_m
                && c.span_end_m == e.span_end_m
                && c.chord_fraction == e.chord_fraction
                && c.deflection_per_command_rad == sign * e.deflection_per_command_rad
                && c.angle_per_command_rad == sign * e.angle_per_command_rad
                && c.large_deflection == e.large_deflection
                && c.cl_max_increment == e.cl_max_increment
                && c.lift_limit_change == e.lift_limit_change
        });
    s.kind == t.kind
        && s.reflected_at_root == t.reflected_at_root
        && s.strips == t.strips
        && panels
        && controls
}

fn m1_pairs(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = d
        .surfaces
        .iter()
        .any(|s| s.mirror_of.as_deref().and_then(|m| surface(d, m)).is_some_and(|t| !mirrors(s, t)));
    refuse(bad, "strip definition M1: a mirrored pair differs")
}

// Panels.

fn p1_panels(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(d.surfaces.iter().any(|s| s.panels.is_empty()), "strip definition P1: a surface has no panels")
}

fn panels(d: &StripAerodynamicsDefinition) -> impl Iterator<Item = &PanelDefinition> {
    d.surfaces.iter().flat_map(|s| &s.panels)
}

fn p2_chords(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        panels(d).any(|p| p.root_chord_m <= 0.0 || p.tip_chord_m <= 0.0),
        "strip definition P2: a chord isn't positive",
    )
}

fn p3_spans(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(panels(d).any(|p| panel_span(p) == 0.0), "strip definition P3: a panel has no span")
}

fn p4_directions(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = d.surfaces.iter().any(|s| {
        let first = step(&s.panels[0]);
        s.panels.iter().any(|p| {
            let q = step(p);
            first[0] * q[0] + first[1] * q[1] <= 0.0
        })
    });
    refuse(bad, "strip definition P4: a panel is reversed")
}

fn p5_contiguous(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = d.surfaces.iter().any(|s| {
        s.panels.windows(2).any(|w| {
            w[1].root_leading_edge_m != w[0].tip_leading_edge_m
                || w[1].root_chord_m != w[0].tip_chord_m
                || w[1].root_incidence_rad != w[0].tip_incidence_rad
        })
    });
    refuse(bad, "strip definition P5: panels aren't contiguous")
}

fn p6_strip_edges(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = d.surfaces.iter().any(|s| {
        let (total, n) = (span(s), s.strips as f64);
        let (mut reached, mut last) = (0.0, 0.0);
        for p in &s.panels[..s.panels.len() - 1] {
            reached += panel_span(p);
            let q = (reached * n) / total;
            let r = q.round();
            if (q - r).abs() > 1e-9 || r < 1.0 || r <= last || r > n - 1.0 {
                return true;
            }
            last = r;
        }
        false
    });
    refuse(bad, "strip definition P6: a panel break isn't on a strip edge")
}

fn p7_polars_named(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        panels(d).any(|p| !d.polars.iter().any(|q| q.id == p.polar)),
        "strip definition P7: a panel names no polar",
    )
}

// The wing's area.

fn w1_wing_area(a: &AircraftDefinition, d: &StripAerodynamicsDefinition) -> Checked {
    let area: f64 = d
        .surfaces
        .iter()
        .filter(|s| s.kind == LiftingSurfaceKind::Wing)
        .flat_map(|s| &s.panels)
        .map(|p| 0.5 * (p.root_chord_m + p.tip_chord_m) * step(p)[0].abs())
        .sum();
    refuse((area - a.wing_area).abs() > 1e-6, "strip definition W1: the wing's area isn't the aircraft's")
}

// Controls.

fn c1_placement(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = controls(d).any(|(s, c)| {
        let kind = match c.control {
            StripControl::Flaps | StripControl::Aileron => LiftingSurfaceKind::Wing,
            StripControl::Elevator | StripControl::Trim => LiftingSurfaceKind::HorizontalTail,
            StripControl::Rudder => LiftingSurfaceKind::Fin,
        };
        s.kind != kind
    });
    refuse(bad, "strip definition C1: a control is on the wrong kind of surface")
}

fn c2_once(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = d.surfaces.iter().any(|s| {
        s.controls.iter().enumerate().any(|(i, c)| s.controls[..i].iter().any(|e| e.control == c.control))
    });
    refuse(bad, "strip definition C2: a control appears twice on a surface")
}

fn c3_spans(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = controls(d).any(|(s, c)| {
        c.span_start_m < 0.0 || c.span_start_m >= c.span_end_m || c.span_end_m > span(s) * (1.0 + 1e-9)
    });
    refuse(bad, "strip definition C3: a control's span is outside its surface or empty")
}

fn c4_chord_fractions(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = controls(d).any(|(_, c)| {
        let f = c.chord_fraction;
        if c.control == StripControl::Trim { f != 0.0 } else { f <= 0.0 || f > 0.5 }
    });
    refuse(bad, "strip definition C4: a chord fraction is out of bounds")
}

fn c5_deflections(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = controls(d).any(|(_, c)| {
        let x = c.deflection_per_command_rad;
        x == 0.0 || x.abs() > FRAC_PI_2 || (c.control == StripControl::Flaps && x < 0.0)
    });
    refuse(bad, "strip definition C5: a deflection per command is out of bounds")
}

fn c6_angles(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = controls(d).any(|(_, c)| {
        let a = c.angle_per_command_rad;
        a == 0.0 || (a > 0.0) != (c.deflection_per_command_rad > 0.0)
    });
    refuse(bad, "strip definition C6: an angle per command is zero or of the deflection's other sign")
}

fn c7_trim_tables(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        controls(d).any(|(_, c)| c.control == StripControl::Trim && !c.large_deflection.is_empty()),
        "strip definition C7: a trim has a large-deflection table",
    )
}

fn c8_large_deflection(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = controls(d).filter(|(_, c)| c.control != StripControl::Trim).any(|(_, c)| {
        let t = &c.large_deflection;
        let reach = c.deflection_per_command_rad.abs();
        let low = if c.control == StripControl::Flaps { 0.0 } else { -reach };
        match (t.first(), t.last()) {
            (Some(first), Some(last)) => {
                !increasing(t)
                    || !t.iter().any(|p| p[0] == 0.0 && p[1] == 1.0)
                    || first[0] > low
                    || last[0] < reach
                    || t.iter().any(|p| p[1] <= 0.0 || p[1] > 1.0)
            }
            _ => true,
        }
    });
    refuse(bad, "strip definition C8: a large-deflection table is invalid")
}

fn c9_cl_max_increment(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = controls(d).any(|(_, c)| {
        let t = &c.cl_max_increment;
        if c.control != StripControl::Flaps {
            return !t.is_empty();
        }
        match (t.first(), t.last()) {
            (Some(first), Some(last)) => {
                !increasing(t)
                    || t.iter().any(|p| p[0] < 0.0 || p[1] < 0.0 || p[1] > 2.0)
                    || first[0] != 0.0
                    || first[1] != 0.0
                    || last[0] < c.deflection_per_command_rad
            }
            _ => true,
        }
    });
    refuse(bad, "strip definition C9: a cl_max increment table is invalid")
}

/// The second profile revision's: from (0, 0, 0) past the control's travel, never on the flaps or the
/// trim, and leaving every section of the surface some lift both ways.
fn c10_lift_limit_change(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = controls(d).any(|(s, c)| {
        let t = &c.lift_limit_change;
        let (Some(first), Some(last)) = (t.first(), t.last()) else { return false };
        let limit = s
            .panels
            .iter()
            .filter_map(|p| d.polars.iter().find(|q| q.id == p.polar))
            .map(|q| {
                let reach = |sign: f64| q.cl.iter().fold(f64::NEG_INFINITY, |m, x| m.max(sign * x));
                reach(1.0).min(reach(-1.0))
            })
            .fold(f64::INFINITY, f64::min);
        matches!(c.control, StripControl::Flaps | StripControl::Trim)
            || t.windows(2).any(|w| w[0][0] >= w[1][0])
            || *first != [0.0; 3]
            || last[0] < c.deflection_per_command_rad.abs()
            || t.iter().any(|p| !(0.0..=2.0).contains(&p[1]) || p[2] > 0.0 || -p[2] >= limit)
    });
    refuse(bad, "strip definition C10: a lift limit's change is invalid")
}

// Polars.

fn q1_ids(d: &StripAerodynamicsDefinition) -> Checked {
    let mut seen = BTreeSet::new();
    refuse(
        d.polars.iter().any(|p| p.id.is_empty() || !seen.insert(p.id.as_str())),
        "strip definition Q1: a polar id is empty or repeated",
    )
}

fn q2_reynolds_numbers(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        d.polars.iter().any(|p| p.reynolds_number <= 0.0),
        "strip definition Q2: a Reynolds number isn't positive",
    )
}

fn q3_lengths(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = d.polars.iter().any(|p| {
        let n = p.alpha_rad.len();
        !(2..=1024).contains(&n) || p.cl.len() != n || p.cd.len() != n || p.cm_quarter_chord.len() != n
    });
    refuse(bad, "strip definition Q3: a polar's length is out of bounds or its columns differ")
}

fn q4_ends(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = d.polars.iter().any(|p| {
        let (first, last) = (p.alpha_rad[0], p.alpha_rad[p.alpha_rad.len() - 1]);
        first.to_bits() != (-PI).to_bits() || last.to_bits() != PI.to_bits()
    });
    refuse(bad, "strip definition Q4: a polar doesn't run from -pi to pi")
}

fn q5_increasing(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        d.polars.iter().any(|p| p.alpha_rad.windows(2).any(|w| w[0] >= w[1])),
        "strip definition Q5: a polar's angles aren't strictly increasing",
    )
}

fn q6_values(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = d.polars.iter().any(|p| {
        p.cl.iter().any(|x| x.abs() > 2.5)
            || p.cd.iter().any(|x| *x <= 0.0 || *x > 2.1)
            || p.cm_quarter_chord.iter().any(|x| x.abs() > 0.75)
    });
    refuse(bad, "strip definition Q6: a polar value is out of bounds")
}

fn q7_ends_equal(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = d.polars.iter().any(|p| {
        let n = p.alpha_rad.len() - 1;
        p.cl[0] != p.cl[n] || p.cd[0] != p.cd[n] || p.cm_quarter_chord[0] != p.cm_quarter_chord[n]
    });
    refuse(bad, "strip definition Q7: a polar's ends differ")
}

// The rest.

fn r1_drag_area(d: &StripAerodynamicsDefinition) -> Checked {
    let x = d.body.drag_area_m2;
    refuse(!(0.0..=2.0).contains(&x), "strip definition R1: the body's drag area is out of bounds")
}

fn r2_wing_height(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        d.body.wing_height_roll_per_rad.abs() > 0.2,
        "strip definition R2: the wing-height term is out of bounds",
    )
}

fn r3_half_width(d: &StripAerodynamicsDefinition) -> Checked {
    let x = d.interference.fuselage_half_width_m;
    refuse(!(0.0..=2.0).contains(&x), "strip definition R3: the fuselage half-width is out of bounds")
}

fn r4_sideslip_factor(d: &StripAerodynamicsDefinition) -> Checked {
    let x = d.interference.fin_sideslip_factor;
    refuse(x <= 0.0 || x > 1.5, "strip definition R4: the fin's sideslip factor is out of bounds")
}

fn r5_warning_surface(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        surface(d, &d.stall_warning.surface).is_none_or(|s| s.kind != LiftingSurfaceKind::Wing),
        "strip definition R5: the warning's surface isn't a wing",
    )
}

fn r6_warning_station(d: &StripAerodynamicsDefinition) -> Checked {
    let x = d.stall_warning.span_station_m;
    let bad = surface(d, &d.stall_warning.surface).is_none_or(|s| x < 0.0 || x > span(s));
    refuse(bad, "strip definition R6: the warning's station is outside its surface")
}

fn r7_warning_margin(d: &StripAerodynamicsDefinition) -> Checked {
    let x = d.stall_warning.margin_rad;
    refuse(x <= 0.0 || x > 15.0 * DEG, "strip definition R7: the warning's margin is out of bounds")
}

/// A table by the body's angle, asin(w / |V|): increasing, within a quarter turn each way, its values
/// in `bounds`.
fn by_angle(table: &[[f64; 2]], bounds: std::ops::RangeInclusive<f64>) -> bool {
    increasing(table) && table.iter().all(|p| p[0].abs() <= FRAC_PI_2 && bounds.contains(&p[1]))
}

fn r8_body_in_a_sideslip(d: &StripAerodynamicsDefinition) -> Checked {
    let b = &d.body;
    refuse(
        !by_angle(&b.side_force_per_rad, 0.0..=2.0)
            || !by_angle(&b.yaw_per_rad, -0.5..=0.5)
            || b.side_force_per_rad.is_empty() != b.side_force_point_m.is_none(),
        "strip definition R8: the body's side force or yaw is invalid",
    )
}

fn r9_fin_fade(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        !by_angle(&d.interference.fin_sideslip_fade, 0.0..=1.5),
        "strip definition R9: the fin's sideslip fade is invalid",
    )
}

// Step 3's fields.

fn n1_edge_band(a: &AircraftDefinition, d: &StripAerodynamicsDefinition) -> Checked {
    let (band, radius) = (d.propwash.edge_band_m, 0.5 * a.prop_diameter);
    refuse(
        band <= 0.0 || band > radius / SQRT_2,
        "strip definition N1: the propwash's edge band is out of bounds",
    )
}

fn n2_minimum_airspeed(d: &StripAerodynamicsDefinition) -> Checked {
    refuse(
        d.lag.minimum_airspeed_mps <= 0.0,
        "strip definition N2: the lag's minimum airspeed isn't positive",
    )
}

// Step 7's fields.

fn t1_propeller(d: &StripAerodynamicsDefinition) -> Checked {
    let bad = |x: f64| !(0.5..=2.0).contains(&x);
    refuse(
        bad(d.propeller.thrust_factor)
            || bad(d.propeller.power_factor)
            || bad(d.propeller.standing_thrust_factor),
        "strip definition T1: a propeller factor is out of bounds",
    )
}

fn e1_prepares(built: &Result<Prepared, String>) -> Checked {
    refuse(built.is_err(), "strip definition E1: the evaluator can't prepare it")
}

/// E1 refuses a definition `build` can't take, so N3 checks the distances of one it built.
fn n3_aft_of_the_wing(built: &Result<Prepared, String>) -> Checked {
    let bad = built.as_ref().is_ok_and(|p| {
        p.lag
            .as_ref()
            .is_some_and(|l| l.tail_distance.iter().chain(&l.fin_distance).any(|x| x.is_nan() || *x <= 0.0))
    });
    refuse(bad, "strip definition N3: a tail or fin strip isn't aft of the wing")
}
