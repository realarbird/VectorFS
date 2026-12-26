// The Trainer 180's strip aerodynamics profile (m7-strip-profile.md, option A, as
// m7-strip-step1.md settles it). Geometry from the profile note's tables; section data from NACA
// Report 824 (public domain), as the gated passes read it. The flaps' large-deflection factors and
// cl_max increment are NACA Report 661's (public domain), as m7-strip-flaps.md reads it; the elevator's,
// the rudder's and the ailerons' effect is two NACA wartime reports' (public domain), as
// m7-strip-profile-revision.md reads them.
use std::collections::BTreeMap;
use vfs_core::{
    fdlibm::{acos, sin, tan},
    flight_model::*,
    math::{DEG, hypot},
    types::{Provenance, ProvenanceStatus},
};

/// Glauert's flap effectiveness for a chord fraction: 1 - (theta - sin theta) / pi, with
/// cos theta = 2 cf - 1.
pub(crate) fn glauert_tau(chord_fraction: f64) -> f64 {
    let theta = acos(2.0 * chord_fraction - 1.0);
    1.0 - (theta - sin(theta)) / std::f64::consts::PI
}

/// The wing's chords: the loft's, scaled so the two halves' planform sums to 16.17 m² (the
/// published 174 ft²). The loft's own planform is 16.4725 m².
const WING_SCALE: f64 = 16.17 / 16.4725;
const WING_ROOT_CHORD_M: f64 = 1.62 * WING_SCALE;
const WING_TIP_CHORD_M: f64 = 1.13 * WING_SCALE;
/// The wing's stations: root on the centerline, the taper break and the tip, m.
const WING_BREAK_Y_M: f64 = 2.75;
const WING_TIP_Y_M: f64 = 5.5;
/// The wing's quarter chord, straight and unswept, at the legacy x.
const WING_QUARTER_CHORD_X_M: f64 = 0.12;
/// The propeller disk's center x: the loft's hub, +2.2, moved with the wing from the loft's
/// +0.455 to the legacy's +0.12 (m7-strip-step3.md, the lead's answer 2).
const PROP_HUB_X_M: f64 = 1.865;
/// The chord plane rises at the loft's 1.5° dihedral through the legacy z -0.75 at y 2.60.
const WING_DIHEDRAL_RAD: f64 = 1.5 * DEG;
const WING_REFERENCE_Y_M: f64 = 2.60;
const WING_REFERENCE_Z_M: f64 = -0.75;
/// The wing's incidence from the root to the break: second hand, Jane's 1977-78 as a performance
/// study quotes it (m7-wing-twist.md). It was the legacy's 2°.
const WING_ROOT_INCIDENCE_RAD: f64 = 1.5 * DEG;
/// The washout from the break to the tip: Cessna's service manual for the 1969 to 1976 Model 172,
/// 3°, none of it inboard of the lift strut (m7-wing-twist.md).
const WING_WASHOUT_RAD: f64 = 3.0 * DEG;
/// The stabilizer's incidence, from the same page of the manual: -3°30'. It was the legacy's -1.5°.
const TAIL_INCIDENCE_RAD: f64 = -3.5 * DEG;

/// A wing station's leading edge, on the side `side` (-1 left, +1 right).
fn wing_leading_edge(y: f64, chord: f64, side: f64) -> [f64; 3] {
    [
        WING_QUARTER_CHORD_X_M + 0.25 * chord,
        side * y,
        WING_REFERENCE_Z_M - (y - WING_REFERENCE_Y_M) * tan(WING_DIHEDRAL_RAD),
    ]
}

/// The distance along a surface's panels from its root to the station at `y` on a panel from
/// `y0` to `y1`, whose span is `span` and which starts `before` from the root.
fn along(y: f64, y0: f64, y1: f64, span: f64, before: f64) -> f64 {
    before + span * (y - y0) / (y1 - y0)
}

fn control(
    control: StripControl,
    span: [f64; 2],
    chord_fraction: f64,
    deflection: f64,
    large_deflection: Vec<[f64; 2]>,
    cl_max_increment: Vec<[f64; 2]>,
) -> ControlSpanDefinition {
    let effect = match control {
        StripControl::Trim => 1.0,
        StripControl::Flaps => glauert_tau(chord_fraction),
        _ => CONTROL_EFFECT * glauert_tau(chord_fraction),
    };
    ControlSpanDefinition {
        control,
        span_start_m: span[0],
        span_end_m: span[1],
        chord_fraction,
        deflection_per_command_rad: deflection,
        angle_per_command_rad: effect * deflection,
        large_deflection,
        cl_max_increment,
        lift_limit_change: lift_limit_change(control),
    }
}

/// A table's rows with their first column's degrees in radians.
fn by_degrees<const N: usize>(rows: &[[f64; N]]) -> Vec<[f64; N]> {
    rows.iter()
        .map(|row| {
            let mut row = *row;
            row[0] *= DEG;
            row
        })
        .collect()
}

/// Where the body's side force acts: 13.7% of the mean chord, 1.514 m, from its leading edge, where
/// TN D-7149's tunnel took its moments (m7-strip-profile-revision-2.md, change 1).
const SIDE_FORCE_X_M: f64 = WING_QUARTER_CHORD_X_M + (0.25 - 0.137) * 1.514;

/// What a control does to its section's greatest lift, as (δ°, with the lift, against it)
/// (m7-strip-profile-revision-2.md, change 4). The flaps' own is their `cl_max_increment`.
fn lift_limit_change(control: StripControl) -> Vec<[f64; 3]> {
    match control {
        StripControl::Aileron | StripControl::Rudder => by_degrees(&[
            [0.0, 0.0, 0.0],
            [5.0, 0.14, -0.16],
            [10.0, 0.25, -0.35],
            [15.0, 0.32, -0.51],
            [20.0, 0.47, -0.67],
            [25.0, 0.52, -0.76],
        ]),
        StripControl::Elevator => by_degrees(&[
            [0.0, 0.0, 0.0],
            [5.0, 0.08, -0.18],
            [10.0, 0.21, -0.37],
            [15.0, 0.25, -0.55],
            [20.0, 0.36, -0.76],
            [25.0, 0.45, -0.82],
        ]),
        StripControl::Flaps | StripControl::Trim => vec![],
    }
}

fn wing(id: &str, mirror_of: Option<&str>, side: f64, tables: &Tables) -> LiftingSurfaceDefinition {
    let level = WING_ROOT_INCIDENCE_RAD;
    let root = wing_leading_edge(0.0, WING_ROOT_CHORD_M, side);
    let brk = wing_leading_edge(WING_BREAK_Y_M, WING_ROOT_CHORD_M, side);
    let tip = wing_leading_edge(WING_TIP_Y_M, WING_TIP_CHORD_M, side);
    let panel = |a: [f64; 3], b: [f64; 3], ca: f64, cb: f64, washout: f64| PanelDefinition {
        root_leading_edge_m: a,
        tip_leading_edge_m: b,
        root_chord_m: ca,
        tip_chord_m: cb,
        root_incidence_rad: level,
        tip_incidence_rad: level - washout,
        polar: "naca-2412".into(),
    };
    let panels = vec![
        panel(root, brk, WING_ROOT_CHORD_M, WING_ROOT_CHORD_M, 0.0),
        panel(brk, tip, WING_ROOT_CHORD_M, WING_TIP_CHORD_M, WING_WASHOUT_RAD),
    ];
    // Both panels have the same spanwise step, so their spans are equal to the bit.
    let inner = hypot(&[brk[1] - root[1], brk[2] - root[2]]);
    let outer = hypot(&[tip[1] - brk[1], tip[2] - brk[2]]);
    let flap_start = along(0.62, 0.0, WING_BREAK_Y_M, inner, 0.0);
    let aileron = [
        along(3.05, WING_BREAK_Y_M, WING_TIP_Y_M, outer, inner),
        along(5.1, WING_BREAK_Y_M, WING_TIP_Y_M, outer, inner),
    ];
    // The legacy's aileron: the left wing's section angle rises with the command
    // (`aerodynamics.rs`, -side x deflection x 0.32).
    LiftingSurfaceDefinition {
        id: id.into(),
        kind: LiftingSurfaceKind::Wing,
        mirror_of: mirror_of.map(Into::into),
        panels,
        strips: 16,
        controls: vec![
            control(
                StripControl::Flaps,
                [flap_start, inner],
                0.26,
                30.0 * DEG,
                tables.flaps.clone(),
                tables.flaps_cl_max.clone(),
            ),
            control(StripControl::Aileron, aileron, 0.26, -side * 20.0 * DEG, tables.aileron.clone(), vec![]),
        ],
        reflected_at_root: false,
    }
}

/// The half-tails: carried to the centerline, chords by the loft's law scaled to 3.6 m², the
/// MAC's quarter chord at the legacy x -4.25, flat at the legacy z +0.05.
fn half_tail(id: &str, mirror_of: Option<&str>, side: f64, tables: &Tables) -> LiftingSurfaceDefinition {
    let span = 1.72;
    LiftingSurfaceDefinition {
        id: id.into(),
        kind: LiftingSurfaceKind::HorizontalTail,
        mirror_of: mirror_of.map(Into::into),
        panels: vec![PanelDefinition {
            root_leading_edge_m: [-3.8696, side * 0.0, 0.05],
            tip_leading_edge_m: [-4.1168, side * span, 0.05],
            root_chord_m: 1.3222,
            tip_chord_m: 0.7708,
            root_incidence_rad: TAIL_INCIDENCE_RAD,
            tip_incidence_rad: TAIL_INCIDENCE_RAD,
            polar: "naca-0009".into(),
        }],
        strips: 8,
        // A positive elevator or trim command lowers the half-tails' cl (`aerodynamics.rs:226`).
        controls: vec![
            control(StripControl::Elevator, [0.05, span], 0.38, -25.0 * DEG, tables.elevator.clone(), vec![]),
            control(StripControl::Trim, [0.0, span], 0.0, -8.0 * DEG, vec![], vec![]),
        ],
        reflected_at_root: false,
    }
}

/// The rudder's travel each way: 16°10', the 172S's certified travel measured parallel to the
/// waterline, as the fin's strips are cut (EASA's type certificate data sheet IM.A.051, issue 11,
/// page 21, item 21; m7-control-travels.md). It was the legacy limit's 25°, which has no source.
const RUDDER_TRAVEL_DEG: f64 = 16.0 + 10.0 / 60.0;

/// The fin: on a reflection plane at its root, the MAC's quarter chord at the legacy (x, z)
/// (-4.0, -0.8).
fn fin(tables: &Tables) -> LiftingSurfaceDefinition {
    let height = 1.6793 - 0.1193;
    LiftingSurfaceDefinition {
        id: "fin".into(),
        kind: LiftingSurfaceKind::Fin,
        mirror_of: None,
        panels: vec![PanelDefinition {
            root_leading_edge_m: [-3.2175, 0.0, -0.1193],
            tip_leading_edge_m: [-4.3175, 0.0, -1.6793],
            root_chord_m: 1.5944,
            tip_chord_m: 0.7133,
            root_incidence_rad: 0.0,
            tip_incidence_rad: 0.0,
            polar: "naca-0009".into(),
        }],
        strips: 8,
        controls: vec![control(
            StripControl::Rudder,
            [0.0, height],
            0.28,
            RUDDER_TRAVEL_DEG * DEG,
            tables.rudder.clone(),
            vec![],
        )],
        reflected_at_root: true,
    }
}

/// The control tables: the flaps' large-deflection factors and cl_max increment, Report 661's
/// (m7-strip-flaps.md), and the other controls' factors (m7-strip-profile-revision.md,
/// part B).
struct Tables {
    flaps: Vec<[f64; 2]>,
    flaps_cl_max: Vec<[f64; 2]>,
    aileron: Vec<[f64; 2]>,
    elevator: Vec<[f64; 2]>,
    rudder: Vec<[f64; 2]>,
}

fn provenance(source: &str, method: &str, status: ProvenanceStatus) -> Provenance {
    Provenance { source: source.into(), method: method.into(), status }
}

/// The trainer's strip group and its provenance entries, under keys starting `strips.`.
pub fn strip_profile() -> (StripAerodynamicsDefinition, BTreeMap<String, Provenance>) {
    let tables = tables();
    let surfaces = vec![
        wing("left-wing", None, -1.0, &tables),
        wing("right-wing", Some("left-wing"), 1.0, &tables),
        half_tail("left-tail", None, -1.0, &tables),
        half_tail("right-tail", Some("left-tail"), 1.0, &tables),
        fin(&tables),
    ];
    let warning_station = along(1.5, 0.0, WING_BREAK_Y_M, surface_inner_span(), 0.0);
    let definition = StripAerodynamicsDefinition {
        surfaces,
        polars: polars(),
        // At the dry CG, the datum's origin, so it adds no moment there, as the legacy's adds none.
        body: BodyElementDefinition {
            drag_area_m2: 0.19,
            drag_point_m: [0.0, 0.0, 0.0],
            wing_height_roll_per_rad: -0.0304,
            side_force_per_rad: by_degrees(&[[0.0, 0.27], [8.0, 0.30], [16.0, 0.39]]),
            side_force_point_m: Some([SIDE_FORCE_X_M, 0.0, 0.0]),
            yaw_per_rad: by_degrees(&[[4.0, -0.030], [8.0, -0.022], [12.0, -0.013], [16.0, 0.0]]),
        },
        interference: WingBodyInterferenceDefinition {
            fuselage_half_width_m: 0.5,
            fin_sideslip_factor: 0.8607,
            fin_sideslip_fade: by_degrees(&[
                [0.0, 1.0],
                [4.0, 0.90],
                [8.0, 0.75],
                [12.0, 0.57],
                [16.0, 0.38],
                [18.0, 0.36],
                [25.0, 1.0],
            ]),
        },
        stall_warning: StallWarningDefinition {
            surface: "left-wing".into(),
            span_station_m: warning_station,
            margin_rad: warning_margin(),
        },
        propwash: PropwashDefinition { hub_m: [PROP_HUB_X_M, 0.0, -0.02], edge_band_m: 0.2 },
        lag: LagDefinition { minimum_airspeed_mps: 5.0 },
        propeller: PropellerFactorsDefinition::UNCHANGED,
    };
    let mut entries = BTreeMap::new();
    let mut entry = |key: String, source: &str, method: &str, status: ProvenanceStatus| {
        assert!(entries.insert(key, provenance(source, method, status)).is_none(), "one entry per key");
    };
    entry("strips.polar.naca-2412".into(), REPORT_824_2412, NACA_2412_METHOD, ProvenanceStatus::Published);
    entry("strips.polar.naca-0009".into(), REPORT_824_0009, NACA_0009_METHOD, ProvenanceStatus::Published);
    for s in &definition.surfaces {
        for c in &s.controls {
            let key = format!("strips.control.{}.{:?}", s.id, c.control).to_lowercase();
            let (source, method) = control_provenance(c.control);
            // The flaps' tables are read from Report 661's Table I: Published (m7-strip-flaps.md,
            // section 5). The other controls' come from other flaps and gaps than theirs: Estimated.
            let status = if c.control == StripControl::Flaps {
                ProvenanceStatus::Published
            } else {
                ProvenanceStatus::Estimated
            };
            entry(key, source, method, status);
        }
    }
    entry(
        "strips.incidence.wing-root".into(),
        "Second hand: Jane's All the World's Aircraft 1977-78 for the Skyhawk II/100, as a \
         performance study quotes it. Nobody here has read that Jane's (m7-wing-twist.md)",
        "1.5° from the root to the panels' break at y 2.75 m. The legacy's was 2.0°, with no source.",
        ProvenanceStatus::Estimated,
    );
    entry("strips.incidence.wing-twist".into(), CESSNA_MANUAL, WING_TWIST_METHOD, ProvenanceStatus::Published);
    entry("strips.incidence.tail".into(), CESSNA_MANUAL, TAIL_INCIDENCE_METHOD, ProvenanceStatus::Published);
    entry(
        "strips.body".into(),
        "The legacy evaluator's drag estimate (aerodynamics.rs); USAF DATCOM section 5.2.2.1's \
         wing-height term as Grasmeyer transcribes it (VPI-AOE-254, equation 3-23)",
        "Drag area 0.19 m² at the dry CG, the legacy's (m7-strip-step1.md, item 5); the wing-height \
         rolling moment K = −0.0304 per radian for the high wing (m7-strip-profile.md, proposal 5). \
         The legacy's side and normal body forces are left out.",
        ProvenanceStatus::Estimated,
    );
    entry(
        "strips.interference".into(),
        "USAF DATCOM's wing-body sidewash on the fin, as F. H. Lutze's notes (equation 29) give it",
        "The fin's sideslip factor 0.8607 on the lateral part of the air-relative velocity; the \
         fuselage's half width 0.5 m, the loft's wing root (m7-strip-profile.md, proposal 4)",
        ProvenanceStatus::Estimated,
    );
    entry(
        "strips.body.sideslip".into(),
        TN_D_7149,
        "The measured side force and yaw without the fin, less our own strips' (run 143), scaled to our \
         loft: its side, 6.55 m² to 7.3 m², for the push, and its depth × width × length, 6.2 m³ to 7.3 \
         m³, for the yaw. Both of the mockup's are by eye. Past 18° both are held \
         (m7-strip-profile-revision-2.md, changes 1 and 2).",
        ProvenanceStatus::Estimated,
    );
    entry(
        "strips.interference.fin-fade".into(),
        TN_D_7149,
        "To 18°, how much faster the measured fin fades with α than ours, the mean of the yaw's and the \
         side force's. Back to 1 by 25°, after a small model at R 119,000 (NASA CR-3201); the 25° has no \
         source of its own (m7-strip-profile-revision-2.md, change 3).",
        ProvenanceStatus::Estimated,
    );
    entry(
        "strips.control-limit.ailerons-and-rudder".into(),
        "NACA ARR L4I11f (Garner, 1944; NTRS 19930092893), figure 4(a), and NACA ARR L5C01 (NTRS \
         19930092894), figure 2; the fade, Gregorek, 1984 (NTRS 19950021556), figure 11(a)",
        "The change of a symmetrical 9% tail's greatest lift with a 0.30c flap, times the section's own \
         over the tail's, rounded to 0.01. It grows from nothing at the angle of no lift to all of it \
         at the strip's own stall, and fades out in 10° past that, from one section with one \
         deflection (m7-strip-profile-revision-2.md, change 4).",
        ProvenanceStatus::Estimated,
    );
    entry(
        "strips.control-limit.elevator".into(),
        "NACA ARR L4I11f (Garner, 1944; NTRS 19930092893), figure 4(a), and NACA ARR L5C01 (NTRS \
         19930092894), figure 2; the fade, Gregorek, 1984 (NTRS 19950021556), figure 11(a)",
        "0.8 of the way from the ailerons' to the 0.40c section's, for the elevator's 0.38c. The −0.82 at \
         25° is the middle of its neighbors at 20° and 30°: −1.07 was measured there, out of line with \
         both. It comes in and fades the same way (m7-strip-profile-revision-2.md, change 4).",
        ProvenanceStatus::Estimated,
    );
    entry(
        "strips.propwash".into(),
        "The loft's propeller hub, moved with the wing (m7-strip-step3.md, the lead's answer 2); \
         no source for the edge band",
        "The disk's center at x +1.865 m, the loft's 1.745 m ahead of the wing's quarter chord, y 0 \
         and z −0.02 m, the loft's; its radius the legacy's prop_diameter / 2. The edge band, 0.2 \
         m, is a numerical width, about a tenth of the diameter (m7-strip-step3.md, item 2, the \
         lead's answer 3).",
        ProvenanceStatus::Estimated,
    );
    entry(
        "strips.lag".into(),
        "No source: a numerical bound (m7-strip-step3.md, item 3, the lead's answer 3)",
        "The lags' time constant is a strip's distance aft of the wing's mean quarter chord over \
         its onset's aft-going speed, bounded below at 5 m/s, below every flying speed.",
        ProvenanceStatus::Estimated,
    );
    entry(
        "strips.propeller".into(),
        "No source: the propeller every VectorFS aircraft has, an estimate",
        "Both factors are 1 until slice 4's air file is frozen (m7-strip-step7.md, item 2).",
        ProvenanceStatus::Estimated,
    );
    entry(
        "strips.warning".into(),
        "No source for the station; the margin from the handbook's 53 KCAS flaps-up stall \
         (Figure 5-3) and its 5 to 10 kt horn",
        "The left wing's strip containing y −1.5 m (m7-strip-profile.md); the margin by the rule \
         fixed in m7-strip-step1.md, item 4, applied once to the 2412's table: 6.25°",
        ProvenanceStatus::Estimated,
    );
    (definition, entries)
}

const TN_D_7149: &str = "NASA TN D-7149 (NTRS 19730016341), figures 13(a) and 16(a): a full-size \
     high-wing single in Langley's full-scale tunnel, α 0 to 18°, up to 8° of sideslip";

const CESSNA_MANUAL: &str = "Cessna, Model 172 Skyhawk Series Service Manual, 1969 thru 1976, \
     D972-4-13, Revision 4 (1 March 2004), paragraph 18-8 on page 18-2 and figure 18-2 on page 18-7";

const WING_TWIST_METHOD: &str = "3° of washout, linear from the panels' break at y 2.75 m to the tip. The \
     manual puts all of it between the lift strut's station (2.553 m) and the tip rib; the break has \
     to fall on a strip's edge. It's the 1969 to 1976 airplane's manual, not the 172S's \
     (m7-wing-twist.md).";

const TAIL_INCIDENCE_METHOD: &str = "−3°30' over the whole half-tail. The legacy's was −1.5°, with no \
     source. It's the 1969 to 1976 airplane's manual, not the 172S's (m7-wing-twist.md).";

const REPORT_824_2412: &str = "NACA Report 824 (Abbott, von Doenhoff and Stivers, 1945), Appendix V, \
     page 136: NACA 2412 at R = 3.1 × 10⁶ (the circles), and past −8.26° the R = 5.7 × 10⁶ \
     squares, the only negative stall plotted. From 20.50° to 110°, the force along the chord: \
     SERI/STR-217-2559 (Ostowari and Naik, 1985), the NACA 4412, and NACA TN 3361, the NACA 0012";

const NACA_2412_METHOD: &str = "Digitized twice, at 300 and 400 dpi, under m7-strip-step1.md's \
     rules; the table holds pass A's lift symbols read in both passes, −18.32° to 20.50°. cm is \
     linear in α between the moment symbols read in both passes, held from the nearest where none \
     is on one side: Estimated at −18.32°, −16.43°, −15.39°, −14.56°, −14.34°, −13.25°, \
     −12.30°, −10.32°, −8.26° and 20.50°. cd is linear in cl along the drag polar's symbols read \
     in both passes, held at the polar's end where cl is past it: Estimated at −14.34°, −13.25°, \
     −12.30°, −10.32°, −8.26° and 15.82°, where holding understates the drag's rise before the \
     stall. From cl_max's angle, 15.82°, to 20.50°, and from cl_min's, −14.34°, to −18.32°, cd is \
     Viterna-Corrigan's drag anchored at that angle: Estimated. Past the last measured lift \
     point on each side: Viterna-Corrigan to ±90° with cd_max 2.01, a flat plate to ±180° with \
     cd_min 0.006431, and cm from the center of pressure, anchored there and blended linearly to \
     0.50 at ±90° and 0.75 at ±180°; sampled every 1° to 30°, every 2° to 90° and every 5° to \
     180°. At ±180° cl and cm are 0 and cd is cd_min. Between 20.50° and 110° that's changed, \
     Estimated (m7-strip-profile-revision.md, part A): to 26° the force along the chord runs \
     linearly from the table's own to −0.02, where the 4412's flow has let go, and the drag \
     follows; from 26° the drag is Viterna-Corrigan's started there, and to 90° the force along \
     the chord is the 4412's and the 0012's mean, linear between −0.02 at 26°, −0.025 at 45°, \
     −0.05 at 60° and −0.08 at 72.5° and 90°; it runs out linearly to the plate's by 110°. The \
     force square to the chord and cm stand. That the mean of a cambered and a symmetrical \
     section is the 2412's is an assumption.";

const REPORT_824_0009: &str = "NACA Report 824 (Abbott, von Doenhoff and Stivers, 1945), Appendix V, \
     page 132: NACA 0009 at R = 3.0 × 10⁶ (the circles)";

const NACA_0009_METHOD: &str = "Digitized twice, at 300 and 400 dpi, under m7-strip-step1.md's \
     rules; mirrored: the positive side's lift symbols read in both passes, 1.32° to 14.40°, and \
     their images, with cl and cm odd and cd even. The peak at 13.34° is out (ruling 3), so \
     cl_max is the group at 12.34°. cm is linear in α between the moment symbols read in both \
     passes and their images; none is held. cd is linear in cl along the drag polar's symbols \
     read in both passes and their images, |cl| 0.576 to 1.249; the two lowest symbols are read in \
     one pass each (ruling 1), so between ±0.576 cd is 0.007256, the images' value. From cl_max's \
     angle, 12.34°, to 14.40°, cd is Viterna-Corrigan's drag anchored there: Estimated. Past \
     ±14.40°: Viterna-Corrigan to ±90° with cd_max 2.01, a flat plate to ±180° with cd_min \
     0.007256, and cm from the center of pressure, anchored at ±14.40° and blended linearly to \
     0.50 at ±90° and 0.75 at ±180°; sampled every 1° to 30°, every 2° to 90° and every 5° to \
     180°. At ±180° cl and cm are 0 and cd is cd_min.";

/// Each control's provenance. The flaps' factor table and cl_max increment are Report 661's
/// (m7-strip-flaps.md), Published. The other controls' effect is measured on other flaps than the
/// trainer's (m7-strip-profile-revision.md, part B): Estimated.
fn control_provenance(control: StripControl) -> (&'static str, &'static str) {
    match control {
        StripControl::Trim => (
            "The legacy's trim (aerodynamics.rs)",
            "8° of the whole section's angle per unit command, with the elevator's sign",
        ),
        StripControl::Flaps => (FLAPS_SOURCE, FLAPS_METHOD),
        StripControl::Rudder => (RUDDER_SOURCE, PLAIN_FLAPS_METHOD),
        _ => (PLAIN_FLAPS_SOURCE, PLAIN_FLAPS_METHOD),
    }
}

const PLAIN_FLAPS_SOURCE: &str = "NACA ARR L4I11f (Garner, 1944; NTRS 19930092893), figure 4(a): a tail of \
     aspect ratio 3 with the NACA 0009 and a 0.30c plain flap, its gap 0.005c; and NACA ARR L5C01 (1945; \
     NTRS 19930092894), figure 2: the section with a 0.40c flap and the same gap. Glauert's thin-airfoil \
     flap theory for τ (m7-strip-step1.md, answer 5)";

const RUDDER_SOURCE: &str = "NACA ARR L4I11f (Garner, 1944; NTRS 19930092893), figure 4(a): a tail of \
     aspect ratio 3 with the NACA 0009 and a 0.30c plain flap, its gap 0.005c. Glauert's thin-airfoil flap \
     theory for τ (m7-strip-step1.md, answer 5). Its travel is the 172S's certified 16°10', parallel to the \
     waterline (EASA type certificate data sheet IM.A.051, issue 11, page 21, item 21; \
     m7-control-travels.md)";

const PLAIN_FLAPS_METHOD: &str = "The section's angle moves by k τ times the deflection, times the \
     large-deflection factor, with τ from the control's own chord fraction and k = 0.885. Two readers read \
     each chart (m7-control-factors-reads.json, m7-control-factors-second-read.json): the change of angle at \
     the same lift, over τ of the chart's own flap times the deflection. k is its least-squares slope through \
     the origin over 5° and 10°, and the factor is what's left over k, rounded to 0.01 and never over 1 \
     (m7-strip-profile-revision.md, part B). The elevator's case is a tail at 9° nose up and its chord's \
     place between 0.30c and 0.40c; the rudder's and the ailerons' is the 0.30c tail at 0°. The elevator's \
     0.89 at 22.5° is interpolated, not read. Estimated: the trainer's chords are 0.38, 0.28 and 0.26, the \
     ailerons' wing is cambered, and its gaps aren't known. The section's own moment takes the factor and \
     not k, which nobody has read for it.";

const FLAPS_SOURCE: &str = "NACA Report 661 (Abbott and Greenberg, \"Tests in the Variable-Density \
     Wind Tunnel of the N.A.C.A. 23012 Airfoil with Plain and Split Flaps\", 1939; NTRS \
     19930091736), Table I: the NACA 23012 with a 0.20c plain flap, upright, in the \
     variable-density tunnel at an effective Reynolds number of about 8 × 10⁶; its α_l0 are from \
     linear fits to the lift curves (footnote 8). Glauert's thin-airfoil flap theory for τ \
     (m7-strip-step1.md, answer 5)";

const FLAPS_METHOD: &str = "The section's angle moves by τ(0.26) times the deflection, times the \
     large-deflection factor. Table I's c_l_max and α_l0 at 0°, 5°, 10°, 15°, 20° and 30° were read in two \
     passes, from the same 1-bit scan rendered at 300 and 400 dpi, which agreed on all 12 values (D1), and a \
     second reader agreed on the 5° row's 1.83 and −3.6 (m7-strip-flaps-reads.json). The factor is the \
     frozen method's (m7-strip-step1.md, \"The large-deflection factor, normalized\"): s(δ) = α_l0(0) − \
     α_l0(δ), r(δ) = s(δ) / (0.550 δ), N₊ the least-squares slope through the origin over +5° and +10°, and \
     the table (0, 1), then min(1, r(δ) / N₊) at each deflection read: 1 at 5°, 10° and 15° (15° capped from \
     79/72), 31/32 at 20° and 37/48 at 30°. The cl_max increment is c_l_max(δ) − c_l_max(0), scaled by \
     τ(0.26) / τ(0.20). The code matched a hand computation made from the reads before any code (D2). That \
     the 23012's shift and increment carry over to the 2412 is an assumption. The report says its c_l_max \
     values \"may be somewhat conservative\" (p. 373); they're taken as printed. Disclosed: Table I's page \
     was looked at whole before the source was proposed, and its 30° row glanced at (m7-strip-flaps.md, \
     section 6).";

fn surface_inner_span() -> f64 {
    let root = wing_leading_edge(0.0, WING_ROOT_CHORD_M, -1.0);
    let brk = wing_leading_edge(WING_BREAK_Y_M, WING_ROOT_CHORD_M, -1.0);
    hypot(&[brk[1] - root[1], brk[2] - root[2]])
}

/// The control tables (m7-strip-step1.md, "The large-deflection factor, normalized", and "The
/// elevator's and rudder's tables"). The flaps' are Report 661's (m7-strip-flaps.md); the other
/// controls' are `factor_tables`'s.
fn tables() -> Tables {
    let (flaps, flaps_cl_max) = report_661_flaps();
    let factors = factor_tables();
    Tables {
        flaps,
        flaps_cl_max,
        aileron: factors.aileron,
        elevator: factors.elevator,
        rudder: factors.rudder,
    }
}

struct FactorTables {
    aileron: Vec<[f64; 2]>,
    elevator: Vec<[f64; 2]>,
    rudder: Vec<[f64; 2]>,
}

/// The small-deflection effect of the elevator, the rudder and the ailerons over thin-airfoil
/// theory's: k, the least-squares slope over 5° and 10° of the two charts
/// (m7-strip-profile-revision.md, part B).
const CONTROL_EFFECT: f64 = 0.885;

/// The ailerons', elevator's and rudder's large-deflection factors: what's left of the charts'
/// measured effect over `CONTROL_EFFECT`, never over 1, as (δ°, factor) and the same for both signs
/// (m7-strip-profile-revision.md, part B). The elevator's 22.5° is interpolated, so that its effect
/// rises all the way; every other point is read. The ends are the controls' travels, as `wing`,
/// `half_tail` and `fin` give them.
fn factor_tables() -> FactorTables {
    let both = |points: &[[f64; 2]]| {
        let side = |sign: f64| points.iter().map(move |&[deg, factor]| [sign * deg * DEG, factor]);
        side(-1.0).rev().chain([[0.0, 1.0]]).chain(side(1.0)).collect()
    };
    FactorTables {
        aileron: both(&[[10.0, 1.0], [15.0, 0.97], [20.0, 0.92]]),
        elevator: both(&[[10.0, 1.0], [15.0, 1.0], [20.0, 0.99], [22.5, 0.89], [25.0, 0.81]]),
        rudder: both(&[[10.0, 1.0], [15.0, 0.97], [RUDDER_TRAVEL_DEG, 0.96]]),
    }
}

/// The flaps' chord fraction, as `wing` gives it.
const FLAP_CHORD_FRACTION: f64 = 0.26;

/// NACA Report 661 (Abbott and Greenberg, 1939), Table I: the NACA 23012 with a 0.20c plain flap,
/// upright, at the flaps' deflections, as (δ°, c_l_max, α_l0°). Both passes read these digits and
/// a second reader agreed on the 5° row (m7-strip-flaps-reads.json; m7-strip-flaps.md, D1).
pub(crate) const REPORT_661_PLAIN_FLAP: [(f64, f64, f64); 6] = [
    (0.0, 1.74, -1.2),
    (5.0, 1.83, -3.6),
    (10.0, 1.92, -6.0),
    (15.0, 2.02, -9.1),
    (20.0, 2.11, -10.5),
    (30.0, 2.19, -12.3),
];

/// The flaps' large-deflection factor table and cl_max increment from Report 661's reads, by the
/// frozen method (m7-strip-step1.md, "The large-deflection factor, normalized"; m7-strip-flaps.md,
/// section 3), checked by D2 against the reads file's hand computation:
/// - s(δ) = α_l0(0) − α_l0(δ), and r(δ) = s(δ) / (0.550 δ);
/// - N₊, the least-squares slope through the origin of s against 0.550 δ over +5° and +10°;
/// - the table: (0, 1), then min(1, r(δ) / N₊) at each deflection read;
/// - the increment: (c_l_max(δ) − c_l_max(0)) × τ(the flaps' cf) / τ(0.20), from (0, 0).
pub(crate) fn report_661_flaps() -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    const TAU_REFERENCE: f64 = 0.550;
    let rows = &REPORT_661_PLAIN_FLAP;
    let (zero_lift, cl_max_zero) = (rows[0].2, rows[0].1);
    let shift = |row: &(f64, f64, f64)| zero_lift - row.2;
    let (mut sx, mut xx) = (0.0, 0.0);
    for row in rows.iter().filter(|row| row.0 == 5.0 || row.0 == 10.0) {
        let x = TAU_REFERENCE * row.0;
        sx += shift(row) * x;
        xx += x * x;
    }
    let normalizer = sx / xx;
    let factor = rows
        .iter()
        .map(|row| {
            if row.0 == 0.0 {
                [0.0, 1.0]
            } else {
                [row.0 * DEG, (shift(row) / (TAU_REFERENCE * row.0) / normalizer).min(1.0)]
            }
        })
        .collect();
    let scale = glauert_tau(FLAP_CHORD_FRACTION) / glauert_tau(0.20);
    let increment = rows.iter().map(|row| [row.0 * DEG, (row.1 - cl_max_zero) * scale]).collect();
    (factor, increment)
}

/// A polar from its rows: α in degrees, cl, cd and cm about the quarter chord.
fn polar(id: &str, reynolds_number: f64, rows: &[[f64; 4]]) -> SectionPolarDefinition {
    SectionPolarDefinition {
        id: id.into(),
        reynolds_number,
        alpha_rad: rows.iter().map(|r| r[0] * DEG).collect(),
        cl: rows.iter().map(|r| r[1]).collect(),
        cd: rows.iter().map(|r| r[2]).collect(),
        cm_quarter_chord: rows.iter().map(|r| r[3]).collect(),
    }
}

fn polars() -> Vec<SectionPolarDefinition> {
    vec![polar("naca-2412", 3.1e6, &NACA_2412), polar("naca-0009", 3.0e6, &NACA_0009)]
}

/// The rule in item 4, applied once to the 2412's table: the smallest multiple of 0.25° at which
/// the table's cl at (α_max − margin) is at most cl_max × (53 / 60.5)². cl_max is 1.555992 at
/// 15.824082°, so the limit is 1.194121; the table's cl is 1.218999 at 6.0° below and 1.193432
/// at 6.25°.
fn warning_margin() -> f64 {
    25.0 * 0.25 * DEG
}

// The polars' rows: (α in degrees, cl, cd, cm_c/4), each with where it comes from. The measured
// rows are the lift charts' symbols read in both passes, with pass A's α and cl; cm and cd at each
// follow the merge rule (m7-strip-step1.md, "The lead's answers to the draft's questions", answer
// 1, and question 8). Past α_s, the last measured lift point on each side: Viterna-Corrigan to
// ±90° with cd_max 2.01, a flat plate to ±180°, and cm from the center of pressure, anchored at
// α_s and blended linearly to 0.50 at ±90° and 0.75 at ±180°. Sampled every 1° to 30°, every 2°
// to 90° and every 5° to 180°. At ±180° cl and cm are 0 and cd the plate's cd_min, so the ends
// match to the bit (the formulas give under 3 × 10⁻¹⁶ there). The 2412's cl and cd between
// 20.499168° and 110° are the revision's (m7-strip-profile-revision.md, part A; printed by
// m7-strip-runs/88-revision-table.py).

/// NACA 2412, Report 824 page 136, R = 3.1 × 10⁶ (the circles); past −8.26° the R = 5.7 × 10⁶
/// squares, the only negative stall plotted. α_s is −18.322211° and 20.499168°; cl_min is at
/// −14.337008° and cl_max at 15.824082°. The plate's cd_min is 0.006431.
const NACA_2412: [[f64; 4]; 142] = [
    [-180.0, 0.0, 0.006431, 0.0], // the flat plate's end: cl and cm 0, cd its cd_min
    [-175.0, 0.17451641855526503, 0.02165035755254166, 0.08542881855664679], // the flat plate
    [-170.0, 0.34373024404229685, 0.06684599773229911, 0.16533250595719315], // the flat plate
    [-165.0, 0.5025000000000005, 0.14064467388250826, 0.23914882195567166], // the flat plate
    [-160.0, 0.6460015477349722, 0.24080405057227633, 0.30640121036131585], // the flat plate
    [-155.0, 0.7698746653345729, 0.36428083582397514, 0.36670207324370013], // the flat plate
    [-150.0, 0.8703555308033606, 0.5073232499999997, 0.4197548437499998], // the flat plate
    [-145.0, 0.9443910838898377, 0.665585021728566, 0.46535485254197906], // the flat plate
    [-140.0, 0.989731791777269, 0.8342574471600231, 0.503389012619248], // the flat plate
    [-135.0, 1.005, 1.0082155, 0.5338343745149496], // the flat plate
    [-130.0, 0.989731791777269, 1.1821735528399768, 0.5567556271414837], // the flat plate
    [-125.0, 0.9443910838898378, 1.350845978271433, 0.5723016378610563], // the flat plate
    [-120.0, 0.8703555308033605, 1.50910775, 0.5807011379832188], // the flat plate
    [-115.0, 0.7698746653345727, 1.6521501641760252, 0.5822576666010522], // the flat plate
    [-110.0, 0.6460015477349719, 1.775626949427724, 0.5773438866527275], // the flat plate
    [-105.0, 0.5025000000000002, 1.8757863261174919, 0.5663953829218973], // the flat plate
    [-100.0, 0.34373024404229696, 1.9495850022677006, 0.5499040432990303], // the flat plate
    [-95.0, 0.17451641855526512, 1.9947806424474581, 0.5284111132071934], // the flat plate
    [-90.0, -1.2307700331430898e-16, 2.01, 0.5025], // Viterna-Corrigan from α_s; x_cp blended
    [-88.0, -0.07020595793004139, 2.0034651651520385, 0.48402888912329184], // Viterna-Corrigan from α_s; x_cp blended
    [-86.0, -0.1402720198618947, 1.9920509773880797, 0.46508808184063566], // Viterna-Corrigan from α_s; x_cp blended
    [-84.0, -0.2098590470615986, 1.9757981326779355, 0.44574949575588213], // Viterna-Corrigan from α_s; x_cp blended
    [-82.0, -0.2786317316881341, 1.9547709368017552, 0.42608409783586715], // Viterna-Corrigan from α_s; x_cp blended
    [-80.0, -0.3462602604622687, 1.9290570101833855, 0.40616176483998284], // Viterna-Corrigan from α_s; x_cp blended
    [-78.0, -0.4124219646902947, 1.898766879070752, 0.3860511494707334], // Viterna-Corrigan from α_s; x_cp blended
    [-76.0, -0.4768029497507926, 1.86403345503298, 0.36581955253410436], // Viterna-Corrigan from α_s; x_cp blended
    [-74.0, -0.5390996976645733, 1.8250114052882085, 0.3455328012642855], // Viterna-Corrigan from α_s; x_cp blended
    [-72.0, -0.5990206369818651, 1.7818764169080323, 0.3252551338294391], // Viterna-Corrigan from α_s; x_cp blended
    [-70.0, -0.6562876749586929, 1.7348243584617011, 0.3050490898902121], // Viterna-Corrigan from α_s; x_cp blended
    [-68.0, -0.7106376878845878, 1.6840703431630388, 0.28497540692610135], // Viterna-Corrigan from α_s; x_cp blended
    [-66.0, -0.7618239665035936, 1.6298476980631509, 0.2650929218712058], // Viterna-Corrigan from α_s; x_cp blended
    [-64.0, -0.8096176147897237, 1.5724068442899501, 0.2454584774032174], // Viterna-Corrigan from α_s; x_cp blended
    [-62.0, -0.853808901963858, 1.5120140937691509, 0.22612683199836925], // Viterna-Corrigan from α_s; x_cp blended
    [-60.0, -0.8942085696634599, 1.448950368268608, 0.2071505725878127], // Viterna-Corrigan from α_s; x_cp blended
    [-58.0, -0.9306490987264664, 1.3835098469865745, 0.18858002831015708], // Viterna-Corrigan from α_s; x_cp blended
    [-56.0, -0.9629859433034482, 1.315998549252952, 0.17046318342656144], // Viterna-Corrigan from α_s; x_cp blended
    [-54.0, -0.9910987442175162, 1.2467328592290874, 0.15284558691488587], // Viterna-Corrigan from α_s; x_cp blended
    [-52.0, -1.0148925390056767, 1.176037999774621, 0.1357702555397335], // Viterna-Corrigan from α_s; x_cp blended
    [-50.0, -1.0342989934119977, 1.1042464628979682, 0.11927756623623881], // Viterna-Corrigan from α_s; x_cp blended
    [-48.0, -1.04927768901198, 1.031696404418964, 0.10340513234578975], // Viterna-Corrigan from α_s; x_cp blended
    [-46.0, -1.0598175152384284, 0.9587300106470075, 0.0881876564516374], // Viterna-Corrigan from α_s; x_cp blended
    [-44.0, -1.0659382330172864, 0.885691845014865, 0.07365675005665445], // Viterna-Corrigan from α_s; x_cp blended
    [-42.0, -1.0676923040462845, 0.8129271827064269, 0.05984070678166163], // Viterna-Corrigan from α_s; x_cp blended
    [-40.0, -1.0651671183966038, 0.7407803413757446, 0.04676421060953222], // Viterna-Corrigan from α_s; x_cp blended
    [-38.0, -1.0584878098054162, 0.669593016074234, 0.03444795311891476], // Viterna-Corrigan from α_s; x_cp blended
    [-36.0, -1.0478209327736208, 0.599702626482997, 0.022908122290468624], // Viterna-Corrigan from α_s; x_cp blended
    [-34.0, -1.033379404891079, 0.5314406844878397, 0.012155708102120001], // Viterna-Corrigan from α_s; x_cp blended
    [-32.0, -1.0154293195313588, 0.4651311900360442, 0.002195543001863701], // Viterna-Corrigan from α_s; x_cp blended
    [-30.0, -0.9942995564651795, 0.4010890630767827, -0.00697504805360292], // Viterna-Corrigan from α_s; x_cp blended
    [-29.0, -0.9826655298196103, 0.37001381592957083, -0.011267602156957778], // Viterna-Corrigan from α_s; x_cp blended
    [-28.0, -0.9703956472450996, 0.3396186192118819, -0.015368184604756781], // Viterna-Corrigan from α_s; x_cp blended
    [-27.0, -0.9575559224033747, 0.3099396137230721, -0.019280250393582016], // Viterna-Corrigan from α_s; x_cp blended
    [-26.0, -0.9442202475704677, 0.2810120964713464, -0.023008272010587846], // Viterna-Corrigan from α_s; x_cp blended
    [-25.0, -0.9304716927112042, 0.2528704779324515, -0.02655791786319366], // Viterna-Corrigan from α_s; x_cp blended
    [-24.0, -0.9164041353043819, 0.2255482403796279, -0.0299362755174112], // Viterna-Corrigan from α_s; x_cp blended
    [-23.0, -0.9021243220666755, 0.19907789733550993, -0.03315213338346141], // Viterna-Corrigan from α_s; x_cp blended
    [-22.0, -0.8877545004923251, 0.1734909541953006, -0.03621633944549003], // Viterna-Corrigan from α_s; x_cp blended
    [-21.0, -0.8734358106520173, 0.1488178700691256, -0.03914226271530159], // Viterna-Corrigan from α_s; x_cp blended
    [-20.0, -0.8593327038567966, 0.12508802088998489, -0.04194639336059057], // Viterna-Corrigan from α_s; x_cp blended
    [-19.0, -0.8456387670313399, 0.10232966383218474, -0.04464913259375242], // Viterna-Corrigan from α_s; x_cp blended
    [-18.322211, -0.836705, 0.08747048800258854, -0.046436], // measured cl; cm held, cd Viterna-Corrigan's from cl_min's angle
    [-16.430791, -0.915477, 0.048499019179400124, -0.046436], // measured cl; cm held, cd Viterna-Corrigan's from cl_min's angle
    [-15.39167, -1.015928, 0.028696326455846702, -0.046436], // measured cl; cm held, cd Viterna-Corrigan's from cl_min's angle
    [-14.55712, -1.031697, 0.013640328719412745, -0.046436], // measured cl; cm held, cd Viterna-Corrigan's from cl_min's angle
    [-14.337008, -1.073749, 0.009797, -0.046436],            // measured cl; cm held, cd held
    [-13.24949, -1.041138, 0.009797, -0.046436],             // measured cl; cm held, cd held
    [-12.296862, -1.009592, 0.009797, -0.046436],            // measured cl; cm held, cd held
    [-10.31635, -0.827774, 0.009797, -0.046436],             // measured cl; cm held, cd held
    [-8.26375, -0.630925, 0.009797, -0.046436],              // measured cl; cm held, cd held
    [-6.219157, -0.374773, 0.008079268495428097, -0.04636532355379442], // measured
    [-2.02988, 0.042204, 0.006870293101578444, -0.0424253203349503], // measured
    [-0.196717, 0.244967, 0.0064985556341140074, -0.04207533630349962], // measured
    [1.970272, 0.458867, 0.006465256091434313, -0.041513431076743657], // measured
    [4.106363, 0.63942, 0.00673650598516028, -0.037321782047104596], // measured
    [6.091557, 0.847637, 0.009064636960740408, -0.038116320382118575], // measured
    [8.023565, 1.034861, 0.01121799970077952, -0.0390435297238046], // measured
    [10.070409, 1.244191, 0.013557108823441053, -0.037216407975198686], // measured
    [12.287994, 1.40882, 0.017803153635310875, -0.030868612172104678], // measured
    [14.256444, 1.510736, 0.022892543076371938, -0.026395907539286962], // measured
    [15.824082, 1.555992, 0.023284, -0.04508907631133863],   // measured cl; cd held
    [16.157253, 1.536296, 0.029684516422685103, -0.049061946153070725], // measured cl; cd Viterna-Corrigan's from cl_max's angle
    [16.377351, 1.502311, 0.033978199019991134, -0.05168648642345906], // measured cl; cd Viterna-Corrigan's from cl_max's angle
    [18.457453, 1.209713, 0.07707678512364567, -0.07635298284000548], // measured cl; cd Viterna-Corrigan's from cl_max's angle
    [20.499168, 1.140355, 0.12365878863153941, -0.098036], // measured cl; cm held, cd Viterna-Corrigan's from cl_max's angle
    [21.0, 1.1394386375947676, 0.1594011017183767, -0.0994159831424286], // the pull let go
    [22.0, 1.138751333897176, 0.2318462785469409, -0.10233149822473105], // the pull let go
    [23.0, 1.1393087061864873, 0.30575466453392836, -0.10544924877984145], // the pull let go
    [24.0, 1.140822794696436, 0.3811574072003562, -0.10875758954714489], // the pull let go
    [25.0, 1.1430481192241508, 0.45808731563228344, -0.1122464936019816], // the pull let go
    [26.0, 1.145773750724794, 0.5365791585423161, -0.11590722847750651], // the pull let go
    [27.0, 1.149093283258098, 0.5627503979005203, -0.11973210391298988], // Viterna-Corrigan from 26°, the measured pull
    [28.0, 1.1525945978845447, 0.5895979280631385, -0.12371427332069528], // Viterna-Corrigan from 26°, the measured pull
    [29.0, 1.1561383799441014, 0.6170882394291685, -0.12784757600466493], // Viterna-Corrigan from 26°, the measured pull
    [30.0, 1.1596019344250719, 0.6451870039746153, -0.13212641062360173], // Viterna-Corrigan from 26°, the measured pull
    [32.0, 1.1658663717049678, 0.703068735396033, -0.14110047189973263], // Viterna-Corrigan from 26°, the measured pull
    [34.0, 1.1706560509007444, 0.7629537114482188, -0.15059938581009794], // Viterna-Corrigan from 26°, the measured pull
    [36.0, 1.1733880442100195, 0.8245421459545131, -0.16059013018608823], // Viterna-Corrigan from 26°, the measured pull
    [38.0, 1.1735952549339441, 0.8875253137725915, -0.17104231613212403], // Viterna-Corrigan from 26°, the measured pull
    [40.0, 1.17090335492602, 0.9515870321995301, -0.18192718376537212], // Viterna-Corrigan from 26°, the measured pull
    [42.0, 1.1650143776193027, 1.0164051806620282, -0.1932168733313419], // Viterna-Corrigan from 26°, the measured pull
    [44.0, 1.1556948139691634, 1.0816532517013053, -0.20488388517494419], // Viterna-Corrigan from 26°, the measured pull
    [46.0, 1.143776406725454, 1.1460269669726402, -0.21690067231906174], // Viterna-Corrigan from 26°, the measured pull
    [48.0, 1.1292305394471571, 1.2093032727413953, -0.22923932831692245], // Viterna-Corrigan from 26°, the measured pull
    [50.0, 1.1109897122019132, 1.27216851995649, -0.24187134514219333], // Viterna-Corrigan from 26°, the measured pull
    [52.0, 1.0890009275388002, 1.3343010856527546, -0.2547674237819198], // Viterna-Corrigan from 26°, the measured pull
    [54.0, 1.063247489486158, 1.3953825568469491, -0.2678973254548966], // Viterna-Corrigan from 26°, the measured pull
    [56.0, 1.0337463166202183, 1.4550993021995213, -0.2812297549345098], // Viterna-Corrigan from 26°, the measured pull
    [58.0, 1.0005456508927688, 1.5131440236482236, -0.2947322698956675], // Viterna-Corrigan from 26°, the measured pull
    [60.0, 0.9637230462640194, 1.569217280554333, -0.3083712119007496], // Viterna-Corrigan from 26°, the measured pull
    [62.0, 0.9246785418291132, 1.6223404206990828, -0.32211165582865314], // Viterna-Corrigan from 26°, the measured pull
    [64.0, 0.8822944905506388, 1.6730139302310134, -0.3359173753909091], // Viterna-Corrigan from 26°, the measured pull
    [66.0, 0.8367211452809179, 1.7209730509932128, -0.3497508229741047], // Viterna-Corrigan from 26°, the measured pull
    [68.0, 0.7881313164682381, 1.7659663325074768, -0.3635731224692067], // Viterna-Corrigan from 26°, the measured pull
    [70.0, 0.7367188599881758, 1.8077569066917951, -0.3773440740443294], // Viterna-Corrigan from 26°, the measured pull
    [72.0, 0.682697173077726, 1.8461236938304184, -0.39102217002165746], // Viterna-Corrigan from 26°, the measured pull
    [74.0, 0.6228371435139414, 1.8818548281676684, -0.40456462115515335], // Viterna-Corrigan from 26°, the measured pull
    [76.0, 0.5596178541400079, 1.9138193798958876, -0.41792739269000545], // Viterna-Corrigan from 26°, the measured pull
    [78.0, 0.49446049370722017, 1.9414749790630381, -0.4310652496293087], // Viterna-Corrigan from 26°, the measured pull
    [80.0, 0.4276585778422983, 1.9646706788691, -0.4439318106465611], // Viterna-Corrigan from 26°, the measured pull
    [82.0, 0.3595175996196884, 1.9832769202519616, -0.45647961007013765], // Viterna-Corrigan from 26°, the measured pull
    [84.0, 0.29035339222247386, 1.9971862154440039, -0.468660167331929], // Viterna-Corrigan from 26°, the measured pull
    [86.0, 0.22049047448931414, 2.0063137263594446, -0.48042406321944836], // Viterna-Corrigan from 26°, the measured pull
    [88.0, 0.15026038357286806, 2.010597734553189, -0.49172102220025693], // Viterna-Corrigan from 26°, the measured pull
    [90.0, 0.08000000000000013, 2.01, -0.5025], // Viterna-Corrigan from 26°, the measured pull
    [95.0, -0.11474791773095644, 2.000009708705525, -0.5284111132071934], // the flat plate, the pull running out by 110°
    [100.0, -0.30435451491965615, 1.9565280056970902, -0.5499040432990303], // the flat plate, the pull running out by 110°
    [105.0, -0.483208408181352, 1.8809554925660097, -0.5663953829218973], // the flat plate, the pull running out by 110°
    [110.0, -0.6460015477349719, 1.775626949427724, -0.5773438866527275], // the flat plate
    [115.0, -0.7698746653345727, 1.6521501641760252, -0.5822576666010522], // the flat plate
    [120.0, -0.8703555308033605, 1.50910775, -0.5807011379832188], // the flat plate
    [125.0, -0.9443910838898378, 1.350845978271433, -0.5723016378610563], // the flat plate
    [130.0, -0.989731791777269, 1.1821735528399768, -0.5567556271414837], // the flat plate
    [135.0, -1.005, 1.0082155, -0.5338343745149496], // the flat plate
    [140.0, -0.989731791777269, 0.8342574471600231, -0.503389012619248], // the flat plate
    [145.0, -0.9443910838898377, 0.665585021728566, -0.46535485254197906], // the flat plate
    [150.0, -0.8703555308033606, 0.5073232499999997, -0.4197548437499998], // the flat plate
    [155.0, -0.7698746653345729, 0.36428083582397514, -0.36670207324370013], // the flat plate
    [160.0, -0.6460015477349722, 0.24080405057227633, -0.30640121036131585], // the flat plate
    [165.0, -0.5025000000000005, 0.14064467388250826, -0.23914882195567166], // the flat plate
    [170.0, -0.34373024404229685, 0.06684599773229911, -0.16533250595719315], // the flat plate
    [175.0, -0.17451641855526503, 0.02165035755254166, -0.08542881855664679], // the flat plate
    [180.0, 0.0, 0.006431, 0.0],                   // the flat plate's end: cl and cm 0, cd its cd_min
];

/// NACA 0009, Report 824 page 132, R = 3.0 × 10⁶ (the circles), mirrored: the positive side's
/// symbols and their images, cl and cm odd and cd even, to the bit. The peak at 13.34° is out
/// (ruling 3); cl_max is the group at 12.336902°, and α_s is ±14.398653°. The plate's cd_min is
/// 0.007256.
const NACA_0009: [[f64; 4]; 152] = [
    [-180.0, 0.0, 0.007256, 0.0], // the flat plate's end: cl and cm 0, cd its cd_min
    [-175.0, 0.17451641855526503, 0.0224690907506592, 0.0854635061330328], // the flat plate
    [-170.0, 0.34373024404229685, 0.0676461209383733, 0.1653981164828305], // the flat plate
    [-165.0, 0.5025000000000005, 0.14141440936156938, 0.23924013213143805], // the flat plate
    [-160.0, 0.6460015477349722, 0.24153254390506293, 0.3065119478698009], // the flat plate
    [-155.0, 0.7698746653345729, 0.3649584857129708, 0.36682537885151734], // the flat plate
    [-150.0, 0.8703555308033606, 0.5079419999999998, 0.41988374999999983], // the flat plate
    [-145.0, 0.9443910838898377, 0.6661386050376881, 0.46548274348515156], // the flat plate
    [-140.0, 0.989731791777269, 0.834741577033311, 0.5035100319963701], // the flat plate
    [-135.0, 1.005, 1.008628, 0.5339437550951645], // the flat plate
    [-130.0, 0.989731791777269, 1.1825144229666893, 0.5568499210765703], // the flat plate
    [-125.0, 0.9443910838898378, 1.351117394962311, 0.5723788363114685], // the flat plate
    [-120.0, 0.8703555308033605, 1.509314, 0.5807606772297288], // the flat plate
    [-115.0, 0.7698746653345727, 1.6522975142870293, 0.5823003266666015], // the flat plate
    [-110.0, 0.6460015477349719, 1.7757234560949373, 0.5773715964481], // the flat plate
    [-105.0, 0.5025000000000002, 1.875841590638431, 0.5664109525050792], // the flat plate
    [-100.0, 0.34373024404229696, 1.9496098790616263, 0.549910848537788], // the flat plate
    [-95.0, 0.17451641855526512, 1.9947869092493407, 0.5284127606536014], // the flat plate
    [-90.0, -1.2307700331430898e-16, 2.01, 0.5025], // Viterna-Corrigan from α_s; x_cp blended
    [-88.0, -0.07019365798455407, 2.004847442484242, 0.4919562770053061], // Viterna-Corrigan from α_s; x_cp blended
    [-86.0, -0.14022279001729, 1.9948138479604813, 0.4808690700940487], // Viterna-Corrigan from α_s; x_cp blended
    [-84.0, -0.20974816660642487, 1.9799382303583304, 0.4692814313583587], // Viterna-Corrigan from α_s; x_cp blended
    [-82.0, -0.27843432673276114, 1.9602832175188527, 0.45723638313761433], // Viterna-Corrigan from α_s; x_cp blended
    [-80.0, -0.34595123859042587, 1.9359347580722337, 0.44477683490202097], // Viterna-Corrigan from α_s; x_cp blended
    [-78.0, -0.41197594539789795, 1.907001714654984, 0.4319455025339089], // Viterna-Corrigan from α_s; x_cp blended
    [-76.0, -0.47619418926789814, 1.873615345433916, 0.41878483040094155], // Viterna-Corrigan from α_s; x_cp blended
    [-74.0, -0.5383020065932568, 1.8359286764483718, 0.40533691657593324], // Viterna-Corrigan from α_s; x_cp blended
    [-72.0, -0.5980072889684581, 1.7941157678141908, 0.3916434415245579], // Viterna-Corrigan from α_s; x_cp blended
    [-70.0, -0.6550313043424407, 1.7483708773501032, 0.3777456005549478], // Viterna-Corrigan from α_s; x_cp blended
    [-68.0, -0.7091101739121616, 1.6989075256871002, 0.36368404030248747], // Viterna-Corrigan from α_s; x_cp blended
    [-66.0, -0.7599963012510148, 1.645957467401459, 0.3494987995098254], // Viterna-Corrigan from α_s; x_cp blended
    [-64.0, -0.8074597513648998, 1.5897695731700858, 0.33522925435758144], // Viterna-Corrigan from α_s; x_cp blended
    [-62.0, -0.8512895788404433, 1.530608628380497, 0.32091406860736255], // Viterna-Corrigan from α_s; x_cp blended
    [-60.0, -0.8912951060750414, 1.4687540540350092, 0.30659114883831845], // Viterna-Corrigan from α_s; x_cp blended
    [-58.0, -0.9273071548682964, 1.4044985561674483, 0.29229760509545333], // Viterna-Corrigan from α_s; x_cp blended
    [-56.0, -0.9591792375643639, 1.3381467103392244, 0.27806971732782726], // Viterna-Corrigan from α_s; x_cp blended
    [-54.0, -0.9867887176837834, 1.2700134880981375, 0.263942908085417], // Viterna-Corrigan from α_s; x_cp blended
    [-52.0, -1.0100379548839602, 1.2004227325662777, 0.24995172207593144], // Viterna-Corrigan from α_s; x_cp blended
    [-50.0, -1.0288554555901694, 1.129705590571505, 0.2361298133733656], // Viterna-Corrigan from α_s; x_cp blended
    [-48.0, -1.0431970594017914, 1.0581989089489887, 0.22250994134197535], // Viterna-Corrigan from α_s; x_cp blended
    [-46.0, -1.0530472033751344, 0.9862436028141481, 0.20912397672732863], // Viterna-Corrigan from α_s; x_cp blended
    [-44.0, -1.0584203229763227, 0.9141830037452098, 0.19600291992212582], // Viterna-Corrigan from α_s; x_cp blended
    [-42.0, -1.059362472113832, 0.8423611959117897, 0.18317693421777975], // Viterna-Corrigan from α_s; x_cp blended
    [-40.0, -1.0559532786558936, 0.7711213482449967, 0.17067539802607362], // Viterna-Corrigan from α_s; x_cp blended
    [-38.0, -1.048308401670825, 0.7008040507641792, 0.1585269817923603], // Viterna-Corrigan from α_s; x_cp blended
    [-36.0, -1.0365827310927767, 0.6317456631555567, 0.14675975793498075], // Viterna-Corrigan from α_s; x_cp blended
    [-34.0, -1.0209746840981824, 0.5642766836386798, 0.13540135614909826], // Viterna-Corrigan from α_s; x_cp blended
    [-32.0, -1.001732129627524, 0.49872014605819753, 0.12447918267476096], // Viterna-Corrigan from α_s; x_cp blended
    [-30.0, -0.9791607555817514, 0.4353900530013182, 0.11402073215287864], // Viterna-Corrigan from α_s; x_cp blended
    [-29.0, -0.9667409674472857, 0.4046552036201517, 0.10897412599794808], // Viterna-Corrigan from α_s; x_cp blended
    [-28.0, -0.9536361579415462, 0.374589852566239, 0.10405403716492574], // Viterna-Corrigan from α_s; x_cp blended
    [-27.0, -0.9399071207993105, 0.34523004016475173, 0.09926416167789918], // Viterna-Corrigan from α_s; x_cp blended
    [-26.0, -0.925621717117345, 0.31661096619458834, 0.09460832843133822], // Viterna-Corrigan from α_s; x_cp blended
    [-25.0, -0.9108560121090674, 0.28876694717668405, 0.09009054060303184], // Viterna-Corrigan from α_s; x_cp blended
    [-24.0, -0.8956957020316729, 0.2617313747325824, 0.08571502743408693], // Viterna-Corrigan from α_s; x_cp blended
    [-23.0, -0.8802379200839731, 0.2355366750639486, 0.08148630952463926], // Viterna-Corrigan from α_s; x_cp blended
    [-22.0, -0.8645935423513833, 0.2102142696023432, 0.0774092819394814], // Viterna-Corrigan from α_s; x_cp blended
    [-21.0, -0.8488901609853705, 0.18579453687715242, 0.07348932105430704], // Viterna-Corrigan from α_s; x_cp blended
    [-20.0, -0.8332759586646423, 0.1623067756480852, 0.06973242344618012], // Viterna-Corrigan from α_s; x_cp blended
    [-19.0, -0.8179248169150029, 0.13977916934711304, 0.06614538862874497], // Viterna-Corrigan from α_s; x_cp blended
    [-18.0, -0.8030431386584074, 0.11823875187312997, 0.06273606267803891], // Viterna-Corrigan from α_s; x_cp blended
    [-17.0, -0.7888790913981694, 0.09771137478096914, 0.05951366781704743], // Viterna-Corrigan from α_s; x_cp blended
    [-16.0, -0.7757353306282795, 0.07822167590470981, 0.05648925556193058], // Viterna-Corrigan from α_s; x_cp blended
    [-15.0, -0.7639868281434872, 0.059793049453469485, 0.05367634108849063], // Viterna-Corrigan from α_s; x_cp blended
    [-14.398653, -0.757786, 0.04923122792279973, 0.05209350937577908], // measured cl; cd Viterna-Corrigan's from cl_min's angle
    [-12.336902, -1.248635, 0.016054908129771683, 0.0021764259446002635], // measured
    [-11.273561, -1.179843, 0.014525448506610084, 0.0006707521200000407], // measured
    [-10.147101, -1.0875, 0.012472377074152656, -0.00017650665404099784], // measured
    [-8.346748, -0.881828, 0.00967418494735351, 3.4291992960439825e-05], // measured
    [-7.339111, -0.786901, 0.008740321323822284, -0.0006091343545322503], // measured
    [-6.363901, -0.663858, 0.007912125758685879, -0.0013287293898957577], // measured
    [-5.348004, -0.548532, 0.007256, -0.0010629611404763622],          // measured
    [-4.171613, -0.430997, 0.007256, -0.0005524115799748802],          // measured
    [-3.146469, -0.333284, 0.007256, -0.000894801480416277],           // measured
    [-2.206213, -0.244835, 0.007256, -0.0012580982877552801],          // measured
    [-1.324881, -0.107448, 0.007256, -0.0007984053261480791],          // measured
    [1.324881, 0.107448, 0.007256, 0.0007984053261480791],             // measured
    [2.206213, 0.244835, 0.007256, 0.0012580982877552801],             // measured
    [3.146469, 0.333284, 0.007256, 0.000894801480416277],              // measured
    [4.171613, 0.430997, 0.007256, 0.0005524115799748802],             // measured
    [5.348004, 0.548532, 0.007256, 0.0010629611404763622],             // measured
    [6.363901, 0.663858, 0.007912125758685879, 0.0013287293898957577], // measured
    [7.339111, 0.786901, 0.008740321323822284, 0.0006091343545322503], // measured
    [8.346748, 0.881828, 0.00967418494735351, -3.4291992960439825e-05], // measured
    [10.147101, 1.0875, 0.012472377074152656, 0.00017650665404099784], // measured
    [11.273561, 1.179843, 0.014525448506610084, -0.0006707521200000407], // measured
    [12.336902, 1.248635, 0.016054908129771683, -0.0021764259446002635], // measured
    [14.398653, 0.757786, 0.04923122792279973, -0.05209350937577908], // measured cl; cd Viterna-Corrigan's from cl_max's angle
    [15.0, 0.7639868281434872, 0.059793049453469485, -0.05367634108849063], // Viterna-Corrigan from α_s; x_cp blended
    [16.0, 0.7757353306282795, 0.07822167590470981, -0.05648925556193058], // Viterna-Corrigan from α_s; x_cp blended
    [17.0, 0.7888790913981694, 0.09771137478096914, -0.05951366781704743], // Viterna-Corrigan from α_s; x_cp blended
    [18.0, 0.8030431386584074, 0.11823875187312997, -0.06273606267803891], // Viterna-Corrigan from α_s; x_cp blended
    [19.0, 0.8179248169150029, 0.13977916934711304, -0.06614538862874497], // Viterna-Corrigan from α_s; x_cp blended
    [20.0, 0.8332759586646423, 0.1623067756480852, -0.06973242344618012], // Viterna-Corrigan from α_s; x_cp blended
    [21.0, 0.8488901609853705, 0.18579453687715242, -0.07348932105430704], // Viterna-Corrigan from α_s; x_cp blended
    [22.0, 0.8645935423513833, 0.2102142696023432, -0.0774092819394814], // Viterna-Corrigan from α_s; x_cp blended
    [23.0, 0.8802379200839731, 0.2355366750639486, -0.08148630952463926], // Viterna-Corrigan from α_s; x_cp blended
    [24.0, 0.8956957020316729, 0.2617313747325824, -0.08571502743408693], // Viterna-Corrigan from α_s; x_cp blended
    [25.0, 0.9108560121090674, 0.28876694717668405, -0.09009054060303184], // Viterna-Corrigan from α_s; x_cp blended
    [26.0, 0.925621717117345, 0.31661096619458834, -0.09460832843133822], // Viterna-Corrigan from α_s; x_cp blended
    [27.0, 0.9399071207993105, 0.34523004016475173, -0.09926416167789918], // Viterna-Corrigan from α_s; x_cp blended
    [28.0, 0.9536361579415462, 0.374589852566239, -0.10405403716492574], // Viterna-Corrigan from α_s; x_cp blended
    [29.0, 0.9667409674472857, 0.4046552036201517, -0.10897412599794808], // Viterna-Corrigan from α_s; x_cp blended
    [30.0, 0.9791607555817514, 0.4353900530013182, -0.11402073215287864], // Viterna-Corrigan from α_s; x_cp blended
    [32.0, 1.001732129627524, 0.49872014605819753, -0.12447918267476096], // Viterna-Corrigan from α_s; x_cp blended
    [34.0, 1.0209746840981824, 0.5642766836386798, -0.13540135614909826], // Viterna-Corrigan from α_s; x_cp blended
    [36.0, 1.0365827310927767, 0.6317456631555567, -0.14675975793498075], // Viterna-Corrigan from α_s; x_cp blended
    [38.0, 1.048308401670825, 0.7008040507641792, -0.1585269817923603], // Viterna-Corrigan from α_s; x_cp blended
    [40.0, 1.0559532786558936, 0.7711213482449967, -0.17067539802607362], // Viterna-Corrigan from α_s; x_cp blended
    [42.0, 1.059362472113832, 0.8423611959117897, -0.18317693421777975], // Viterna-Corrigan from α_s; x_cp blended
    [44.0, 1.0584203229763227, 0.9141830037452098, -0.19600291992212582], // Viterna-Corrigan from α_s; x_cp blended
    [46.0, 1.0530472033751344, 0.9862436028141481, -0.20912397672732863], // Viterna-Corrigan from α_s; x_cp blended
    [48.0, 1.0431970594017914, 1.0581989089489887, -0.22250994134197535], // Viterna-Corrigan from α_s; x_cp blended
    [50.0, 1.0288554555901694, 1.129705590571505, -0.2361298133733656], // Viterna-Corrigan from α_s; x_cp blended
    [52.0, 1.0100379548839602, 1.2004227325662777, -0.24995172207593144], // Viterna-Corrigan from α_s; x_cp blended
    [54.0, 0.9867887176837834, 1.2700134880981375, -0.263942908085417], // Viterna-Corrigan from α_s; x_cp blended
    [56.0, 0.9591792375643639, 1.3381467103392244, -0.27806971732782726], // Viterna-Corrigan from α_s; x_cp blended
    [58.0, 0.9273071548682964, 1.4044985561674483, -0.29229760509545333], // Viterna-Corrigan from α_s; x_cp blended
    [60.0, 0.8912951060750414, 1.4687540540350092, -0.30659114883831845], // Viterna-Corrigan from α_s; x_cp blended
    [62.0, 0.8512895788404433, 1.530608628380497, -0.32091406860736255], // Viterna-Corrigan from α_s; x_cp blended
    [64.0, 0.8074597513648998, 1.5897695731700858, -0.33522925435758144], // Viterna-Corrigan from α_s; x_cp blended
    [66.0, 0.7599963012510148, 1.645957467401459, -0.3494987995098254], // Viterna-Corrigan from α_s; x_cp blended
    [68.0, 0.7091101739121616, 1.6989075256871002, -0.36368404030248747], // Viterna-Corrigan from α_s; x_cp blended
    [70.0, 0.6550313043424407, 1.7483708773501032, -0.3777456005549478], // Viterna-Corrigan from α_s; x_cp blended
    [72.0, 0.5980072889684581, 1.7941157678141908, -0.3916434415245579], // Viterna-Corrigan from α_s; x_cp blended
    [74.0, 0.5383020065932568, 1.8359286764483718, -0.40533691657593324], // Viterna-Corrigan from α_s; x_cp blended
    [76.0, 0.47619418926789814, 1.873615345433916, -0.41878483040094155], // Viterna-Corrigan from α_s; x_cp blended
    [78.0, 0.41197594539789795, 1.907001714654984, -0.4319455025339089], // Viterna-Corrigan from α_s; x_cp blended
    [80.0, 0.34595123859042587, 1.9359347580722337, -0.44477683490202097], // Viterna-Corrigan from α_s; x_cp blended
    [82.0, 0.27843432673276114, 1.9602832175188527, -0.45723638313761433], // Viterna-Corrigan from α_s; x_cp blended
    [84.0, 0.20974816660642487, 1.9799382303583304, -0.4692814313583587], // Viterna-Corrigan from α_s; x_cp blended
    [86.0, 0.14022279001729, 1.9948138479604813, -0.4808690700940487], // Viterna-Corrigan from α_s; x_cp blended
    [88.0, 0.07019365798455407, 2.004847442484242, -0.4919562770053061], // Viterna-Corrigan from α_s; x_cp blended
    [90.0, 1.2307700331430898e-16, 2.01, -0.5025], // Viterna-Corrigan from α_s; x_cp blended
    [95.0, -0.17451641855526512, 1.9947869092493407, -0.5284127606536014], // the flat plate
    [100.0, -0.34373024404229696, 1.9496098790616263, -0.549910848537788], // the flat plate
    [105.0, -0.5025000000000002, 1.875841590638431, -0.5664109525050792], // the flat plate
    [110.0, -0.6460015477349719, 1.7757234560949373, -0.5773715964481], // the flat plate
    [115.0, -0.7698746653345727, 1.6522975142870293, -0.5823003266666015], // the flat plate
    [120.0, -0.8703555308033605, 1.509314, -0.5807606772297288], // the flat plate
    [125.0, -0.9443910838898378, 1.351117394962311, -0.5723788363114685], // the flat plate
    [130.0, -0.989731791777269, 1.1825144229666893, -0.5568499210765703], // the flat plate
    [135.0, -1.005, 1.008628, -0.5339437550951645], // the flat plate
    [140.0, -0.989731791777269, 0.834741577033311, -0.5035100319963701], // the flat plate
    [145.0, -0.9443910838898377, 0.6661386050376881, -0.46548274348515156], // the flat plate
    [150.0, -0.8703555308033606, 0.5079419999999998, -0.41988374999999983], // the flat plate
    [155.0, -0.7698746653345729, 0.3649584857129708, -0.36682537885151734], // the flat plate
    [160.0, -0.6460015477349722, 0.24153254390506293, -0.3065119478698009], // the flat plate
    [165.0, -0.5025000000000005, 0.14141440936156938, -0.23924013213143805], // the flat plate
    [170.0, -0.34373024404229685, 0.0676461209383733, -0.1653981164828305], // the flat plate
    [175.0, -0.17451641855526503, 0.0224690907506592, -0.0854635061330328], // the flat plate
    [180.0, 0.0, 0.007256, 0.0],                   // the flat plate's end: cl and cm 0, cd its cd_min
];
