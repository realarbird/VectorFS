//! Vector renderer for all 13 circular cockpit steam gauges (8 × 3.125-in + 5 × 2.25-in).

use std::f64::consts::PI;

use vello::Scene;
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, RoundedRect, Stroke};
use vello::peniko::{Color, Fill, Mix};
use vfs_core::math::{DEG, clamp, wrap360};

use crate::fonts::{AvionicsFonts, TextAlign};
use crate::palette;
use crate::state::{AvionicsState, CdiSource, ClockBottomMode, ClockTopMode, InstrumentReadings, ToFromFlag};

/// Identifiers for the 13 circular cockpit gauges in `trainer180_cockpit.glb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteamGaugeKind {
    // Eight 3.125-in (79.4 mm) main panel cutouts
    Airspeed,
    Attitude,
    Altimeter,
    Cdi1,
    TurnCoordinator,
    DirectionalGyro,
    VerticalSpeed,
    Tachometer,
    // Five 2.25-in (57.2 mm) pilot-left column cutouts
    Clock,
    FuelQuantity,
    EgtFuelFlow,
    OilTempPress,
    VacuumAmmeter,
}

impl SteamGaugeKind {
    pub const ALL: [Self; 13] = [
        Self::Airspeed,
        Self::Attitude,
        Self::Altimeter,
        Self::Cdi1,
        Self::TurnCoordinator,
        Self::DirectionalGyro,
        Self::VerticalSpeed,
        Self::Tachometer,
        Self::Clock,
        Self::FuelQuantity,
        Self::EgtFuelFlow,
        Self::OilTempPress,
        Self::VacuumAmmeter,
    ];

    /// Matching `gauge_face_<suffix>` mesh name in `trainer180_cockpit.glb`.
    pub const fn mesh_name(self) -> &'static str {
        match self {
            Self::Airspeed => "gauge_face_asi",
            Self::Attitude => "gauge_face_ai",
            Self::Altimeter => "gauge_face_alt",
            Self::Cdi1 => "gauge_face_cdi1",
            Self::TurnCoordinator => "gauge_face_tc",
            Self::DirectionalGyro => "gauge_face_dg",
            Self::VerticalSpeed => "gauge_face_vsi",
            Self::Tachometer => "gauge_face_tach",
            Self::Clock => "gauge_face_clock",
            Self::FuelQuantity => "gauge_face_fuel_qty",
            Self::EgtFuelFlow => "gauge_face_egt_ff",
            Self::OilTempPress => "gauge_face_oil_tp",
            Self::VacuumAmmeter => "gauge_face_vac_amp",
        }
    }
}

/// Dispatches rendering of any circular [`SteamGaugeKind`] into `rect`.
pub fn draw_steam_gauge(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    kind: SteamGaugeKind,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
) {
    match kind {
        SteamGaugeKind::Airspeed => draw_asi(scene, fonts, rect, readings),
        SteamGaugeKind::Attitude => draw_ai(scene, fonts, rect, readings, avionics),
        SteamGaugeKind::Altimeter => draw_altimeter(scene, fonts, rect, readings, avionics),
        SteamGaugeKind::Cdi1 => draw_cdi1(scene, fonts, rect, readings, avionics),
        SteamGaugeKind::TurnCoordinator => draw_turn_coordinator(scene, fonts, rect, readings),
        SteamGaugeKind::DirectionalGyro => draw_dg(scene, fonts, rect, readings),
        SteamGaugeKind::VerticalSpeed => draw_vsi(scene, fonts, rect, readings),
        SteamGaugeKind::Tachometer => draw_tachometer(scene, fonts, rect, readings, avionics),
        SteamGaugeKind::Clock => draw_clock(scene, fonts, rect, readings, avionics),
        SteamGaugeKind::FuelQuantity => draw_fuel_qty(scene, fonts, rect, readings),
        SteamGaugeKind::EgtFuelFlow => draw_egt_ff(scene, fonts, rect, readings, avionics),
        SteamGaugeKind::OilTempPress => draw_oil_tp(scene, fonts, rect, readings),
        SteamGaugeKind::VacuumAmmeter => draw_vac_amp(scene, fonts, rect, readings),
    }
}

fn dial_frame(scene: &mut Scene, rect: Rect) -> (Point, f64) {
    let center = rect.center();
    let r_outer = rect.width().min(rect.height()) * 0.5;
    let r_face = r_outer * 0.92;
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::DIAL_BEZEL, None, &Circle::new(center, r_outer));
    scene.stroke(
        &Stroke::new((r_outer * 0.015).max(1.0)),
        Affine::IDENTITY,
        palette::DIAL_RIM,
        None,
        &Circle::new(center, r_outer * 0.955),
    );
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::DIAL_FACE, None, &Circle::new(center, r_face));
    (center, r_face)
}

/// Polar point on a dial where `deg = 0` is 12 o'clock (top) and positive degrees sweep clockwise.
fn polar_cw(center: Point, radius: f64, deg_from_top: f64) -> Point {
    let rad = (deg_from_top - 90.0) * DEG;
    Point::new(center.x + rad.cos() * radius, center.y + rad.sin() * radius)
}

/// Draws a circular color band arc between `deg0` and `deg1` (clockwise from 12 o'clock).
fn stroke_arc_cw(
    scene: &mut Scene,
    center: Point,
    radius: f64,
    deg0: f64,
    deg1: f64,
    thickness: f64,
    color: Color,
) {
    let steps = (((deg1 - deg0).abs() / 3.0).ceil() as usize).max(4);
    let mut path = BezPath::new();
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let deg = deg0 + (deg1 - deg0) * t;
        let pt = polar_cw(center, radius, deg);
        if i == 0 {
            path.move_to(pt);
        } else {
            path.line_to(pt);
        }
    }
    scene.stroke(&Stroke::new(thickness), Affine::IDENTITY, color, None, &path);
}

/// Draws a classic tapered instrument needle pointing along `deg_from_top` (clockwise from 12 o'clock).
fn draw_tapered_needle(
    scene: &mut Scene,
    center: Point,
    deg_from_top: f64,
    length: f64,
    tail: f64,
    half_width: f64,
    color: Color,
) {
    let rad = (deg_from_top - 90.0) * DEG;
    let ux = rad.cos();
    let uy = rad.sin();
    let nx = -uy;
    let ny = ux;

    let mut path = BezPath::new();
    path.move_to(Point::new(
        center.x - ux * tail + nx * (half_width * 0.75),
        center.y - uy * tail + ny * (half_width * 0.75),
    ));
    path.line_to(Point::new(
        center.x + ux * (length * 0.78) + nx * (half_width * 0.55),
        center.y + uy * (length * 0.78) + ny * (half_width * 0.55),
    ));
    path.line_to(Point::new(center.x + ux * length, center.y + uy * length));
    path.line_to(Point::new(
        center.x + ux * (length * 0.78) - nx * (half_width * 0.55),
        center.y + uy * (length * 0.78) - ny * (half_width * 0.55),
    ));
    path.line_to(Point::new(
        center.x - ux * tail - nx * (half_width * 0.75),
        center.y - uy * tail - ny * (half_width * 0.75),
    ));
    path.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, color, None, &path);
}

fn draw_needle_hub(scene: &mut Scene, center: Point, radius: f64) {
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::NEEDLE_HUB, None, &Circle::new(center, radius));
    scene.stroke(
        &Stroke::new((radius * 0.14).max(1.0)),
        Affine::IDENTITY,
        palette::NEEDLE_HUB_SCREW,
        None,
        &Circle::new(center, radius * 0.65),
    );
}

/// Converts KIAS (`0..=200`) to clockwise degrees from 12 o'clock on the Trainer 180 ASI.
fn asi_kts_to_deg(kts: f64) -> f64 {
    let k = clamp(kts, 35.0, 205.0);
    22.0 + ((k - 40.0) / 160.0) * 316.0
}

/// Returns the clockwise needle angle in degrees from 12 o'clock (`0°`) for the Trainer 180
/// Airspeed Indicator (`gauge_face_asi`, `40–200 KIAS`).
pub fn asi_needle_deg(ias_knots: f64) -> f64 {
    if ias_knots < 35.0 { 10.0 + (ias_knots.max(0.0) / 35.0) * 12.0 } else { asi_kts_to_deg(ias_knots) }
}

/// Returns `[deg_100ft, deg_1000ft, deg_10000ft]` in clockwise degrees from 12 o'clock (`0°`)
/// for the 3-pointer barometric altimeter (`gauge_face_alt`).
pub fn altimeter_needle_degs(indicated_altitude_ft: f64) -> [f64; 3] {
    let alt = indicated_altitude_ft.max(0.0);
    let deg_100 = ((alt % 1_000.0) / 1_000.0) * 360.0;
    let deg_1k = ((alt % 10_000.0) / 10_000.0) * 360.0;
    let deg_10k = (alt / 100_000.0) * 360.0;
    [deg_100, deg_1k, deg_10k]
}

/// Returns the clockwise roll angle in degrees of the Turn Coordinator miniature aircraft
/// (`gauge_face_tc`: `0 deg/s -> 0°`, `+3 deg/s` standard right turn -> `+20°`, clamped to `±40°`).
pub fn turn_coordinator_wing_deg(turn_rate_deg_per_sec: f64) -> f64 {
    clamp(turn_rate_deg_per_sec / 3.0, -2.0, 2.0) * 20.0
}

/// Returns the compass card rotation offset in degrees (`-wrap360(dg_heading_deg)`) for the
/// Directional Gyro (`gauge_face_dg`) so the current heading aligns with the 12 o'clock lubber line.
pub fn dg_card_rotation_deg(dg_heading_deg: f64) -> f64 {
    -wrap360(dg_heading_deg)
}

/// Returns the clockwise needle angle in degrees from 12 o'clock (`0°`) for the Vertical Speed
/// Indicator (`gauge_face_vsi`, `0 FPM` at 9 o'clock = `-90°`, `±2,000 FPM` = `-90° ± 168°`).
pub fn vsi_needle_deg(vsi_fpm: f64) -> f64 {
    vsi_fpm_to_deg(vsi_fpm)
}

/// Returns the clockwise needle angle in degrees from 12 o'clock (`0°`) for the engine
/// recording tachometer (`gauge_face_tach`, `0..=3,000 RPM` -> `-130°..=+130°`).
pub fn tachometer_needle_deg(rpm: f64) -> f64 {
    tach_rpm_to_deg(rpm)
}

/// Returns `(left_deg, right_deg)` clockwise from 12 o'clock for the dual Fuel Quantity gauge
/// (`gauge_face_fuel_qty`, `0..=26.5 gal` -> left `-140°..=-40°`, right `+140°..=+40°`).
pub fn fuel_qty_needle_degs(fuel_left_gal: f64, fuel_right_gal: f64) -> (f64, f64) {
    let l_frac = clamp(fuel_left_gal / 26.5, 0.0, 1.0);
    let r_frac = clamp(fuel_right_gal / 26.5, 0.0, 1.0);
    (-140.0 + l_frac * 100.0, 140.0 - r_frac * 100.0)
}

/// Returns `(egt_deg, ff_deg)` clockwise from 12 o'clock for the dual EGT / Fuel Flow gauge
/// (`gauge_face_egt_ff`, `1100..=1600 °F` -> `-140°..=-40°`, `0..=18 GPH` -> `+140°..=+40°`).
pub fn egt_ff_needle_degs(egt_fahrenheit: f64, fuel_flow_gph: f64) -> (f64, f64) {
    let egt_frac = clamp((egt_fahrenheit - 1_100.0) / 500.0, 0.0, 1.0);
    let ff_frac = clamp(fuel_flow_gph / 18.0, 0.0, 1.0);
    (-140.0 + egt_frac * 100.0, 140.0 - ff_frac * 100.0)
}

/// Returns `(oil_temp_deg, oil_press_deg)` clockwise from 12 o'clock for the dual Oil Temp &
/// Oil Pressure gauge (`gauge_face_oil_tp`, `75..=245 °F` -> `-140°..=-40°`, `0..=115 PSI` -> `+140°..=+40°`).
pub fn oil_tp_needle_degs(oil_temp_fahrenheit: f64, oil_press_psi: f64) -> (f64, f64) {
    let temp_frac = clamp((oil_temp_fahrenheit - 75.0) / 170.0, 0.0, 1.0);
    let press_frac = clamp(oil_press_psi / 115.0, 0.0, 1.0);
    (-140.0 + temp_frac * 100.0, 140.0 - press_frac * 100.0)
}

/// Returns `(vac_deg, amp_deg)` clockwise from 12 o'clock for the dual Vacuum & Ammeter gauge
/// (`gauge_face_vac_amp`, `3..=7 inHg` -> `-140°..=-40°`, `-60..=+60 A` -> `+140°..=+40°`).
pub fn vac_amp_needle_degs(vacuum_inhg: f64, ammeter_amps: f64) -> (f64, f64) {
    let vac_frac = clamp((vacuum_inhg - 3.0) / 4.0, 0.0, 1.0);
    let amp_frac = clamp((ammeter_amps + 60.0) / 120.0, 0.0, 1.0);
    (-140.0 + vac_frac * 100.0, 140.0 - amp_frac * 100.0)
}

/// 1. Airspeed Indicator (`gauge_face_asi`): `40–200 KIAS` with V-speed color arcs and TAS scale.
pub fn draw_asi(scene: &mut Scene, fonts: &mut AvionicsFonts, rect: Rect, readings: &InstrumentReadings) {
    let (c, r) = dial_frame(scene, rect);

    // Outer V-speed color bands: Green (Vs1 53..Vno 129 KIAS), Yellow (129..Vne 163 KIAS)
    stroke_arc_cw(
        scene,
        c,
        r * 0.87,
        asi_kts_to_deg(53.0),
        asi_kts_to_deg(129.0),
        r * 0.055,
        palette::ARC_GREEN,
    );
    stroke_arc_cw(
        scene,
        c,
        r * 0.87,
        asi_kts_to_deg(129.0),
        asi_kts_to_deg(163.0),
        r * 0.055,
        palette::ARC_YELLOW,
    );

    // Radial tick marks from 40 to 200 KIAS
    for kts in (40..=200).step_by(5) {
        let deg = asi_kts_to_deg(f64::from(kts));
        let is_major = kts % 10 == 0;
        let r_in = if is_major { r * 0.74 } else { r * 0.82 };
        let w = if is_major { r * 0.022 } else { r * 0.012 };
        scene.stroke(
            &Stroke::new(w),
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Line::new(polar_cw(c, r_in, deg), polar_cw(c, r * 0.90, deg)),
        );
        if kts % 20 == 0 {
            let lbl_pt = polar_cw(c, r * 0.58, deg);
            fonts.draw_mid_bold(
                scene,
                &kts.to_string(),
                lbl_pt.x,
                lbl_pt.y,
                (r * 0.135) as f32,
                palette::DIAL_WHITE,
                TextAlign::Center,
            );
        }
    }

    // Stepped inner White flap operating arc (Vso 48..Vfe 85 KIAS) drawn over tick stems with dark separator
    let vso_deg = asi_kts_to_deg(48.0);
    let vfe_deg = asi_kts_to_deg(85.0);
    stroke_arc_cw(scene, c, r * 0.785, vso_deg, vfe_deg, r * 0.072, palette::DIAL_FACE);
    stroke_arc_cw(scene, c, r * 0.785, vso_deg, vfe_deg, r * 0.050, palette::ARC_WHITE);
    for limit_deg in [vso_deg, vfe_deg] {
        scene.stroke(
            &Stroke::new(r * 0.022),
            Affine::IDENTITY,
            palette::ARC_WHITE,
            None,
            &Line::new(polar_cw(c, r * 0.74, limit_deg), polar_cw(c, r * 0.82, limit_deg)),
        );
    }

    // Vne redline radial at 163 KIAS
    let vne_deg = asi_kts_to_deg(163.0);
    scene.stroke(
        &Stroke::new(r * 0.032),
        Affine::IDENTITY,
        palette::ARC_RED,
        None,
        &Line::new(polar_cw(c, r * 0.74, vne_deg), polar_cw(c, r * 0.93, vne_deg)),
    );

    fonts.draw_mid_bold(
        scene,
        "AIRSPEED",
        c.x,
        c.y - r * 0.28,
        (r * 0.095) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "KNOTS",
        c.x,
        c.y - r * 0.16,
        (r * 0.082) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );

    // Lower TAS window
    let tas_box = RoundedRect::from_rect(
        Rect::new(c.x - r * 0.28, c.y + r * 0.22, c.x + r * 0.28, c.y + r * 0.40),
        r * 0.03,
    );
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::DIAL_RECESS, None, &tas_box);
    scene.stroke(&Stroke::new(1.0), Affine::IDENTITY, palette::DIAL_RULE, None, &tas_box);
    fonts.draw_mid(
        scene,
        &format!("TAS {:03.0}", readings.tas_knots.round()),
        c.x,
        c.y + r * 0.31,
        (r * 0.088) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );

    let needle_deg = asi_needle_deg(readings.ias_knots);
    draw_tapered_needle(scene, c, needle_deg, r * 0.82, r * 0.18, r * 0.036, palette::NEEDLE_WHITE);
    draw_needle_hub(scene, c, r * 0.085);
}

/// 2. Attitude Indicator (`gauge_face_ai`): artificial horizon with pitch ladder, bank scale, and gull-wing symbol.
pub fn draw_ai(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
) {
    let (c, r) = dial_frame(scene, rect);
    let r_gyro = r * 0.78;

    scene.push_layer(Fill::NonZero, Mix::Normal, 1.0, Affine::IDENTITY, &Circle::new(c, r_gyro));
    let pitch_px = (readings.pitch_deg + avionics.attitude_ref_offset * 7.0) * (r_gyro / 28.0);
    let gyro_xf = Affine::translate((c.x, c.y))
        * Affine::rotate(-readings.roll_deg * DEG)
        * Affine::translate((0.0, pitch_px));

    // Sky and ground halves
    let big = r * 2.4;
    scene.fill(Fill::NonZero, gyro_xf, palette::GYRO_SKY, None, &Rect::new(-big, -big, big, 0.0));
    scene.fill(Fill::NonZero, gyro_xf, palette::GYRO_GROUND, None, &Rect::new(-big, 0.0, big, big));
    scene.stroke(
        &Stroke::new(r * 0.024),
        gyro_xf,
        palette::DIAL_WHITE,
        None,
        &Line::new((-big, 0.0), (big, 0.0)),
    );

    // Perspective ground lines
    for dx in [-0.55, -0.25, 0.25, 0.55] {
        scene.stroke(
            &Stroke::new(r * 0.010),
            gyro_xf,
            palette::DIAL_MUTED,
            None,
            &Line::new((dx * r * 0.25, 0.0), (dx * r * 1.4, r_gyro)),
        );
    }

    // Pitch ladder (-20 to +20 deg)
    for deg_mark in [-20_i32, -15, -10, -5, 5, 10, 15, 20] {
        let y = -f64::from(deg_mark) * (r_gyro / 28.0);
        let half_w = if deg_mark.abs() % 10 == 0 { r * 0.24 } else { r * 0.11 };
        scene.stroke(
            &Stroke::new(r * 0.016),
            gyro_xf,
            palette::DIAL_WHITE,
            None,
            &Line::new((-half_w, y), (half_w, y)),
        );
        if deg_mark.abs() % 10 == 0 {
            let lbl = deg_mark.abs().to_string();
            fonts.draw_aligned_transformed(
                scene,
                gyro_xf,
                &lbl,
                (-half_w - r * 0.04, y),
                ((r * 0.095) as f32, 700, palette::DIAL_WHITE, TextAlign::Right),
            );
            fonts.draw_aligned_transformed(
                scene,
                gyro_xf,
                &lbl,
                (half_w + r * 0.04, y),
                ((r * 0.095) as f32, 700, palette::DIAL_WHITE, TextAlign::Left),
            );
        }
    }
    scene.pop_layer();

    // Outer bank ring & bank angle ticks (-60, -45, -30, -20, -10, 0, 10, 20, 30, 45, 60)
    scene.stroke(&Stroke::new(r * 0.018), Affine::IDENTITY, palette::DIAL_RIM, None, &Circle::new(c, r_gyro));
    for bank in [-60_i32, -45, -30, -20, -10, 0, 10, 20, 30, 45, 60] {
        let deg = f64::from(bank);
        let len = if bank % 30 == 0 { r * 0.09 } else { r * 0.05 };
        scene.stroke(
            &Stroke::new(r * 0.018),
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Line::new(polar_cw(c, r_gyro, deg), polar_cw(c, r_gyro + len, deg)),
        );
    }

    // Rotating sky pointer triangle at top of gyro sphere
    let sky_xf = Affine::translate((c.x, c.y)) * Affine::rotate(-readings.roll_deg * DEG);
    let mut tri = BezPath::new();
    tri.move_to((0.0, -r_gyro + r * 0.01));
    tri.line_to((-r * 0.045, -r_gyro + r * 0.09));
    tri.line_to((r * 0.045, -r_gyro + r * 0.09));
    tri.close_path();
    scene.fill(Fill::NonZero, sky_xf, palette::NEEDLE_ORANGE, None, &tri);

    // Fixed gull-wing miniature aircraft symbol
    let wing_stroke = Stroke::new(r * 0.032);
    let mut wing_l = BezPath::new();
    wing_l.move_to((c.x - r * 0.42, c.y));
    wing_l.line_to((c.x - r * 0.14, c.y));
    wing_l.line_to((c.x - r * 0.10, c.y + r * 0.06));
    scene.stroke(&wing_stroke, Affine::IDENTITY, palette::MINI_AIRCRAFT, None, &wing_l);

    let mut wing_r = BezPath::new();
    wing_r.move_to((c.x + r * 0.42, c.y));
    wing_r.line_to((c.x + r * 0.14, c.y));
    wing_r.line_to((c.x + r * 0.10, c.y + r * 0.06));
    scene.stroke(&wing_stroke, Affine::IDENTITY, palette::MINI_AIRCRAFT, None, &wing_r);
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::MINI_AIRCRAFT, None, &Circle::new(c, r * 0.028));
}

/// 3. Altimeter (`gauge_face_alt`): 3-pointer barometric altimeter (`100`, `1,000`, `10,000 ft`) + Kollsman window.
pub fn draw_altimeter(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
) {
    let (c, r) = dial_frame(scene, rect);

    // 50 ticks around 360 deg (every 20 ft on the 100-ft pointer)
    for tick in 0..50 {
        let deg = f64::from(tick) * 7.2;
        let is_major = tick % 5 == 0;
        let r_in = if is_major { r * 0.74 } else { r * 0.81 };
        let w = if is_major { r * 0.024 } else { r * 0.013 };
        scene.stroke(
            &Stroke::new(w),
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Line::new(polar_cw(c, r_in, deg), polar_cw(c, r * 0.90, deg)),
        );
        if is_major {
            let digit = tick / 5;
            let pt = polar_cw(c, r * 0.58, deg);
            fonts.draw_mid_bold(
                scene,
                &digit.to_string(),
                pt.x,
                pt.y,
                (r * 0.155) as f32,
                palette::DIAL_WHITE,
                TextAlign::Center,
            );
        }
    }

    // Place "ALT" / "100 FEET" in the upper-left quadrant (11 o'clock) clear of all 3 pointers and Kollsman window
    fonts.draw_mid_bold(
        scene,
        "ALT",
        c.x - r * 0.15,
        c.y - r * 0.33,
        (r * 0.105) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "100 FEET",
        c.x - r * 0.15,
        c.y - r * 0.22,
        (r * 0.068) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );

    // Kollsman barometric pressure window at 3 o'clock (hPa + inHg)
    let kw = Rect::new(c.x + r * 0.14, c.y - r * 0.13, c.x + r * 0.52, c.y + r * 0.13);
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::DIAL_RECESS, None, &kw);
    scene.stroke(&Stroke::new(1.2), Affine::IDENTITY, palette::DIAL_RULE, None, &kw);
    let qnh_hpa = avionics.altimeter_qnh_hpa;
    let qnh_inhg = qnh_hpa * 0.029_529_98;
    fonts.draw_mid_bold(
        scene,
        &format!("{qnh_hpa:.0}"),
        kw.center().x,
        c.y - r * 0.05,
        (r * 0.088) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        &format!("{qnh_inhg:.2}"),
        kw.center().x,
        c.y + r * 0.055,
        (r * 0.078) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );

    // Striped low-altitude hatch box at 6 o'clock when below 10,000 ft
    if readings.indicated_altitude_ft < 10_000.0 {
        let hatch = Rect::new(c.x - r * 0.16, c.y + r * 0.22, c.x + r * 0.16, c.y + r * 0.36);
        scene.fill(Fill::NonZero, Affine::IDENTITY, palette::DIAL_RECESS, None, &hatch);
        for k in 0..4 {
            let x0 = hatch.x0 + f64::from(k) * (hatch.width() * 0.28);
            scene.stroke(
                &Stroke::new(r * 0.022),
                Affine::IDENTITY,
                palette::DIAL_WHITE,
                None,
                &Line::new((x0, hatch.y1), (x0 + hatch.width() * 0.18, hatch.y0)),
            );
        }
        scene.stroke(&Stroke::new(1.0), Affine::IDENTITY, palette::DIAL_RULE, None, &hatch);
    }

    let [deg_100, deg_1k, deg_10k] = altimeter_needle_degs(readings.indicated_altitude_ft);

    // 10,000-ft slender pointer
    draw_tapered_needle(scene, c, deg_10k, r * 0.88, r * 0.08, r * 0.016, palette::DIAL_MUTED);
    // 1,000-ft broad stubby pointer
    draw_tapered_needle(scene, c, deg_1k, r * 0.52, r * 0.10, r * 0.055, palette::NEEDLE_WHITE);
    // 100-ft long pointer
    draw_tapered_needle(scene, c, deg_100, r * 0.82, r * 0.12, r * 0.032, palette::NEEDLE_WHITE);
    draw_needle_hub(scene, c, r * 0.085);
}

/// 4. VOR / LOC / GPS Course Deviation Indicator (`gauge_face_cdi1`).
pub fn draw_cdi1(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
) {
    let (c, r) = dial_frame(scene, rect);
    let course_deg = match avionics.cdi_source {
        CdiSource::Gps => readings.active_track_deg,
        CdiSource::Vloc => avionics.obs1_course_deg,
    };

    // Rotating compass card around perimeter
    for hdg in (0..360).step_by(5) {
        let rel_deg = f64::from(hdg) - course_deg;
        let is_major = hdg % 10 == 0;
        let r_in = if is_major { r * 0.77 } else { r * 0.83 };
        scene.stroke(
            &Stroke::new(if is_major { r * 0.020 } else { r * 0.012 }),
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Line::new(polar_cw(c, r_in, rel_deg), polar_cw(c, r * 0.90, rel_deg)),
        );
        if hdg % 30 == 0 {
            let label = match hdg {
                0 => "N".to_owned(),
                90 => "E".to_owned(),
                180 => "S".to_owned(),
                270 => "W".to_owned(),
                _ => (hdg / 10).to_string(),
            };
            let pt = polar_cw(c, r * 0.64, rel_deg);
            fonts.draw_mid_bold(
                scene,
                &label,
                pt.x,
                pt.y,
                (r * 0.115) as f32,
                palette::DIAL_WHITE,
                TextAlign::Center,
            );
        }
    }

    // Inner deviation area & 5-dot horizontal + vertical crosshairs
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::DIAL_RECESS, None, &Circle::new(c, r * 0.50));
    scene.stroke(
        &Stroke::new(r * 0.018),
        Affine::IDENTITY,
        palette::DIAL_WHITE,
        None,
        &Circle::new(c, r * 0.08),
    );
    let dot_step = r * 0.14;
    for dot in [-2_i32, -1, 1, 2] {
        let d = f64::from(dot) * dot_step;
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Circle::new((c.x + d, c.y), r * 0.022),
        );
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Circle::new((c.x, c.y + d), r * 0.022),
        );
    }

    // Source & TO/FROM indicators
    let src_label = match avionics.cdi_source {
        CdiSource::Gps => "GPS",
        CdiSource::Vloc => "VLOC",
    };
    let src_color = match avionics.cdi_source {
        CdiSource::Gps => palette::LED_GREEN,
        CdiSource::Vloc => palette::DIAL_WHITE,
    };
    fonts.draw_mid_bold(
        scene,
        src_label,
        c.x - r * 0.24,
        c.y - r * 0.24,
        (r * 0.088) as f32,
        src_color,
        TextAlign::Center,
    );

    let tf_label = match readings.cdi_to_from {
        ToFromFlag::To => "TO",
        ToFromFlag::From => "FR",
        ToFromFlag::Off => "NAV",
    };
    let tf_color =
        if readings.cdi_to_from == ToFromFlag::Off { palette::NEEDLE_RED } else { palette::DIAL_WHITE };
    fonts.draw_mid_bold(
        scene,
        tf_label,
        c.x + r * 0.24,
        c.y - r * 0.24,
        (r * 0.088) as f32,
        tf_color,
        TextAlign::Center,
    );

    // Lateral CDI needle & vertical Glideslope needle
    let cdi_x = c.x + clamp(readings.cdi_deflection_dots, -2.5, 2.5) * dot_step;
    scene.stroke(
        &Stroke::new(r * 0.032),
        Affine::IDENTITY,
        palette::NEEDLE_WHITE,
        None,
        &Line::new((cdi_x, c.y - r * 0.44), (cdi_x, c.y + r * 0.44)),
    );

    if readings.gs_valid {
        let gs_y = c.y - clamp(readings.gs_deflection_dots, -2.5, 2.5) * dot_step;
        scene.stroke(
            &Stroke::new(r * 0.028),
            Affine::IDENTITY,
            palette::NEEDLE_ORANGE,
            None,
            &Line::new((c.x - r * 0.44, gs_y), (c.x + r * 0.44, gs_y)),
        );
    } else {
        fonts.draw_mid_bold(
            scene,
            "GS",
            c.x - r * 0.24,
            c.y + r * 0.24,
            (r * 0.088) as f32,
            palette::NEEDLE_RED,
            TextAlign::Center,
        );
    }

    // Top orange lubber triangle
    let mut lubber = BezPath::new();
    lubber.move_to((c.x, c.y - r * 0.50));
    lubber.line_to((c.x - r * 0.045, c.y - r * 0.58));
    lubber.line_to((c.x + r * 0.045, c.y - r * 0.58));
    lubber.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::NEEDLE_ORANGE, None, &lubber);
}

/// 5. Turn Coordinator (`gauge_face_tc`): miniature rate-gyro aircraft + inclinometer slip/skid ball.
pub fn draw_turn_coordinator(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
) {
    let (c, r) = dial_frame(scene, rect);

    // Level-flight and 2-min standard rate index marks at 9 & 3 o'clock and +/-20 deg
    for deg in [-90.0, -70.0, 70.0, 90.0] {
        scene.stroke(
            &Stroke::new(r * 0.030),
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Line::new(polar_cw(c, r * 0.72, deg), polar_cw(c, r * 0.88, deg)),
        );
    }
    fonts.draw_mid_bold(
        scene,
        "L",
        c.x - r * 0.74,
        c.y + r * 0.24,
        (r * 0.12) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        "R",
        c.x + r * 0.74,
        c.y + r * 0.24,
        (r * 0.12) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "D.C. ELEC.",
        c.x,
        c.y - r * 0.52,
        (r * 0.075) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        "TURN COORDINATOR",
        c.x,
        c.y - r * 0.36,
        (r * 0.080) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );

    // Curved inclinometer tube & slip ball
    let tube_rect = RoundedRect::from_rect(
        Rect::new(c.x - r * 0.48, c.y + r * 0.28, c.x + r * 0.48, c.y + r * 0.46),
        r * 0.09,
    );
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::INCLINOMETER_TUBE, None, &tube_rect);
    scene.stroke(&Stroke::new(1.5), Affine::IDENTITY, palette::DIAL_RIM, None, &tube_rect);

    let ball_r = r * 0.072;
    let ball_x = c.x + clamp(readings.slip_ball, -1.35, 1.35) * (r * 0.18);
    let ball_y = c.y + r * 0.37;
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::DIAL_WHITE,
        None,
        &Circle::new((ball_x, ball_y), ball_r),
    );
    // Two vertical lubber cage wires
    for wx in [c.x - ball_r * 1.15, c.x + ball_r * 1.15] {
        scene.stroke(
            &Stroke::new(r * 0.016),
            Affine::IDENTITY,
            palette::INCLINOMETER_BALL,
            None,
            &Line::new((wx, c.y + r * 0.28), (wx, c.y + r * 0.46)),
        );
    }

    fonts.draw_mid_bold(
        scene,
        "2 MIN",
        c.x,
        c.y + r * 0.58,
        (r * 0.090) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "NO PITCH INFORMATION",
        c.x,
        c.y + r * 0.72,
        (r * 0.062) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );

    // Rotating miniature aircraft (3 deg/s standard rate aligns wings with the +/-20 deg marks)
    let bank_vis_deg = turn_coordinator_wing_deg(readings.turn_rate_deg_per_sec);
    let plane_xf = Affine::translate((c.x, c.y)) * Affine::rotate(bank_vis_deg * DEG);
    scene.stroke(
        &Stroke::new(r * 0.036),
        plane_xf,
        palette::NEEDLE_WHITE,
        None,
        &Line::new((-r * 0.68, 0.0), (r * 0.68, 0.0)),
    );
    scene.stroke(
        &Stroke::new(r * 0.032),
        plane_xf,
        palette::NEEDLE_WHITE,
        None,
        &Line::new((0.0, -r * 0.22), (0.0, r * 0.06)),
    );
    scene.stroke(
        &Stroke::new(r * 0.026),
        plane_xf,
        palette::NEEDLE_WHITE,
        None,
        &Line::new((-r * 0.18, -r * 0.14), (r * 0.18, -r * 0.14)),
    );
    scene.fill(Fill::NonZero, plane_xf, palette::NEEDLE_WHITE, None, &Circle::new((0.0, 0.0), r * 0.075));
}

/// 6. Directional Gyro / Heading Indicator (`gauge_face_dg`): rotating compass card + heading bug.
pub fn draw_dg(scene: &mut Scene, fonts: &mut AvionicsFonts, rect: Rect, readings: &InstrumentReadings) {
    let (c, r) = dial_frame(scene, rect);
    let card_rot_deg = dg_card_rotation_deg(readings.dg_heading_deg);

    for hdg in (0..360).step_by(5) {
        let rel_deg = f64::from(hdg) + card_rot_deg;
        let is_major = hdg % 10 == 0;
        let r_in = if is_major { r * 0.74 } else { r * 0.81 };
        scene.stroke(
            &Stroke::new(if is_major { r * 0.022 } else { r * 0.012 }),
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Line::new(polar_cw(c, r_in, rel_deg), polar_cw(c, r * 0.89, rel_deg)),
        );
        if hdg % 30 == 0 {
            let label = match hdg {
                0 => "N".to_owned(),
                90 => "E".to_owned(),
                180 => "S".to_owned(),
                270 => "W".to_owned(),
                _ => (hdg / 10).to_string(),
            };
            let pt = polar_cw(c, r * 0.59, rel_deg);
            let col = if hdg % 90 == 0 { palette::NEEDLE_ORANGE } else { palette::DIAL_WHITE };
            fonts.draw_mid_bold(scene, &label, pt.x, pt.y, (r * 0.125) as f32, col, TextAlign::Center);
        }
    }

    // Orange heading bug on the outer compass card rim. The autopilot flies a true heading.
    let bug_deg = readings.signals.magnetic(readings.autopilot.heading) + card_rot_deg;
    stroke_arc_cw(scene, c, r * 0.89, bug_deg - 6.0, bug_deg - 1.5, r * 0.065, palette::NEEDLE_ORANGE);
    stroke_arc_cw(scene, c, r * 0.89, bug_deg + 1.5, bug_deg + 6.0, r * 0.065, palette::NEEDLE_ORANGE);

    // Fixed center aircraft outline + top lubber line
    scene.stroke(
        &Stroke::new(r * 0.030),
        Affine::IDENTITY,
        palette::NEEDLE_ORANGE,
        None,
        &Line::new((c.x, c.y - r * 0.92), (c.x, c.y - r * 0.72)),
    );
    scene.stroke(
        &Stroke::new(r * 0.028),
        Affine::IDENTITY,
        palette::DIAL_WHITE,
        None,
        &Line::new((c.x, c.y - r * 0.34), (c.x, c.y + r * 0.32)),
    );
    scene.stroke(
        &Stroke::new(r * 0.032),
        Affine::IDENTITY,
        palette::DIAL_WHITE,
        None,
        &Line::new((c.x - r * 0.32, c.y - r * 0.04), (c.x + r * 0.32, c.y - r * 0.04)),
    );
    scene.stroke(
        &Stroke::new(r * 0.026),
        Affine::IDENTITY,
        palette::DIAL_WHITE,
        None,
        &Line::new((c.x - r * 0.14, c.y + r * 0.24), (c.x + r * 0.14, c.y + r * 0.24)),
    );
}

/// Converts FPM (`-2000..=2000`) to clockwise degrees from 12 o'clock (`0 FPM` at 9 o'clock = `-90 deg`).
fn vsi_fpm_to_deg(fpm: f64) -> f64 {
    let f = clamp(fpm, -2_050.0, 2_050.0);
    -90.0 + (f / 2_000.0) * 168.0
}

/// 7. Vertical Speed Indicator (`gauge_face_vsi`): `±2,000 FPM` scale starting at 9 o'clock.
pub fn draw_vsi(scene: &mut Scene, fonts: &mut AvionicsFonts, rect: Rect, readings: &InstrumentReadings) {
    let (c, r) = dial_frame(scene, rect);

    for step in -20_i32..=20 {
        let fpm = f64::from(step) * 100.0;
        let deg = vsi_fpm_to_deg(fpm);
        let is_major = step % 5 == 0;
        let r_in = if is_major { r * 0.74 } else { r * 0.81 };
        scene.stroke(
            &Stroke::new(if is_major { r * 0.024 } else { r * 0.012 }),
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Line::new(polar_cw(c, r_in, deg), polar_cw(c, r * 0.90, deg)),
        );
        if is_major && step.abs() != 20 {
            let lbl = (step.abs()).to_string();
            let pt = polar_cw(c, r * 0.58, deg);
            fonts.draw_mid_bold(
                scene,
                &lbl,
                pt.x,
                pt.y,
                (r * 0.13) as f32,
                palette::DIAL_WHITE,
                TextAlign::Center,
            );
        }
    }

    // Shared "20" label at 3 o'clock between the +2,000 and -2,000 FPM stops
    let pt20 = polar_cw(c, r * 0.58, 90.0);
    fonts.draw_mid_bold(
        scene,
        "20",
        pt20.x,
        pt20.y,
        (r * 0.13) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );

    fonts.draw_mid_bold(
        scene,
        "VERTICAL SPEED",
        c.x + r * 0.08,
        c.y - r * 0.24,
        (r * 0.082) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "100 FEET PER MIN",
        c.x + r * 0.08,
        c.y + r * 0.24,
        (r * 0.072) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        "UP",
        c.x - r * 0.34,
        c.y - r * 0.14,
        (r * 0.080) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        "DN",
        c.x - r * 0.34,
        c.y + r * 0.14,
        (r * 0.080) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );

    let needle_deg = vsi_needle_deg(readings.vsi_fpm);
    draw_tapered_needle(scene, c, needle_deg, r * 0.82, r * 0.16, r * 0.034, palette::NEEDLE_WHITE);
    draw_needle_hub(scene, c, r * 0.085);
}

fn tach_rpm_to_deg(rpm: f64) -> f64 {
    -130.0 + (clamp(rpm, 0.0, 3_000.0) / 3_000.0) * 260.0
}

/// 8. Engine Recording Tachometer (`gauge_face_tach`): `0–3,000 RPM` + green arc + Hobbs drum.
pub fn draw_tachometer(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
) {
    let (c, r) = dial_frame(scene, rect);

    // Green operating arc (2100..2700 RPM) and redline radial (2700 RPM)
    stroke_arc_cw(
        scene,
        c,
        r * 0.86,
        tach_rpm_to_deg(2_100.0),
        tach_rpm_to_deg(2_700.0),
        r * 0.055,
        palette::ARC_GREEN,
    );
    let red_deg = tach_rpm_to_deg(2_700.0);
    scene.stroke(
        &Stroke::new(r * 0.032),
        Affine::IDENTITY,
        palette::ARC_RED,
        None,
        &Line::new(polar_cw(c, r * 0.72, red_deg), polar_cw(c, r * 0.92, red_deg)),
    );

    for rpm in (0..=3_000).step_by(100) {
        let deg = tach_rpm_to_deg(f64::from(rpm));
        let is_major = rpm % 500 == 0;
        let r_in = if is_major { r * 0.74 } else { r * 0.81 };
        scene.stroke(
            &Stroke::new(if is_major { r * 0.022 } else { r * 0.012 }),
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Line::new(polar_cw(c, r_in, deg), polar_cw(c, r * 0.90, deg)),
        );
        if is_major {
            let pt = polar_cw(c, r * 0.58, deg);
            fonts.draw_mid_bold(
                scene,
                &(rpm / 100).to_string(),
                pt.x,
                pt.y,
                (r * 0.13) as f32,
                palette::DIAL_WHITE,
                TextAlign::Center,
            );
        }
    }

    // Place "RPM" / "HUNDREDS" at 9 o'clock clear of the central hub, Hobbs drum, and mid-range RPM needle
    fonts.draw_mid_bold(
        scene,
        "RPM",
        c.x - r * 0.29,
        c.y - r * 0.055,
        (r * 0.105) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "HUNDREDS",
        c.x - r * 0.29,
        c.y + r * 0.055,
        (r * 0.066) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );

    // Mechanical Hobbs / recording hour drum
    let drum = Rect::new(c.x - r * 0.30, c.y + r * 0.20, c.x + r * 0.30, c.y + r * 0.37);
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::DIAL_RECESS, None, &drum);
    let tenths_box = Rect::new(drum.x1 - drum.width() * 0.20, drum.y0, drum.x1, drum.y1);
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::DIAL_WHITE, None, &tenths_box);
    scene.stroke(&Stroke::new(1.2), Affine::IDENTITY, palette::DIAL_RULE, None, &drum);

    let total_tenths = (avionics.hobbs_hours.max(0.0) * 10.0).round() as u64;
    let whole_hrs = total_tenths / 10;
    let tenth_digit = total_tenths % 10;
    fonts.draw_mid_bold(
        scene,
        &format!("{whole_hrs:05}"),
        drum.x0 + drum.width() * 0.40,
        drum.center().y,
        (r * 0.105) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        &tenth_digit.to_string(),
        tenths_box.center().x,
        drum.center().y,
        (r * 0.105) as f32,
        palette::INCLINOMETER_BALL,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "HOURS",
        c.x,
        c.y + r * 0.46,
        (r * 0.070) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );

    draw_tapered_needle(
        scene,
        c,
        tachometer_needle_deg(readings.rpm),
        r * 0.80,
        r * 0.11,
        r * 0.036,
        palette::NEEDLE_WHITE,
    );
    draw_needle_hub(scene, c, r * 0.080);
}

/// 9. Davtron M803 Digital Chronometer (`gauge_face_clock`, 2.25-in).
pub fn draw_clock(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
) {
    let (c, r) = dial_frame(scene, rect);
    fonts.draw_mid_bold(
        scene,
        "CHRONOMETER",
        c.x,
        c.y - r * 0.62,
        (r * 0.105) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "OAT / VOLTS",
        c.x,
        c.y - r * 0.46,
        (r * 0.085) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );

    let lcd = RoundedRect::from_rect(
        Rect::new(c.x - r * 0.66, c.y - r * 0.32, c.x + r * 0.66, c.y + r * 0.38),
        r * 0.06,
    );
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::LCD_CAVITY, None, &lcd);
    scene.stroke(&Stroke::new(1.5), Affine::IDENTITY, palette::LCD_BORDER, None, &lcd);

    let top_str = match avionics.clock_top_mode {
        ClockTopMode::BusVolts => format!("{:.1}V {:+.0}°C", readings.bus_volts, readings.oat_celsius),
        ClockTopMode::OatCelsius => format!("{:+.0} °C", readings.oat_celsius),
        ClockTopMode::OatFahrenheit => format!("{:+.0} °F", readings.oat_celsius * 1.8 + 32.0),
    };
    let bot_secs = match avionics.clock_bottom_mode {
        ClockBottomMode::Utc => 14 * 3_600 + 22 * 60 + (avionics.flight_timer_sec as u64 % 3_600),
        ClockBottomMode::FlightTimer => avionics.flight_timer_sec as u64,
    };
    let hh = (bot_secs / 3_600) % 24;
    let mm = (bot_secs / 60) % 60;
    let bot_str = format!("{hh:02}:{mm:02}");

    fonts.draw_mid_bold(
        scene,
        &top_str,
        c.x,
        c.y - r * 0.13,
        (r * 0.185) as f32,
        palette::LED_AMBER,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        &bot_str,
        c.x,
        c.y + r * 0.17,
        (r * 0.24) as f32,
        palette::LED_AMBER,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "UTC   FLT   ET",
        c.x,
        c.y + r * 0.56,
        (r * 0.085) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );
}

/// Helper for dual left/right 2.25-in engine gauges (`LEFT` needle pivoted on left side, `RIGHT` needle on right side).
fn draw_dual_arc_ticks(
    scene: &mut Scene,
    center: Point,
    radius: f64,
    deg_start: f64,
    deg_end: f64,
    steps: usize,
    green_range: Option<(f64, f64)>,
) {
    if let Some((g0, g1)) = green_range {
        let d0 = deg_start + (deg_end - deg_start) * g0;
        let d1 = deg_start + (deg_end - deg_start) * g1;
        stroke_arc_cw(scene, center, radius * 0.84, d0, d1, radius * 0.055, palette::ARC_GREEN);
    }
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let deg = deg_start + (deg_end - deg_start) * t;
        let is_end = i == 0 || i == steps;
        let col = if is_end { palette::ARC_RED } else { palette::DIAL_WHITE };
        scene.stroke(
            &Stroke::new(if i % 2 == 0 { radius * 0.024 } else { radius * 0.014 }),
            Affine::IDENTITY,
            col,
            None,
            &Line::new(polar_cw(center, radius * 0.72, deg), polar_cw(center, radius * 0.88, deg)),
        );
    }
}

/// 10. Dual Fuel Quantity (`gauge_face_fuel_qty`, 2.25-in): `LEFT` & `RIGHT` `0–26 GAL`.
pub fn draw_fuel_qty(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
) {
    let (c, r) = dial_frame(scene, rect);
    draw_dual_arc_ticks(scene, c, r, -140.0, -40.0, 6, Some((0.18, 1.0)));
    draw_dual_arc_ticks(scene, c, r, 140.0, 40.0, 6, Some((0.18, 1.0)));

    fonts.draw_mid_bold(
        scene,
        "FUEL QTY",
        c.x,
        c.y - r * 0.42,
        (r * 0.115) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "GAL",
        c.x,
        c.y - r * 0.24,
        (r * 0.095) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        "L",
        c.x - r * 0.44,
        c.y,
        (r * 0.13) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        "R",
        c.x + r * 0.44,
        c.y,
        (r * 0.13) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        "26",
        c.x,
        c.y - r * 0.66,
        (r * 0.11) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        "E",
        c.x,
        c.y + r * 0.64,
        (r * 0.11) as f32,
        palette::ARC_RED,
        TextAlign::Center,
    );

    let (l_deg, r_deg) = fuel_qty_needle_degs(readings.fuel_left_gal, readings.fuel_right_gal);

    let pivot_l = Point::new(c.x - r * 0.18, c.y);
    let pivot_r = Point::new(c.x + r * 0.18, c.y);
    draw_tapered_needle(scene, pivot_l, l_deg, r * 0.64, r * 0.10, r * 0.032, palette::NEEDLE_WHITE);
    draw_tapered_needle(scene, pivot_r, r_deg, r * 0.64, r * 0.10, r * 0.032, palette::NEEDLE_WHITE);
    draw_needle_hub(scene, pivot_l, r * 0.075);
    draw_needle_hub(scene, pivot_r, r * 0.075);
}

/// 11. Dual EGT & Fuel Flow (`gauge_face_egt_ff`, 2.25-in).
pub fn draw_egt_ff(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
) {
    let (c, r) = dial_frame(scene, rect);
    draw_dual_arc_ticks(scene, c, r, -140.0, -40.0, 6, None);
    draw_dual_arc_ticks(scene, c, r, 140.0, 40.0, 6, Some((0.25, 0.68)));

    fonts.draw_mid_bold(
        scene,
        "EGT",
        c.x - r * 0.30,
        c.y - r * 0.25,
        (r * 0.11) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        "FF GPH",
        c.x + r * 0.26,
        c.y - r * 0.25,
        (r * 0.095) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "18",
        c.x + r * 0.36,
        c.y - r * 0.56,
        (r * 0.105) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "0",
        c.x + r * 0.36,
        c.y + r * 0.56,
        (r * 0.105) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );

    let bug_frac = clamp(avionics.egt_ref_bug, 0.0, 1.0);
    let (egt_deg, ff_deg) = egt_ff_needle_degs(readings.egt_fahrenheit, readings.fuel_flow_gph);

    let pivot_l = Point::new(c.x - r * 0.18, c.y);
    let pivot_r = Point::new(c.x + r * 0.18, c.y);
    draw_tapered_needle(
        scene,
        pivot_l,
        -140.0 + bug_frac * 100.0,
        r * 0.66,
        r * 0.06,
        r * 0.024,
        palette::NEEDLE_ORANGE,
    );
    draw_tapered_needle(scene, pivot_l, egt_deg, r * 0.64, r * 0.10, r * 0.032, palette::NEEDLE_WHITE);
    draw_tapered_needle(scene, pivot_r, ff_deg, r * 0.64, r * 0.10, r * 0.032, palette::NEEDLE_WHITE);
    draw_needle_hub(scene, pivot_l, r * 0.075);
    draw_needle_hub(scene, pivot_r, r * 0.075);
}

/// 12. Dual Oil Temperature & Oil Pressure (`gauge_face_oil_tp`, 2.25-in).
pub fn draw_oil_tp(scene: &mut Scene, fonts: &mut AvionicsFonts, rect: Rect, readings: &InstrumentReadings) {
    let (c, r) = dial_frame(scene, rect);
    draw_dual_arc_ticks(scene, c, r, -140.0, -40.0, 6, Some((0.20, 0.90)));
    draw_dual_arc_ticks(scene, c, r, 140.0, 40.0, 6, Some((0.40, 0.82)));

    fonts.draw_mid_bold(
        scene,
        "OIL",
        c.x,
        c.y - r * 0.48,
        (r * 0.12) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "TEMP",
        c.x - r * 0.28,
        c.y - r * 0.24,
        (r * 0.095) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "PRESS",
        c.x + r * 0.28,
        c.y - r * 0.24,
        (r * 0.095) as f32,
        palette::DIAL_MUTED,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "245",
        c.x - r * 0.36,
        c.y - r * 0.56,
        (r * 0.095) as f32,
        palette::ARC_RED,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "115",
        c.x + r * 0.36,
        c.y - r * 0.56,
        (r * 0.095) as f32,
        palette::ARC_RED,
        TextAlign::Center,
    );

    let (temp_deg, press_deg) = oil_tp_needle_degs(readings.oil_temp_fahrenheit, readings.oil_press_psi);

    let pivot_l = Point::new(c.x - r * 0.18, c.y);
    let pivot_r = Point::new(c.x + r * 0.18, c.y);
    draw_tapered_needle(scene, pivot_l, temp_deg, r * 0.64, r * 0.10, r * 0.032, palette::NEEDLE_WHITE);
    draw_tapered_needle(scene, pivot_r, press_deg, r * 0.64, r * 0.10, r * 0.032, palette::NEEDLE_WHITE);
    draw_needle_hub(scene, pivot_l, r * 0.075);
    draw_needle_hub(scene, pivot_r, r * 0.075);
}

/// 13. Dual Vacuum Suction & Ammeter (`gauge_face_vac_amp`, 2.25-in).
pub fn draw_vac_amp(scene: &mut Scene, fonts: &mut AvionicsFonts, rect: Rect, readings: &InstrumentReadings) {
    let (c, r) = dial_frame(scene, rect);
    draw_dual_arc_ticks(scene, c, r, -140.0, -40.0, 6, Some((0.38, 0.62)));
    draw_dual_arc_ticks(scene, c, r, 140.0, 40.0, 6, None);

    fonts.draw_mid_bold(
        scene,
        "VAC",
        c.x - r * 0.28,
        c.y - r * 0.24,
        (r * 0.105) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        "AMPS",
        c.x + r * 0.28,
        c.y - r * 0.24,
        (r * 0.105) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "7",
        c.x - r * 0.36,
        c.y - r * 0.56,
        (r * 0.095) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "3",
        c.x - r * 0.36,
        c.y + r * 0.56,
        (r * 0.095) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "+60",
        c.x + r * 0.36,
        c.y - r * 0.56,
        (r * 0.095) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        "-60",
        c.x + r * 0.36,
        c.y + r * 0.56,
        (r * 0.095) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );

    let (vac_deg, amp_deg) = vac_amp_needle_degs(readings.vacuum_inhg, readings.ammeter_amps);

    let pivot_l = Point::new(c.x - r * 0.18, c.y);
    let pivot_r = Point::new(c.x + r * 0.18, c.y);
    draw_tapered_needle(scene, pivot_l, vac_deg, r * 0.64, r * 0.10, r * 0.032, palette::NEEDLE_WHITE);
    draw_tapered_needle(scene, pivot_r, amp_deg, r * 0.64, r * 0.10, r * 0.032, palette::NEEDLE_WHITE);
    draw_needle_hub(scene, pivot_l, r * 0.075);
    draw_needle_hub(scene, pivot_r, r * 0.075);
    let _ = PI;
}
