//! Strip definitions for the evaluator's own checks, not the trainer's profile.
//!
//! - [`definition`], trainer-like: two-panel wing halves with 1.5° dihedral, flaps and
//!   ailerons; half-tails with the elevator and trim; a swept fin on a root image with the
//!   rudder; made-up full-circle polars, the fin's symmetric. The evaluator's code checks use
//!   it.
//! - [`swept`], for gate E's run on a test definition: three-panel polyhedral wing halves,
//!   swept and tapered and twisted, two polars along them, and every control's ends inside a
//!   strip at each count; two-panel half-tails with anhedral; a two-panel fin with no root
//!   image; the stall warning at the left half's tip.
use std::f64::consts::PI;
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::*;
use vfs_core::math::DEG;

/// A full-circle polar: linear with slope `a0` from `alpha_min` to `alpha_max` about `alpha0`,
/// falling to `drop` × the peak 4° beyond each end, a flat plate from 30°.
fn polar(
    id: &str,
    a0: f64,
    alpha0: f64,
    alpha_min: f64,
    alpha_max: f64,
    drop: f64,
) -> SectionPolarDefinition {
    let mut deg: Vec<f64> = (0..=10).map(|k| -180.0 + 15.0 * f64::from(k)).collect();
    deg.extend([-25.0, -20.0, alpha_min - 4.0]);
    deg.extend((alpha_min as i32..=alpha_max as i32).map(f64::from));
    deg.extend([alpha_max + 4.0, 20.0, 25.0]);
    deg.extend((0..=10).map(|k| 30.0 + 15.0 * f64::from(k)));
    deg.sort_by(f64::total_cmp);
    deg.dedup();
    let line = |d: f64| a0 * (d - alpha0) * DEG;
    let plate = |a: f64| fdlibm::sin(2.0 * a);
    let mut out = SectionPolarDefinition {
        id: id.into(),
        reynolds_number: 3e6,
        alpha_rad: Vec::new(),
        cl: Vec::new(),
        cd: Vec::new(),
        cm_quarter_chord: Vec::new(),
    };
    for &d in &deg {
        let a = if d == -180.0 {
            -PI
        } else if d == 180.0 {
            PI
        } else {
            d * DEG
        };
        let cl = if (alpha_min..=alpha_max).contains(&d) {
            line(d)
        } else if d == alpha_max + 4.0 {
            drop * line(alpha_max)
        } else if d == alpha_min - 4.0 {
            drop * line(alpha_min)
        } else if d.abs() == 180.0 {
            0.0
        } else if d.abs() >= 30.0 {
            plate(a)
        } else {
            // 20° and 25°, either side: between the drop and the plate.
            let s = d.signum();
            let end = if s > 0.0 { drop * line(alpha_max) } else { drop * line(alpha_min) };
            end + (plate(30.0 * DEG * s) - end) * (d.abs() - 16.0) / 14.0
        };
        let attached = (alpha_min..=alpha_max).contains(&d);
        let cd = if d.abs() == 180.0 {
            0.02
        } else if attached {
            0.007 + 0.6 * a * a
        } else {
            0.02 + 1.8 * fdlibm::sin(a) * fdlibm::sin(a)
        };
        let cm = if d.abs() == 180.0 {
            0.0
        } else if attached {
            -0.04
        } else {
            -0.4 * fdlibm::sin(a)
        };
        out.alpha_rad.push(a);
        out.cl.push(cl);
        out.cd.push(cd);
        out.cm_quarter_chord.push(cm);
    }
    out
}

/// A symmetric section's polar, its negative branch its positive one mirrored to the bit (cl
/// and cm odd, cd even), and cm zero over its attached range: as the profile's 0009 is, so a fin
/// on the mirror plane mirrors (gate 3).
fn symmetric(id: &str, a0: f64, attached: f64, drop: f64) -> SectionPolarDefinition {
    let mut p = polar(id, a0, 0.0, -attached, attached, drop);
    let n = p.alpha_rad.len();
    for i in 0..n {
        if p.alpha_rad[i].abs() <= attached * DEG {
            p.cm_quarter_chord[i] = 0.0;
        }
    }
    for i in 0..n {
        let a = p.alpha_rad[i];
        if a < 0.0 {
            let j = p.alpha_rad.iter().position(|&b| b == -a).expect("a mirrored node");
            p.cl[i] = -p.cl[j];
            p.cm_quarter_chord[i] = -p.cm_quarter_chord[j];
            p.cd[i] = p.cd[j];
        }
    }
    p
}

fn mirror(s: &LiftingSurfaceDefinition, id: &str) -> LiftingSurfaceDefinition {
    let flip = |p: [f64; 3]| [p[0], -p[1], p[2]];
    let mut m = s.clone();
    m.id = id.into();
    m.mirror_of = Some(s.id.clone());
    for p in &mut m.panels {
        p.root_leading_edge_m = flip(p.root_leading_edge_m);
        p.tip_leading_edge_m = flip(p.tip_leading_edge_m);
    }
    for c in &mut m.controls {
        if c.control == StripControl::Aileron {
            c.deflection_per_command_rad = -c.deflection_per_command_rad;
            c.angle_per_command_rad = -c.angle_per_command_rad;
        }
    }
    m
}

fn control(
    control: StripControl,
    span: (f64, f64),
    chord_fraction: f64,
    deflection: f64,
    tau: f64,
    large: Vec<[f64; 2]>,
    increment: Vec<[f64; 2]>,
) -> ControlSpanDefinition {
    ControlSpanDefinition {
        control,
        span_start_m: span.0,
        span_end_m: span.1,
        chord_fraction,
        deflection_per_command_rad: deflection,
        angle_per_command_rad: tau * deflection,
        large_deflection: large,
        cl_max_increment: increment,
        lift_limit_change: Vec::new(),
    }
}

/// The definition at the given strip counts per wing half, half-tail and fin, and its wing area.
pub(crate) fn definition(wing: u32, tail: u32, fin: u32) -> (StripAerodynamicsDefinition, f64) {
    let t = fdlibm::tan(1.5 * DEG);
    let (root, tip) = (1.62, 1.13);
    let le = |y: f64, c: f64| [0.40 - 0.25 * (root - c), y, -0.75 - (y - 0.0) * t];
    let panel = |y0: f64, y1: f64, c0: f64, c1: f64| PanelDefinition {
        root_leading_edge_m: le(y0, c0),
        tip_leading_edge_m: le(y1, c1),
        root_chord_m: c0,
        tip_chord_m: c1,
        root_incidence_rad: 2.0 * DEG,
        tip_incidence_rad: 2.0 * DEG,
        polar: "wing".into(),
    };
    let l = 2.75 / fdlibm::cos(1.5 * DEG);
    let s = |y: f64| y / 2.75 * l;
    let right_wing = LiftingSurfaceDefinition {
        id: "wing-right".into(),
        kind: LiftingSurfaceKind::Wing,
        mirror_of: None,
        panels: vec![panel(0.0, 2.75, root, root), panel(2.75, 5.5, root, tip)],
        strips: wing,
        controls: vec![
            control(
                StripControl::Flaps,
                (s(0.62), s(2.75)),
                0.3,
                30.0 * DEG,
                0.62,
                vec![[0.0, 1.0], [30.0 * DEG, 0.8]],
                vec![[0.0, 0.0], [30.0 * DEG, 0.6]],
            ),
            control(
                StripControl::Aileron,
                (s(3.05), s(5.1)),
                0.25,
                -20.0 * DEG,
                0.55,
                vec![[-20.0 * DEG, 0.85], [0.0, 1.0], [20.0 * DEG, 0.85]],
                Vec::new(),
            ),
        ],
        reflected_at_root: false,
    };
    let half_tail = LiftingSurfaceDefinition {
        id: "tail-right".into(),
        kind: LiftingSurfaceKind::HorizontalTail,
        mirror_of: None,
        panels: vec![PanelDefinition {
            root_leading_edge_m: [-3.92, 0.05, -0.2],
            tip_leading_edge_m: [-4.16, 1.72, -0.2],
            root_chord_m: 1.22,
            tip_chord_m: 0.72,
            root_incidence_rad: -1.5 * DEG,
            tip_incidence_rad: -1.5 * DEG,
            polar: "tail".into(),
        }],
        strips: tail,
        controls: vec![
            control(
                StripControl::Elevator,
                (0.05, 1.67),
                0.4,
                -25.0 * DEG,
                0.65,
                vec![[-25.0 * DEG, 0.8], [0.0, 1.0], [25.0 * DEG, 0.8]],
                Vec::new(),
            ),
            control(StripControl::Trim, (0.0, 1.67), 0.0, -3.0 * DEG, 1.0, Vec::new(), Vec::new()),
        ],
        reflected_at_root: false,
    };
    let fin_surface = LiftingSurfaceDefinition {
        id: "fin".into(),
        kind: LiftingSurfaceKind::Fin,
        mirror_of: None,
        panels: vec![PanelDefinition {
            root_leading_edge_m: [-3.32, 0.0, -0.3],
            tip_leading_edge_m: [-4.42, 0.0, -1.86],
            root_chord_m: 1.52,
            tip_chord_m: 0.68,
            root_incidence_rad: 0.0,
            tip_incidence_rad: 0.0,
            polar: "fin".into(),
        }],
        strips: fin,
        controls: vec![control(
            StripControl::Rudder,
            (0.1, 1.5),
            0.35,
            25.0 * DEG,
            0.6,
            vec![[-25.0 * DEG, 0.8], [0.0, 1.0], [25.0 * DEG, 0.8]],
            Vec::new(),
        )],
        reflected_at_root: true,
    };
    let d = StripAerodynamicsDefinition {
        surfaces: vec![
            mirror(&right_wing, "wing-left"),
            right_wing.clone(),
            mirror(&half_tail, "tail-left"),
            half_tail.clone(),
            fin_surface,
        ],
        polars: vec![
            polar("wing", 5.9, -2.0, -14.0, 16.0, 0.75),
            polar("tail", 5.9, 0.0, -12.0, 12.0, 0.8),
            symmetric("fin", 5.9, 12.0, 0.8),
        ],
        body: BodyElementDefinition {
            drag_area_m2: 0.25,
            drag_point_m: [-1.0, 0.0, 0.0],
            wing_height_roll_per_rad: 0.05,
            side_force_per_rad: Vec::new(),
            side_force_point_m: None,
            yaw_per_rad: Vec::new(),
        },
        interference: WingBodyInterferenceDefinition {
            fuselage_half_width_m: 0.5,
            fin_sideslip_factor: 0.86,
            fin_sideslip_fade: Vec::new(),
        },
        stall_warning: StallWarningDefinition {
            surface: "wing-right".into(),
            span_station_m: s(1.9),
            margin_rad: 4.0 * DEG,
        },
        propwash: propwash(),
        lag: lag(),
        propeller: PropellerFactorsDefinition::UNCHANGED,
    };
    let area = wing_area(&d);
    (d, area)
}

/// The wing's planform area projected on the body xy-plane, as validation sums it.
fn wing_area(d: &StripAerodynamicsDefinition) -> f64 {
    d.surfaces
        .iter()
        .filter(|s| s.kind == LiftingSurfaceKind::Wing)
        .flat_map(|s| &s.panels)
        .map(|p| {
            0.5 * (p.root_chord_m + p.tip_chord_m)
                * (p.tip_leading_edge_m[1] - p.root_leading_edge_m[1]).abs()
        })
        .sum()
}

/// A surface's panels from its root's leading edge: each panel `(span, dihedral, sweep of the
/// quarter chord, tip chord, tip incidence)`, the dihedral raising the tip (−z) and the sweep
/// moving it aft, both in radians. A half-surface runs +y; the fin, `vertical`, runs −z.
fn panels(
    root: [f64; 3],
    root_chord: f64,
    root_incidence: f64,
    vertical: bool,
    polars: &[&str],
    shape: &[(f64, f64, f64, f64, f64)],
) -> Vec<PanelDefinition> {
    let mut out = Vec::new();
    let (mut le, mut chord, mut incidence) = (root, root_chord, root_incidence);
    for (&(span, dihedral, sweep, tip_chord, tip_incidence), polar) in shape.iter().zip(polars) {
        let (across, up) = (span * fdlibm::cos(dihedral), span * fdlibm::sin(dihedral));
        // The quarter chord moves aft by the sweep over the panel's projected span.
        let aft = across * fdlibm::tan(sweep);
        let quarter = le[0] - 0.25 * chord - aft;
        let tip = if vertical {
            [quarter + 0.25 * tip_chord, le[1], le[2] - across]
        } else {
            [quarter + 0.25 * tip_chord, le[1] + across, le[2] - up]
        };
        out.push(PanelDefinition {
            root_leading_edge_m: le,
            tip_leading_edge_m: tip,
            root_chord_m: chord,
            tip_chord_m: tip_chord,
            root_incidence_rad: incidence,
            tip_incidence_rad: tip_incidence,
            polar: (*polar).into(),
        });
        (le, chord, incidence) = (tip, tip_chord, tip_incidence);
    }
    out
}

/// The span measure along a surface's panels, as `prepare` sums it.
fn span_of(panels: &[PanelDefinition]) -> f64 {
    panels
        .iter()
        .map(|p| {
            vfs_core::math::hypot(&[
                p.tip_leading_edge_m[1] - p.root_leading_edge_m[1],
                p.tip_leading_edge_m[2] - p.root_leading_edge_m[2],
            ])
        })
        .sum()
}

/// Gate E's test definition at the given strip counts per wing half, half-tail and fin (each a
/// multiple of 4 on the wing and of 2 on the tail and fin, so the panel breaks fall on strip
/// edges), and its wing area. Its panels' spans are a quarter, a half and a quarter of the wing
/// half's 5.6 m, and halves of the half-tail's 1.8 m and the fin's 1.2 m.
pub(crate) fn swept(wing: u32, tail: u32, fin: u32) -> (StripAerodynamicsDefinition, f64) {
    let right_panels = panels(
        [0.55, 0.0, -0.62],
        1.8,
        2.5 * DEG,
        false,
        &["root", "root", "tip"],
        &[
            (1.4, 0.0, 0.0, 1.65, 2.0 * DEG),
            (2.8, 4.0 * DEG, 10.0 * DEG, 1.2, 0.5 * DEG),
            (1.4, 8.0 * DEG, 20.0 * DEG, 0.75, -DEG),
        ],
    );
    let right_wing = LiftingSurfaceDefinition {
        id: "wing-right".into(),
        kind: LiftingSurfaceKind::Wing,
        mirror_of: None,
        panels: right_panels,
        strips: wing,
        controls: vec![
            // Across the first panel break, at 1.4 m.
            control(
                StripControl::Flaps,
                (0.3, 2.9),
                0.25,
                40.0 * DEG,
                0.55,
                vec![[0.0, 1.0], [20.0 * DEG, 0.95], [40.0 * DEG, 0.75]],
                vec![[0.0, 0.0], [20.0 * DEG, 0.45], [40.0 * DEG, 0.8]],
            ),
            // Across the second, at 4.2 m.
            control(
                StripControl::Aileron,
                (3.3, 5.45),
                0.22,
                -18.0 * DEG,
                0.5,
                vec![[-18.0 * DEG, 0.9], [0.0, 1.0], [18.0 * DEG, 0.9]],
                Vec::new(),
            ),
        ],
        reflected_at_root: false,
    };
    let half_tail = LiftingSurfaceDefinition {
        id: "tail-right".into(),
        kind: LiftingSurfaceKind::HorizontalTail,
        mirror_of: None,
        panels: panels(
            [-4.0, 0.08, -0.25],
            1.15,
            -2.0 * DEG,
            false,
            &["tail", "tail"],
            &[
                (0.9, -4.0 * DEG, 6.0 * DEG, 0.98, -1.5 * DEG),
                (0.9, -4.0 * DEG, 18.0 * DEG, 0.62, -1.5 * DEG),
            ],
        ),
        strips: tail,
        controls: vec![
            // From inside the root strip.
            control(
                StripControl::Elevator,
                (0.04, 1.62),
                0.38,
                -28.0 * DEG,
                0.62,
                vec![[-28.0 * DEG, 0.78], [0.0, 1.0], [28.0 * DEG, 0.78]],
                Vec::new(),
            ),
            control(StripControl::Trim, (0.12, 0.7), 0.0, -4.0 * DEG, 1.0, Vec::new(), Vec::new()),
        ],
        reflected_at_root: false,
    };
    let fin_surface = LiftingSurfaceDefinition {
        id: "fin".into(),
        kind: LiftingSurfaceKind::Fin,
        mirror_of: None,
        panels: panels(
            [-3.5, 0.0, -0.35],
            1.45,
            0.0,
            true,
            &["tail", "tail"],
            &[(0.6, 0.0, 25.0 * DEG, 1.05, 0.0), (0.6, 0.0, 40.0 * DEG, 0.6, 0.0)],
        ),
        strips: fin,
        controls: vec![control(
            StripControl::Rudder,
            (0.05, 1.12),
            0.4,
            27.0 * DEG,
            0.6,
            vec![[-27.0 * DEG, 0.8], [0.0, 1.0], [27.0 * DEG, 0.8]],
            Vec::new(),
        )],
        reflected_at_root: false,
    };
    let left_wing = mirror(&right_wing, "wing-left");
    let tip = span_of(&left_wing.panels);
    let d = StripAerodynamicsDefinition {
        surfaces: vec![
            right_wing.clone(),
            left_wing,
            half_tail.clone(),
            mirror(&half_tail, "tail-left"),
            fin_surface,
        ],
        polars: vec![
            polar("root", 6.0, -2.5, -15.0, 15.0, 0.7),
            polar("tip", 5.7, -1.0, -12.0, 14.0, 0.65),
            polar("tail", 5.8, 0.0, -11.0, 11.0, 0.8),
        ],
        body: BodyElementDefinition {
            drag_area_m2: 0.31,
            drag_point_m: [-0.8, 0.0, 0.1],
            wing_height_roll_per_rad: 0.04,
            side_force_per_rad: Vec::new(),
            side_force_point_m: None,
            yaw_per_rad: Vec::new(),
        },
        interference: WingBodyInterferenceDefinition {
            fuselage_half_width_m: 0.62,
            fin_sideslip_factor: 0.9,
            fin_sideslip_fade: Vec::new(),
        },
        // At the left half's tip, so the last strip takes it.
        stall_warning: StallWarningDefinition {
            surface: "wing-left".into(),
            span_station_m: tip,
            margin_rad: 3.5 * DEG,
        },
        propwash: propwash(),
        lag: lag(),
        propeller: PropellerFactorsDefinition::UNCHANGED,
    };
    let area = wing_area(&d);
    (d, area)
}

/// The test definitions' propeller diameter, m: the trainer's.
pub(crate) const PROP_DIAMETER_M: f64 = 1.93;

/// The test definitions' propwash: a disk 2 m ahead of the datum on its axis, and step 3's band.
/// Every gate that uses a test definition runs at zero thrust, where the propwash adds nothing.
pub(crate) fn propwash() -> PropwashDefinition {
    PropwashDefinition { hub_m: [2.0, 0.0, 0.0], edge_band_m: 0.2 }
}

/// The test definitions' lag: step 3's minimum airspeed.
pub(crate) fn lag() -> LagDefinition {
    LagDefinition { minimum_airspeed_mps: 5.0 }
}
