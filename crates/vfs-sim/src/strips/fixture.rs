//! A trainer-like strip definition for the evaluator's own checks, not the trainer's profile:
//! two-panel wing halves with 1.5° dihedral, flaps and ailerons; half-tails with the elevator
//! and trim; a swept fin on a root image with the rudder; two made-up full-circle polars.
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
            polar: "tail".into(),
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
        polars: vec![polar("wing", 5.9, -2.0, -14.0, 16.0, 0.75), polar("tail", 5.9, 0.0, -12.0, 12.0, 0.8)],
        body: BodyElementDefinition {
            drag_area_m2: 0.25,
            drag_point_m: [-1.0, 0.0, 0.0],
            wing_height_roll_per_rad: 0.05,
        },
        interference: WingBodyInterferenceDefinition {
            fuselage_half_width_m: 0.5,
            fin_sideslip_factor: 0.86,
        },
        stall_warning: StallWarningDefinition {
            surface: "wing-right".into(),
            span_station_m: s(1.9),
            margin_rad: 4.0 * DEG,
        },
    };
    // The wing's planform area projected on the body xy-plane, as validation sums it.
    let area: f64 = d
        .surfaces
        .iter()
        .filter(|s| s.kind == LiftingSurfaceKind::Wing)
        .flat_map(|s| &s.panels)
        .map(|p| {
            0.5 * (p.root_chord_m + p.tip_chord_m)
                * (p.tip_leading_edge_m[1] - p.root_leading_edge_m[1]).abs()
        })
        .sum();
    (d, area)
}
