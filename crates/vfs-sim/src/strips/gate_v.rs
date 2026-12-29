//! Gate V, step 1's gate 5: `checked_definition`'s refusals (docs/design/m7-strip-step3a.md).
//! Written and committed before step 3a's code, and run once.
//!
//! Each test edits the trainer's frozen profile, or the aircraft, and asserts the exact
//! `SimError::InvalidInput` message of its own check for every case, so a refusal by another
//! check fails it. Edits to one of a mirrored pair go through `edit_pair`, which rebuilds the
//! mirror, so that only the mirror check (M1) sees a difference between a pair.
use std::f64::consts::{FRAC_PI_2, PI};

use vfs_core::flight_model::{
    LiftingSurfaceDefinition, LiftingSurfaceKind, PanelDefinition, SectionPolarDefinition,
    StripAerodynamicsDefinition, StripControl,
};
use vfs_core::math::{DEG, hypot};
use vfs_core::types::AircraftDefinition;

use super::flight::Harness;
use super::gate_h::the_harness;
use super::profile;
use super::tap;
use super::validation::checked_definition;
use crate::aircraft::trainer_m7_ground;
use crate::error::SimError;

// The surfaces' order in the profile.
const LEFT_WING: usize = 0;
const RIGHT_WING: usize = 1;
const LEFT_TAIL: usize = 2;
const RIGHT_TAIL: usize = 3;
const FIN: usize = 4;
// The polars' order.
const NACA_2412: usize = 0;
const NACA_0009: usize = 1;

fn the_profile() -> StripAerodynamicsDefinition {
    profile::strip_profile().0
}

/// The pair's mirror of a surface, by section 4's rules: the id and `mirror_of` given, every y
/// negated, and the ailerons' deflection and angle negated. Everything else is copied.
fn mirror(s: &LiftingSurfaceDefinition, id: &str, mirror_of: &str) -> LiftingSurfaceDefinition {
    let mut m = s.clone();
    m.id = id.into();
    m.mirror_of = Some(mirror_of.into());
    for p in &mut m.panels {
        p.root_leading_edge_m[1] = -p.root_leading_edge_m[1];
        p.tip_leading_edge_m[1] = -p.tip_leading_edge_m[1];
    }
    for c in &mut m.controls {
        if c.control == StripControl::Aileron {
            c.deflection_per_command_rad = -c.deflection_per_command_rad;
            c.angle_per_command_rad = -c.angle_per_command_rad;
        }
    }
    m
}

/// Edits the left surface of a pair (`LEFT_WING` or `LEFT_TAIL`) and rebuilds its mirror.
fn edit_pair(
    d: &mut StripAerodynamicsDefinition,
    left: usize,
    f: impl FnOnce(&mut LiftingSurfaceDefinition),
) {
    let right = left + 1;
    f(&mut d.surfaces[left]);
    let (id, left_id) = (d.surfaces[right].id.clone(), d.surfaces[left].id.clone());
    d.surfaces[right] = mirror(&d.surfaces[left], &id, &left_id);
}

/// A surface's span S: the sum of its panels' hypot(Δy, Δz).
fn span(s: &LiftingSurfaceDefinition) -> f64 {
    s.panels
        .iter()
        .map(|p| {
            hypot(&[
                p.tip_leading_edge_m[1] - p.root_leading_edge_m[1],
                p.tip_leading_edge_m[2] - p.root_leading_edge_m[2],
            ])
        })
        .sum()
}

/// The index of a control on a surface.
fn at(s: &LiftingSurfaceDefinition, control: StripControl) -> usize {
    s.controls.iter().position(|c| c.control == control).expect("the profile has the control")
}

type Edit = Box<dyn Fn(&mut AircraftDefinition, &mut StripAerodynamicsDefinition)>;

/// A case that edits the profile only.
fn case(label: &str, f: impl Fn(&mut StripAerodynamicsDefinition) + 'static) -> (String, Edit) {
    (label.into(), Box::new(move |_, d| f(d)))
}

/// A case that edits the aircraft only.
fn aircraft_case(label: &str, f: impl Fn(&mut AircraftDefinition) + 'static) -> (String, Edit) {
    (label.into(), Box::new(move |a, _| f(a)))
}

/// Every case must be refused with exactly `message`. Lists the cases that weren't.
fn refused(message: &'static str, cases: Vec<(String, Edit)>) {
    assert!(!cases.is_empty());
    let mut wrong = Vec::new();
    for (label, edit) in &cases {
        let (mut a, mut d) = (trainer_m7_ground(), the_profile());
        edit(&mut a, &mut d);
        match checked_definition(&a, &d) {
            Err(SimError::InvalidInput(m)) if m == message => {}
            other => wrong.push(format!("{label}: {other:?}")),
        }
    }
    assert!(wrong.is_empty(), "expected {message:?} for every case; these weren't:\n{}", wrong.join("\n"));
}

/// The point at distance `e` from `a` toward `b`.
fn toward(a: [f64; 3], b: [f64; 3], e: f64) -> [f64; 3] {
    let l = hypot(&[b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
    [a[0] + e * (b[0] - a[0]) / l, a[1] + e * (b[1] - a[1]) / l, a[2] + e * (b[2] - a[2]) / l]
}

/// Splits panel `k` of a surface in two at distance `e` from its root (or from its tip, if
/// `from_tip`), keeping the surface contiguous: the new joint takes the root's chord and
/// incidence on both sides.
fn split(s: &mut LiftingSurfaceDefinition, k: usize, e: f64, from_tip: bool) {
    let p = s.panels[k].clone();
    let joint = if from_tip {
        toward(p.tip_leading_edge_m, p.root_leading_edge_m, e)
    } else {
        toward(p.root_leading_edge_m, p.tip_leading_edge_m, e)
    };
    let (chord, incidence) =
        if from_tip { (p.tip_chord_m, p.tip_incidence_rad) } else { (p.root_chord_m, p.root_incidence_rad) };
    let inner = PanelDefinition {
        tip_leading_edge_m: joint,
        tip_chord_m: chord,
        tip_incidence_rad: incidence,
        ..p.clone()
    };
    let outer = PanelDefinition {
        root_leading_edge_m: joint,
        root_chord_m: chord,
        root_incidence_rad: incidence,
        ..p
    };
    s.panels.splice(k..=k, [inner, outer]);
}

// 1. The control.

#[test]
fn gate_v_1_the_profile_is_accepted() {
    item_1_on(&the_harness());
}

pub(super) fn item_1_on(h: &Harness) {
    let d = &h.d;
    tap::values(d.polars.iter().flat_map(|p| p.cl.iter().chain(&p.cd)));
    // The helper's own check: the profile's right surfaces are their left's mirrors, to the bit.
    assert_eq!(mirror(&d.surfaces[LEFT_WING], "right-wing", "left-wing"), d.surfaces[RIGHT_WING]);
    assert_eq!(mirror(&d.surfaces[LEFT_TAIL], "right-tail", "left-tail"), d.surfaces[RIGHT_TAIL]);
    // The ground trainer carries the harness's engine losses, which are its own at the estimates.
    let a = AircraftDefinition { engine_loss: h.a.engine_loss, ..trainer_m7_ground() };
    assert!(matches!(checked_definition(&a, d), Ok(())));
}

// 2. One refusal test per check.

#[test]
fn gate_v_a1_the_aircraft() {
    refused(
        "strip definition A1: the aircraft's wing area or propeller diameter isn't finite and positive",
        vec![
            aircraft_case("wing area 0", |a| a.wing_area = 0.0),
            aircraft_case("wing area -1", |a| a.wing_area = -1.0),
            aircraft_case("wing area NaN", |a| a.wing_area = f64::NAN),
            aircraft_case("propeller diameter 0", |a| a.prop_diameter = 0.0),
            aircraft_case("propeller diameter NaN", |a| a.prop_diameter = f64::NAN),
            aircraft_case("propeller diameter +inf", |a| a.prop_diameter = f64::INFINITY),
        ],
    );
}

#[test]
fn gate_v_f1_a_number_isnt_finite() {
    let n = f64::NAN;
    let flaps = |d: &mut StripAerodynamicsDefinition| at(&d.surfaces[LEFT_WING], StripControl::Flaps);
    refused(
        "strip definition F1: a number isn't finite",
        vec![
            case("root leading edge x", move |d| d.surfaces[LEFT_WING].panels[0].root_leading_edge_m[0] = n),
            case("root leading edge y", move |d| d.surfaces[LEFT_WING].panels[0].root_leading_edge_m[1] = n),
            case("root leading edge z", move |d| d.surfaces[LEFT_WING].panels[0].root_leading_edge_m[2] = n),
            case("tip leading edge x", move |d| d.surfaces[LEFT_WING].panels[0].tip_leading_edge_m[0] = n),
            case("tip leading edge y", move |d| d.surfaces[LEFT_WING].panels[0].tip_leading_edge_m[1] = n),
            case("tip leading edge z", move |d| d.surfaces[LEFT_WING].panels[0].tip_leading_edge_m[2] = n),
            case("root chord", move |d| d.surfaces[LEFT_WING].panels[0].root_chord_m = n),
            case("tip chord", move |d| d.surfaces[LEFT_WING].panels[0].tip_chord_m = n),
            case("root incidence", move |d| d.surfaces[LEFT_WING].panels[0].root_incidence_rad = n),
            case("tip incidence", move |d| d.surfaces[LEFT_WING].panels[0].tip_incidence_rad = n),
            case("fin root chord +inf", |d| d.surfaces[FIN].panels[0].root_chord_m = f64::INFINITY),
            case("fin root chord -inf", |d| d.surfaces[FIN].panels[0].root_chord_m = f64::NEG_INFINITY),
            case("span start", move |d| {
                let k = flaps(d);
                d.surfaces[LEFT_WING].controls[k].span_start_m = n;
            }),
            case("span end", move |d| {
                let k = flaps(d);
                d.surfaces[LEFT_WING].controls[k].span_end_m = n;
            }),
            case("chord fraction", move |d| {
                let k = flaps(d);
                d.surfaces[LEFT_WING].controls[k].chord_fraction = n;
            }),
            case("deflection per command", move |d| {
                let k = flaps(d);
                d.surfaces[LEFT_WING].controls[k].deflection_per_command_rad = n;
            }),
            case("angle per command", move |d| {
                let k = flaps(d);
                d.surfaces[LEFT_WING].controls[k].angle_per_command_rad = n;
            }),
            case("large-deflection deflection", move |d| {
                let k = flaps(d);
                d.surfaces[LEFT_WING].controls[k].large_deflection[0][0] = n;
            }),
            case("large-deflection factor", move |d| {
                let k = flaps(d);
                d.surfaces[LEFT_WING].controls[k].large_deflection[0][1] = n;
            }),
            case("cl_max increment deflection", move |d| {
                let k = flaps(d);
                d.surfaces[LEFT_WING].controls[k].cl_max_increment[1][0] = n;
            }),
            case("cl_max increment value", move |d| {
                let k = flaps(d);
                d.surfaces[LEFT_WING].controls[k].cl_max_increment[1][1] = n;
            }),
            case("lift limit's deflection", move |d| {
                d.surfaces[FIN].controls[0].lift_limit_change = vec![[0.0; 3], [n, 0.1, -0.1]];
            }),
            case("lift limit's change with the lift", move |d| {
                d.surfaces[FIN].controls[0].lift_limit_change = vec![[0.0; 3], [1.0, n, -0.1]];
            }),
            case("lift limit's change against it", move |d| {
                d.surfaces[FIN].controls[0].lift_limit_change = vec![[0.0; 3], [1.0, 0.1, n]];
            }),
            case("body side force's angle", move |d| d.body.side_force_per_rad = vec![[n, 0.3]]),
            case("body side force", move |d| d.body.side_force_per_rad = vec![[0.0, n]]),
            case("body side force's point", move |d| d.body.side_force_point_m = Some([0.0, 0.0, n])),
            case("body yaw's angle", move |d| d.body.yaw_per_rad = vec![[n, 0.0]]),
            case("body yaw", move |d| d.body.yaw_per_rad = vec![[0.0, n]]),
            case("fin fade's angle", move |d| d.interference.fin_sideslip_fade = vec![[n, 1.0]]),
            case("fin fade", move |d| d.interference.fin_sideslip_fade = vec![[0.0, n]]),
            case("body drag area", move |d| d.body.drag_area_m2 = n),
            case("body drag point x", move |d| d.body.drag_point_m[0] = n),
            case("body drag point y", move |d| d.body.drag_point_m[1] = n),
            case("body drag point z", move |d| d.body.drag_point_m[2] = n),
            case("body wing-height term", move |d| d.body.wing_height_roll_per_rad = n),
            case("fuselage half-width", move |d| d.interference.fuselage_half_width_m = n),
            case("fin sideslip factor", move |d| d.interference.fin_sideslip_factor = n),
            case("warning station", move |d| d.stall_warning.span_station_m = n),
            case("warning margin", move |d| d.stall_warning.margin_rad = n),
            case("Reynolds number", move |d| d.polars[NACA_2412].reynolds_number = n),
            case("polar alpha", move |d| d.polars[NACA_2412].alpha_rad[5] = n),
            case("polar cl", move |d| d.polars[NACA_2412].cl[5] = n),
            case("polar cd", move |d| d.polars[NACA_2412].cd[5] = n),
            case("polar cm", move |d| d.polars[NACA_2412].cm_quarter_chord[5] = n),
            case("propwash hub x", move |d| d.propwash.hub_m[0] = n),
            case("propwash hub y", move |d| d.propwash.hub_m[1] = n),
            case("propwash hub z", move |d| d.propwash.hub_m[2] = n),
            case("propwash edge band", move |d| d.propwash.edge_band_m = n),
            case("lag minimum airspeed", move |d| d.lag.minimum_airspeed_mps = n),
            case("propeller thrust", move |d| d.propeller.thrust_factor = n),
            case("propeller power", move |d| d.propeller.power_factor = n),
            case("propeller standing thrust", move |d| d.propeller.standing_thrust_factor = n),
        ],
    );
}

#[test]
fn gate_v_s1_surface_ids() {
    refused(
        "strip definition S1: a surface id is empty or repeated",
        vec![
            case("the fin's id empty", |d| d.surfaces[FIN].id = String::new()),
            case("the fin's id repeats the left wing's", |d| d.surfaces[FIN].id = "left-wing".into()),
        ],
    );
}

#[test]
fn gate_v_s2_no_wing() {
    refused(
        "strip definition S2: no surface is a wing",
        vec![
            case("both wings made half-tails", |d| {
                d.surfaces[LEFT_WING].kind = LiftingSurfaceKind::HorizontalTail;
                d.surfaces[RIGHT_WING].kind = LiftingSurfaceKind::HorizontalTail;
            }),
            case("both wings removed", |d| {
                d.surfaces.drain(LEFT_WING..=RIGHT_WING);
            }),
        ],
    );
}

#[test]
fn gate_v_s3_strip_counts() {
    refused(
        "strip definition S3: a strip count is outside 1 to 64",
        vec![
            case("the fin's 0", |d| d.surfaces[FIN].strips = 0),
            case("the fin's 65", |d| d.surfaces[FIN].strips = 65),
        ],
    );
}

#[test]
fn gate_v_s4_mirror_names() {
    refused(
        "strip definition S4: a mirror names no surface, itself or a mirrored surface",
        vec![
            case("no surface", |d| d.surfaces[RIGHT_TAIL].mirror_of = Some("nothing".into())),
            case("itself", |d| d.surfaces[FIN].mirror_of = Some("fin".into())),
            case("a chain", |d| d.surfaces[LEFT_TAIL].mirror_of = Some("right-wing".into())),
        ],
    );
}

#[test]
fn gate_v_s5_two_name_one() {
    refused(
        "strip definition S5: two surfaces mirror the same one",
        vec![case("the fin names the left wing too", |d| {
            d.surfaces[FIN].mirror_of = Some("left-wing".into())
        })],
    );
}

#[test]
fn gate_v_m1_a_pair_differs() {
    let aileron = |s: &LiftingSurfaceDefinition| at(s, StripControl::Aileron);
    let flaps = |s: &LiftingSurfaceDefinition| at(s, StripControl::Flaps);
    let elevator = |s: &LiftingSurfaceDefinition| at(s, StripControl::Elevator);
    let trim = |s: &LiftingSurfaceDefinition| at(s, StripControl::Trim);
    fn right_wing(d: &mut StripAerodynamicsDefinition) -> &mut LiftingSurfaceDefinition {
        &mut d.surfaces[RIGHT_WING]
    }
    refused(
        "strip definition M1: a mirrored pair differs",
        vec![
            // Each field group that must be equal.
            case("kind", move |d| right_wing(d).kind = LiftingSurfaceKind::HorizontalTail),
            case("reflected at root", |d| d.surfaces[RIGHT_TAIL].reflected_at_root = true),
            case("panel count", move |d| {
                right_wing(d).panels.pop();
            }),
            case("a panel's x", move |d| right_wing(d).panels[0].root_leading_edge_m[0] += 0.01),
            case("a panel's z", move |d| right_wing(d).panels[1].tip_leading_edge_m[2] += 0.01),
            case("a root chord", move |d| right_wing(d).panels[0].root_chord_m *= 1.01),
            case("a tip chord", move |d| right_wing(d).panels[1].tip_chord_m *= 1.01),
            case("a root incidence", move |d| right_wing(d).panels[0].root_incidence_rad += 0.001),
            case("a tip incidence", move |d| right_wing(d).panels[1].tip_incidence_rad += 0.001),
            case("a panel's polar", |d| d.surfaces[RIGHT_TAIL].panels[0].polar = "naca-2412".into()),
            case("strip count", |d| d.surfaces[RIGHT_TAIL].strips = 16),
            case("control count", move |d| {
                let k = aileron(right_wing(d));
                right_wing(d).controls.remove(k);
            }),
            case("control order", move |d| right_wing(d).controls.reverse()),
            case("a control's kind", move |d| {
                let k = trim(&d.surfaces[RIGHT_TAIL]);
                d.surfaces[RIGHT_TAIL].controls[k].control = StripControl::Rudder;
            }),
            case("a span start", move |d| {
                let k = flaps(right_wing(d));
                right_wing(d).controls[k].span_start_m += 0.01;
            }),
            case("a span end", move |d| {
                let k = flaps(right_wing(d));
                right_wing(d).controls[k].span_end_m -= 0.01;
            }),
            case("a chord fraction", move |d| {
                let k = aileron(right_wing(d));
                right_wing(d).controls[k].chord_fraction = 0.25;
            }),
            case("a large-deflection table", move |d| {
                let k = elevator(&d.surfaces[RIGHT_TAIL]);
                d.surfaces[RIGHT_TAIL].controls[k].large_deflection[0][0] -= DEG;
            }),
            case("a cl_max increment table", move |d| {
                let k = flaps(right_wing(d));
                right_wing(d).controls[k].cl_max_increment[1][1] += 0.01;
            }),
            case("a lift limit's change", move |d| {
                let k = aileron(right_wing(d));
                right_wing(d).controls[k].lift_limit_change = vec![[0.0; 3], [1.0, 0.1, -0.1]];
            }),
            case("the flaps' deflection", move |d| {
                let k = flaps(right_wing(d));
                right_wing(d).controls[k].deflection_per_command_rad -= DEG;
            }),
            case("the flaps' angle", move |d| {
                let k = flaps(right_wing(d));
                right_wing(d).controls[k].angle_per_command_rad *= 1.01;
            }),
            case("the elevator's deflection and angle negated", move |d| {
                let k = elevator(&d.surfaces[RIGHT_TAIL]);
                let c = &mut d.surfaces[RIGHT_TAIL].controls[k];
                c.deflection_per_command_rad = -c.deflection_per_command_rad;
                c.angle_per_command_rad = -c.angle_per_command_rad;
            }),
            // Each listed field left unnegated.
            case("panel 0's tip y", |d| {
                let y = d.surfaces[LEFT_WING].panels[0].tip_leading_edge_m[1];
                d.surfaces[RIGHT_WING].panels[0].tip_leading_edge_m[1] = y;
            }),
            case("panel 1's root y", |d| {
                let y = d.surfaces[LEFT_WING].panels[1].root_leading_edge_m[1];
                d.surfaces[RIGHT_WING].panels[1].root_leading_edge_m[1] = y;
            }),
            case("panel 1's tip y", |d| {
                let y = d.surfaces[LEFT_WING].panels[1].tip_leading_edge_m[1];
                d.surfaces[RIGHT_WING].panels[1].tip_leading_edge_m[1] = y;
            }),
            case("the half-tail's tip y", |d| {
                let y = d.surfaces[LEFT_TAIL].panels[0].tip_leading_edge_m[1];
                d.surfaces[RIGHT_TAIL].panels[0].tip_leading_edge_m[1] = y;
            }),
            case("the aileron's deflection", move |d| {
                let k = aileron(right_wing(d));
                let c = &mut right_wing(d).controls[k];
                c.deflection_per_command_rad = -c.deflection_per_command_rad;
            }),
            case("the aileron's angle", move |d| {
                let k = aileron(right_wing(d));
                let c = &mut right_wing(d).controls[k];
                c.angle_per_command_rad = -c.angle_per_command_rad;
            }),
        ],
    );
}

#[test]
fn gate_v_p1_no_panels() {
    refused(
        "strip definition P1: a surface has no panels",
        vec![
            case("the fin", |d| d.surfaces[FIN].panels.clear()),
            case("the half-tails", |d| edit_pair(d, LEFT_TAIL, |s| s.panels.clear())),
        ],
    );
}

#[test]
fn gate_v_p2_chords() {
    refused(
        "strip definition P2: a chord isn't positive",
        vec![
            case("the fin's root chord 0", |d| d.surfaces[FIN].panels[0].root_chord_m = 0.0),
            case("the fin's tip chord -0.5", |d| d.surfaces[FIN].panels[0].tip_chord_m = -0.5),
            case("the wings' tip chord 0", |d| edit_pair(d, LEFT_WING, |s| s.panels[1].tip_chord_m = 0.0)),
        ],
    );
}

#[test]
fn gate_v_p3_no_span() {
    refused(
        "strip definition P3: a panel has no span",
        vec![case("the fin's tip over its root in y and z", |d| {
            let p = &mut d.surfaces[FIN].panels[0];
            p.tip_leading_edge_m[1] = p.root_leading_edge_m[1];
            p.tip_leading_edge_m[2] = p.root_leading_edge_m[2];
        })],
    );
}

#[test]
fn gate_v_p4_reversed_panel() {
    refused(
        "strip definition P4: a panel is reversed",
        vec![case("the wings' outer panel turned back inboard", |d| {
            edit_pair(d, LEFT_WING, |s| {
                let p = &mut s.panels[1];
                for i in 1..3 {
                    p.tip_leading_edge_m[i] =
                        p.root_leading_edge_m[i] - 0.5 * (p.tip_leading_edge_m[i] - p.root_leading_edge_m[i]);
                }
            });
        })],
    );
}

#[test]
fn gate_v_p5_not_contiguous() {
    refused(
        "strip definition P5: panels aren't contiguous",
        vec![
            case("a leading edge", |d| {
                edit_pair(d, LEFT_WING, |s| s.panels[1].root_leading_edge_m[0] += 0.001)
            }),
            case("a chord", |d| edit_pair(d, LEFT_WING, |s| s.panels[1].root_chord_m *= 1.001)),
            case("an incidence", |d| edit_pair(d, LEFT_WING, |s| s.panels[1].root_incidence_rad += 0.001)),
        ],
    );
}

#[test]
fn gate_v_p6_strip_edges() {
    // A panel of 1e-10 m puts two breaks, or a break and an end, within 1e-9 strips of one
    // strip edge: on an edge by the tolerance, out of order by the rounding.
    let e = 1e-10;
    refused(
        "strip definition P6: a panel break isn't on a strip edge",
        vec![
            case("15 strips on the wings", |d| edit_pair(d, LEFT_WING, |s| s.strips = 15)),
            case("a break at the root", move |d| edit_pair(d, LEFT_WING, |s| split(s, 0, e, false))),
            case("two breaks on one edge", move |d| edit_pair(d, LEFT_WING, |s| split(s, 1, e, false))),
            case("a break at the tip", move |d| edit_pair(d, LEFT_WING, |s| split(s, 1, e, true))),
        ],
    );
}

#[test]
fn gate_v_p7_unknown_polar() {
    refused(
        "strip definition P7: a panel names no polar",
        vec![case("the fin's naca-0012", |d| d.surfaces[FIN].panels[0].polar = "naca-0012".into())],
    );
}

#[test]
fn gate_v_w1_the_wings_area() {
    refused(
        "strip definition W1: the wing's area isn't the aircraft's",
        vec![
            aircraft_case("the aircraft's wing area 1e-5 m² more", |a| a.wing_area += 1e-5),
            case("the wings' tip chord 1% more", |d| {
                edit_pair(d, LEFT_WING, |s| s.panels[1].tip_chord_m *= 1.01)
            }),
        ],
    );
}

#[test]
fn gate_v_c1_placement() {
    let set = |surface: usize, from: StripControl, to: StripControl| {
        move |d: &mut StripAerodynamicsDefinition| {
            let edit = |s: &mut LiftingSurfaceDefinition| {
                let k = at(s, from);
                s.controls[k].control = to;
            };
            match surface {
                LEFT_WING | LEFT_TAIL => edit_pair(d, surface, edit),
                _ => edit(&mut d.surfaces[surface]),
            }
        }
    };
    refused(
        "strip definition C1: a control is on the wrong kind of surface",
        vec![
            case("flaps on the fin", set(FIN, StripControl::Rudder, StripControl::Flaps)),
            case("an aileron on the half-tails", set(LEFT_TAIL, StripControl::Trim, StripControl::Aileron)),
            case("an elevator on the wings", set(LEFT_WING, StripControl::Aileron, StripControl::Elevator)),
            case("a trim on the fin", set(FIN, StripControl::Rudder, StripControl::Trim)),
            case("a rudder on the half-tails", set(LEFT_TAIL, StripControl::Trim, StripControl::Rudder)),
        ],
    );
}

#[test]
fn gate_v_c2_a_control_twice() {
    refused(
        "strip definition C2: a control appears twice on a surface",
        vec![
            case("the fin's rudder", |d| {
                let c = d.surfaces[FIN].controls[0].clone();
                d.surfaces[FIN].controls.push(c);
            }),
            case("the half-tails' elevator", |d| {
                edit_pair(d, LEFT_TAIL, |s| {
                    let c = s.controls[at(s, StripControl::Elevator)].clone();
                    s.controls.push(c);
                });
            }),
        ],
    );
}

#[test]
fn gate_v_c3_spans() {
    let rudder = |d: &mut StripAerodynamicsDefinition, f: &dyn Fn(f64, &mut f64, &mut f64)| {
        let s = span(&d.surfaces[FIN]);
        let c = &mut d.surfaces[FIN].controls[0];
        f(s, &mut c.span_start_m, &mut c.span_end_m);
    };
    refused(
        "strip definition C3: a control's span is outside its surface or empty",
        vec![
            case("a start below 0", move |d| rudder(d, &|_, a, _| *a = -0.01)),
            case("start equal to end", move |d| {
                rudder(d, &|_, a, b| {
                    *a = 0.5;
                    *b = 0.5;
                })
            }),
            case("start after end", move |d| {
                rudder(d, &|_, a, b| {
                    *a = 0.6;
                    *b = 0.5;
                })
            }),
            case("an end past the fin", move |d| rudder(d, &|s, _, b| *b = s * 1.001)),
            case("an end past the wing", |d| {
                edit_pair(d, LEFT_WING, |s| {
                    let (l, k) = (span(s), at(s, StripControl::Aileron));
                    s.controls[k].span_end_m = l * 1.001;
                });
            }),
        ],
    );
}

#[test]
fn gate_v_c4_chord_fractions() {
    let aileron = |f: f64| {
        move |d: &mut StripAerodynamicsDefinition| {
            edit_pair(d, LEFT_WING, |s| {
                let k = at(s, StripControl::Aileron);
                s.controls[k].chord_fraction = f;
            });
        }
    };
    refused(
        "strip definition C4: a chord fraction is out of bounds",
        vec![
            case("0", aileron(0.0)),
            case("-0.1", aileron(-0.1)),
            case("0.51", aileron(0.51)),
            case("a trim's 0.1", |d| {
                edit_pair(d, LEFT_TAIL, |s| {
                    let k = at(s, StripControl::Trim);
                    s.controls[k].chord_fraction = 0.1;
                });
            }),
        ],
    );
}

#[test]
fn gate_v_c5_deflections() {
    refused(
        "strip definition C5: a deflection per command is out of bounds",
        vec![
            case("the rudder's 0", |d| d.surfaces[FIN].controls[0].deflection_per_command_rad = 0.0),
            case("the rudder's past pi/2", |d| {
                d.surfaces[FIN].controls[0].deflection_per_command_rad = FRAC_PI_2 * 1.001;
            }),
            case("the rudder's past -pi/2", |d| {
                let c = &mut d.surfaces[FIN].controls[0];
                c.deflection_per_command_rad = -FRAC_PI_2 * 1.001;
                c.angle_per_command_rad = -c.angle_per_command_rad;
            }),
            case("negative flaps", |d| {
                edit_pair(d, LEFT_WING, |s| {
                    let k = at(s, StripControl::Flaps);
                    let c = &mut s.controls[k];
                    c.deflection_per_command_rad = -c.deflection_per_command_rad;
                    c.angle_per_command_rad = -c.angle_per_command_rad;
                });
            }),
        ],
    );
}

#[test]
fn gate_v_c6_angles() {
    refused(
        "strip definition C6: an angle per command is zero or of the deflection's other sign",
        vec![
            case("the rudder's 0", |d| d.surfaces[FIN].controls[0].angle_per_command_rad = 0.0),
            case("the rudder's negative", |d| {
                let c = &mut d.surfaces[FIN].controls[0];
                c.angle_per_command_rad = -c.angle_per_command_rad;
            }),
            case("the elevator's positive", |d| {
                edit_pair(d, LEFT_TAIL, |s| {
                    let k = at(s, StripControl::Elevator);
                    let c = &mut s.controls[k];
                    c.angle_per_command_rad = -c.angle_per_command_rad;
                });
            }),
        ],
    );
}

#[test]
fn gate_v_c7_a_trims_table() {
    refused(
        "strip definition C7: a trim has a large-deflection table",
        vec![case("the half-tails' trim", |d| {
            edit_pair(d, LEFT_TAIL, |s| {
                let k = at(s, StripControl::Trim);
                s.controls[k].large_deflection = vec![[-8.0 * DEG, 1.0], [0.0, 1.0], [8.0 * DEG, 1.0]];
            });
        })],
    );
}

#[test]
fn gate_v_c8_large_deflection_tables() {
    // Each case starts from (0, 1) and 1 at each end of the rudder's travel, which was the
    // profile's own table until its revision (m7-strip-profile-revision.md, part B).
    let rudder = |f: fn(&mut Vec<[f64; 2]>)| {
        move |d: &mut StripAerodynamicsDefinition| {
            let c = &mut d.surfaces[FIN].controls[0];
            let r = c.deflection_per_command_rad;
            c.large_deflection = vec![[-r, 1.0], [0.0, 1.0], [r, 1.0]];
            f(&mut c.large_deflection);
        }
    };
    // The test's own premise: that table is taken.
    let mut plain = the_profile();
    rudder(|_| ())(&mut plain);
    checked_definition(&trainer_m7_ground(), &plain).expect("the cases' starting table");
    refused(
        "strip definition C8: a large-deflection table is invalid",
        vec![
            case("empty", rudder(|t| t.clear())),
            case("not increasing", rudder(|t| t.swap(0, 1))),
            case("a repeated deflection", rudder(|t| t[0][0] = 0.0)),
            case("no (0, 1)", rudder(|t| t[1][1] = 0.99)),
            case("a first deflection short of the range", rudder(|t| t[0][0] = -12.0 * DEG)),
            case("a last deflection short of the range", rudder(|t| t[2][0] = 12.0 * DEG)),
            case("a factor 0", rudder(|t| t[2][1] = 0.0)),
            case("a factor below 0", rudder(|t| t[2][1] = -0.5)),
            case("a factor above 1", rudder(|t| t[2][1] = 1.01)),
        ],
    );
}

#[test]
fn gate_v_c9_cl_max_increment_tables() {
    let flaps = |f: fn(&mut Vec<[f64; 2]>)| {
        move |d: &mut StripAerodynamicsDefinition| {
            edit_pair(d, LEFT_WING, |s| {
                let k = at(s, StripControl::Flaps);
                f(&mut s.controls[k].cl_max_increment);
            });
        }
    };
    let d0 = the_profile();
    let f = &d0.surfaces[LEFT_WING].controls[at(&d0.surfaces[LEFT_WING], StripControl::Flaps)];
    // The test's own premises: the flaps' table runs from (0, 0) to their deflection, in more
    // than two points, with no increment above 2.
    assert_eq!(f.cl_max_increment[0], [0.0, 0.0]);
    assert_eq!(f.cl_max_increment.last().unwrap()[0], f.deflection_per_command_rad);
    assert!(f.cl_max_increment.len() > 2 && f.cl_max_increment.iter().all(|p| p[1] <= 2.0));
    refused(
        "strip definition C9: a cl_max increment table is invalid",
        vec![
            case("the flaps' empty", flaps(|t| t.clear())),
            case("the rudder's not empty", |d| {
                d.surfaces[FIN].controls[0].cl_max_increment = vec![[0.0, 0.0], [25.0 * DEG, 0.1]]
            }),
            case("a trim's not empty", |d| {
                edit_pair(d, LEFT_TAIL, |s| {
                    let k = at(s, StripControl::Trim);
                    s.controls[k].cl_max_increment = vec![[0.0, 0.0], [8.0 * DEG, 0.1]];
                });
            }),
            case("not increasing", flaps(|t| t.swap(1, 2))),
            case("a deflection below 0", flaps(|t| t.insert(0, [-5.0 * DEG, 0.0]))),
            case("a first point that isn't (0, 0)", flaps(|t| t[0][1] = 0.01)),
            case(
                "a last deflection short of the flaps'",
                flaps(|t| {
                    t.pop();
                }),
            ),
            case("an increment above 2", flaps(|t| t[1][1] = 2.5)),
            case("an increment below 0", flaps(|t| t[1][1] = -0.1)),
        ],
    );
}

#[test]
fn gate_v_q1_empty_or_repeated_polar_id() {
    refused(
        "strip definition Q1: a polar id is empty or repeated",
        vec![
            case("naca-2412 twice", |d| {
                let p = d.polars[NACA_2412].clone();
                d.polars.push(p);
            }),
            case("an empty id, which the wing's panels name", |d| {
                let id = std::mem::take(&mut d.polars[NACA_2412].id);
                for p in d.surfaces.iter_mut().flat_map(|s| &mut s.panels).filter(|p| p.polar == id) {
                    p.polar.clear();
                }
            }),
            case("an empty id that no panel names", |d| {
                let mut p = d.polars[NACA_2412].clone();
                p.id.clear();
                d.polars.push(p);
            }),
        ],
    );
}

#[test]
fn gate_v_q2_reynolds_number() {
    refused(
        "strip definition Q2: a Reynolds number isn't positive",
        vec![
            case("0", |d| d.polars[NACA_2412].reynolds_number = 0.0),
            case("-1", |d| d.polars[NACA_2412].reynolds_number = -1.0),
        ],
    );
}

#[test]
fn gate_v_q3_lengths() {
    refused(
        "strip definition Q3: a polar's length is out of bounds or its columns differ",
        vec![
            case("1 point", |d| {
                let p = &mut d.polars[NACA_0009];
                for v in [&mut p.alpha_rad, &mut p.cl, &mut p.cd, &mut p.cm_quarter_chord] {
                    v.truncate(1);
                }
            }),
            case("1025 points", |d| {
                let n = 1025;
                let alpha: Vec<f64> = (0..n)
                    .map(|i| if i + 1 == n { PI } else { -PI + 2.0 * PI * i as f64 / (n - 1) as f64 })
                    .collect();
                let id = d.polars[NACA_0009].id.clone();
                d.polars[NACA_0009] = SectionPolarDefinition {
                    id,
                    reynolds_number: 3.0e6,
                    alpha_rad: alpha,
                    cl: vec![0.0; n],
                    cd: vec![0.01; n],
                    cm_quarter_chord: vec![0.0; n],
                };
            }),
            case("a short cm column", |d| {
                d.polars[NACA_2412].cm_quarter_chord.pop();
            }),
        ],
    );
}

#[test]
fn gate_v_q4_ends() {
    let below_pi = f64::from_bits(PI.to_bits() - 1);
    let above_pi = f64::from_bits(PI.to_bits() + 1);
    refused(
        "strip definition Q4: a polar doesn't run from -pi to pi",
        vec![
            case("a first angle one ulp inside -pi", move |d| d.polars[NACA_2412].alpha_rad[0] = -below_pi),
            case("a first angle one ulp outside -pi", move |d| d.polars[NACA_2412].alpha_rad[0] = -above_pi),
            case("a last angle one ulp inside pi", move |d| {
                *d.polars[NACA_2412].alpha_rad.last_mut().unwrap() = below_pi
            }),
            case("a last angle one ulp outside pi", move |d| {
                *d.polars[NACA_2412].alpha_rad.last_mut().unwrap() = above_pi
            }),
        ],
    );
}

#[test]
fn gate_v_q5_angles_increasing() {
    refused(
        "strip definition Q5: a polar's angles aren't strictly increasing",
        vec![
            case("two swapped", |d| d.polars[NACA_2412].alpha_rad.swap(10, 11)),
            case("two equal", |d| d.polars[NACA_2412].alpha_rad[11] = d.polars[NACA_2412].alpha_rad[10]),
        ],
    );
}

#[test]
fn gate_v_q6_values() {
    let at20 = |f: fn(&mut SectionPolarDefinition)| {
        move |d: &mut StripAerodynamicsDefinition| f(&mut d.polars[NACA_2412])
    };
    refused(
        "strip definition Q6: a polar value is out of bounds",
        vec![
            case("cl 2.6", at20(|p| p.cl[20] = 2.6)),
            case("cl -2.6", at20(|p| p.cl[20] = -2.6)),
            case("cd 0", at20(|p| p.cd[20] = 0.0)),
            case("cd -0.01", at20(|p| p.cd[20] = -0.01)),
            case("cd 2.2", at20(|p| p.cd[20] = 2.2)),
            case("cm 0.8", at20(|p| p.cm_quarter_chord[20] = 0.8)),
            case("cm -0.8", at20(|p| p.cm_quarter_chord[20] = -0.8)),
        ],
    );
}

#[test]
fn gate_v_q7_ends_differ() {
    refused(
        "strip definition Q7: a polar's ends differ",
        vec![
            case("cl", |d| *d.polars[NACA_2412].cl.last_mut().unwrap() += 0.01),
            case("cd", |d| *d.polars[NACA_2412].cd.last_mut().unwrap() *= 1.01),
            case("cm", |d| *d.polars[NACA_2412].cm_quarter_chord.last_mut().unwrap() += 0.01),
        ],
    );
}

#[test]
fn gate_v_r1_drag_area() {
    refused(
        "strip definition R1: the body's drag area is out of bounds",
        vec![case("-0.01", |d| d.body.drag_area_m2 = -0.01), case("2.01", |d| d.body.drag_area_m2 = 2.01)],
    );
}

#[test]
fn gate_v_r2_wing_height_term() {
    refused(
        "strip definition R2: the wing-height term is out of bounds",
        vec![
            case("0.21", |d| d.body.wing_height_roll_per_rad = 0.21),
            case("-0.21", |d| d.body.wing_height_roll_per_rad = -0.21),
        ],
    );
}

#[test]
fn gate_v_r3_fuselage_half_width() {
    refused(
        "strip definition R3: the fuselage half-width is out of bounds",
        vec![
            case("-0.01", |d| d.interference.fuselage_half_width_m = -0.01),
            case("2.01", |d| d.interference.fuselage_half_width_m = 2.01),
        ],
    );
}

#[test]
fn gate_v_r4_fin_sideslip_factor() {
    refused(
        "strip definition R4: the fin's sideslip factor is out of bounds",
        vec![
            case("0", |d| d.interference.fin_sideslip_factor = 0.0),
            case("-0.5", |d| d.interference.fin_sideslip_factor = -0.5),
            case("1.51", |d| d.interference.fin_sideslip_factor = 1.51),
        ],
    );
}

#[test]
fn gate_v_r5_warning_surface() {
    refused(
        "strip definition R5: the warning's surface isn't a wing",
        vec![
            case("no surface", |d| d.stall_warning.surface = "nothing".into()),
            case("a half-tail", |d| d.stall_warning.surface = "left-tail".into()),
            case("the fin", |d| d.stall_warning.surface = "fin".into()),
        ],
    );
}

#[test]
fn gate_v_r6_warning_station() {
    refused(
        "strip definition R6: the warning's station is outside its surface",
        vec![
            case("-0.01", |d| d.stall_warning.span_station_m = -0.01),
            case("past the tip", |d| {
                d.stall_warning.span_station_m = span(&d.surfaces[LEFT_WING]) * 1.000001
            }),
            // S summed in panel order, as `prepare`'s search for the warning strip reaches.
            case("one ulp past the tip", |d| {
                d.stall_warning.span_station_m = f64::from_bits(span(&d.surfaces[LEFT_WING]).to_bits() + 1);
            }),
        ],
    );
}

#[test]
fn gate_v_r7_warning_margin() {
    refused(
        "strip definition R7: the warning's margin is out of bounds",
        vec![
            case("0", |d| d.stall_warning.margin_rad = 0.0),
            case("-0.01", |d| d.stall_warning.margin_rad = -0.01),
            case("15.01°", |d| d.stall_warning.margin_rad = 15.01 * DEG),
        ],
    );
}

#[test]
fn gate_v_n1_edge_band() {
    refused(
        "strip definition N1: the propwash's edge band is out of bounds",
        vec![
            case("0", |d| d.propwash.edge_band_m = 0.0),
            case("-0.1", |d| d.propwash.edge_band_m = -0.1),
            // R/√2 is 0.682 m for the trainer's 1.93 m propeller.
            case("0.7", |d| d.propwash.edge_band_m = 0.7),
        ],
    );
}

#[test]
fn gate_v_n2_minimum_airspeed() {
    refused(
        "strip definition N2: the lag's minimum airspeed isn't positive",
        vec![
            case("0", |d| d.lag.minimum_airspeed_mps = 0.0),
            case("-5", |d| d.lag.minimum_airspeed_mps = -5.0),
        ],
    );
}

#[test]
fn gate_v_t1_propeller() {
    refused(
        "strip definition T1: a propeller factor is out of bounds",
        vec![
            case("thrust 0", |d| d.propeller.thrust_factor = 0.0),
            case("thrust -1", |d| d.propeller.thrust_factor = -1.0),
            case("thrust below 0.5", |d| d.propeller.thrust_factor = 0.5f64.next_down()),
            case("thrust above 2", |d| d.propeller.thrust_factor = 2.0f64.next_up()),
            case("power below 0.5", |d| d.propeller.power_factor = 0.5f64.next_down()),
            case("power above 2", |d| d.propeller.power_factor = 2.0f64.next_up()),
            case("standing thrust 0", |d| d.propeller.standing_thrust_factor = 0.0),
            case("standing thrust below 0.5", |d| {
                d.propeller.standing_thrust_factor = 0.5f64.next_down();
            }),
            case("standing thrust above 2", |d| {
                d.propeller.standing_thrust_factor = 2.0f64.next_up();
            }),
        ],
    );
}

#[test]
fn gate_v_e1_the_evaluator_cant_prepare_it() {
    // An added polar no panel uses, passing Q1 to Q7: only `Polar::new` refuses it.
    let added = |id: &str, alpha: Vec<f64>, cl: Vec<f64>| {
        let n = alpha.len();
        SectionPolarDefinition {
            id: id.into(),
            reynolds_number: 3.0e6,
            alpha_rad: alpha,
            cl,
            cd: vec![0.01; n],
            cm_quarter_chord: vec![0.0; n],
        }
    };
    refused(
        "strip definition E1: the evaluator can't prepare it",
        vec![
            case("only the two ends", move |d| d.polars.push(added("ends", vec![-PI, PI], vec![0.0, 0.0]))),
            case("lift falling from -2° to 6°", move |d| {
                d.polars.push(added(
                    "falling",
                    vec![-PI, -2.0 * DEG, 6.0 * DEG, PI],
                    vec![0.0, 0.1, -0.1, 0.0],
                ));
            }),
        ],
    );
}

#[test]
fn gate_v_n3_strips_aft_of_the_wing() {
    let forward = |s: &mut LiftingSurfaceDefinition| {
        for p in &mut s.panels {
            p.root_leading_edge_m[0] += 10.0;
            p.tip_leading_edge_m[0] += 10.0;
        }
    };
    refused(
        "strip definition N3: a tail or fin strip isn't aft of the wing",
        vec![
            case("the fin 10 m forward", move |d| forward(&mut d.surfaces[FIN])),
            case("the half-tails 10 m forward", move |d| edit_pair(d, LEFT_TAIL, forward)),
        ],
    );
}
