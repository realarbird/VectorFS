//! Direct Rust + `vello` port of the web build's `displays.ts`, tag `web-final`
//! (`draw_pfd`, `draw_nd`, `draw_engine`, `draw_engineering`).
//!
//! Used by the detached 2D instrument panel window and developer telemetry views.

use vello::Scene;
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, Stroke};
use vello::peniko::{Color, Fill, Mix};
use vfs_core::geodesy::{Geodetic, distance_bearing};
use vfs_core::math::{DEG, FOOT, KNOT, clamp, wrap_pi, wrap360};
use vfs_core::types::{SimulationSnapshot, VerticalMode, Weather};
use vfs_sim::aircraft::TRAINER;

use crate::fonts::{AvionicsFonts, TextAlign};
use crate::palette;
use crate::state::{KG_PER_US_GAL_100LL, NavAirport, NavRunway, ball_against};

fn fill_and_stroke_box(scene: &mut Scene, xf: Affine, rect: Rect, fill: Color, border: Color) {
    scene.fill(Fill::NonZero, xf, fill, None, &rect);
    let inset = Rect::new(rect.x0 + 0.5, rect.y0 + 0.5, rect.x1 - 0.5, rect.y1 - 0.5);
    scene.stroke(&Stroke::new(1.0), xf, border, None, &inset);
}

fn stroke_line(scene: &mut Scene, xf: Affine, p0: (f64, f64), p1: (f64, f64), color: Color, width: f64) {
    scene.stroke(&Stroke::new(width), xf, color, None, &Line::new(p0, p1));
}

fn draw_waiting(scene: &mut Scene, fonts: &mut AvionicsFonts, xf: Affine, w: f64, h: f64) {
    fonts.draw_aligned_transformed(
        scene,
        xf,
        "AWAITING SENSOR DATA",
        (w * 0.5, h * 0.5),
        (12.0, 600, palette::DISPLAY_MUTED, TextAlign::Center),
    );
}

fn format_us_commas(value: i64) -> String {
    let neg = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + 4);
    if neg {
        out.push('-');
    }
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (digits.len() - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Port of `drawPFD(canvas, snapshot, qnh)` (`460 x 320` logical coordinate frame) into `rect`.
pub fn draw_pfd(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    snapshot: Option<&SimulationSnapshot>,
    qnh: f64,
) {
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::PANEL_BG, None, &rect);
    let (w, h) = (460.0, 320.0);
    let scale = (rect.width() / w).min(rect.height() / h);
    let xf = Affine::translate((
        rect.x0 + (rect.width() - w * scale) * 0.5,
        rect.y0 + (rect.height() - h * scale) * 0.5,
    )) * Affine::scale(scale);

    let Some(snapshot) = snapshot else {
        draw_waiting(scene, fonts, xf, w, h);
        return;
    };

    let s = &snapshot.sensors;
    let ap = &snapshot.autopilot;
    let kias = s.ias / KNOT;
    let feet = s.altitude_indicated / FOOT;
    let fpm = (s.vertical_speed / FOOT) * 60.0;

    // Top FMA mode annunciator strip
    fill_and_stroke_box(scene, xf, Rect::new(0.0, 0.0, 460.0, 26.0), palette::PANEL_BG, palette::PANEL_LINE);
    stroke_line(scene, xf, (150.0, 0.0), (150.0, 26.0), palette::PANEL_LINE, 1.0);
    stroke_line(scene, xf, (310.0, 0.0), (310.0, 26.0), palette::PANEL_LINE, 1.0);

    let lat_text = if ap.enabled { if ap.heading_hold { "HDG" } else { "ROL" } } else { "MANUAL" };
    let vert_text = if ap.enabled {
        match ap.vertical_mode {
            VerticalMode::Altitude => "ALT",
            VerticalMode::VerticalSpeed => "VS",
            VerticalMode::Off => "PIT",
        }
    } else {
        "PFD"
    };
    let thr_text = if ap.enabled && ap.throttle_hold { "AT ASSIST" } else { "TRIM" };
    let fma_col = if ap.enabled { palette::DISPLAY_GREEN } else { palette::DISPLAY_WHITE };
    let thr_col =
        if ap.enabled && ap.throttle_hold { palette::DISPLAY_GREEN } else { palette::DISPLAY_WHITE };

    fonts.draw_aligned_transformed(
        scene,
        xf,
        lat_text,
        (75.0, 13.0),
        (12.0, 600, fma_col, TextAlign::Center),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        vert_text,
        (230.0, 13.0),
        (12.0, 600, fma_col, TextAlign::Center),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        thr_text,
        (385.0, 13.0),
        (12.0, 600, thr_col, TextAlign::Center),
    );

    // Clipped attitude sphere (81, 33, 286 x 230)
    let att_clip = Rect::new(81.0, 33.0, 81.0 + 286.0, 33.0 + 230.0);
    scene.push_layer(Fill::NonZero, Mix::Normal, 1.0, xf, &att_clip);
    let att_xf = xf
        * Affine::translate((224.0, 155.0))
        * Affine::rotate(-s.roll)
        * Affine::translate((0.0, (s.pitch / DEG) * 3.4));
    scene.fill(Fill::NonZero, att_xf, palette::GYRO_SKY, None, &Rect::new(-520.0, -1000.0, 520.0, 0.0));
    scene.fill(Fill::NonZero, att_xf, palette::GYRO_GROUND, None, &Rect::new(-520.0, 0.0, 520.0, 1000.0));
    stroke_line(scene, att_xf, (-520.0, 0.0), (520.0, 0.0), palette::DISPLAY_WHITE, 2.0);

    for angle in (-90_i32..=90).step_by(5) {
        if angle == 0 {
            continue;
        }
        let y = -f64::from(angle) * 3.4;
        let rung_w = if angle % 10 == 0 { 53.0 } else { 26.0 };
        stroke_line(scene, att_xf, (-rung_w, y), (rung_w, y), palette::DISPLAY_WHITE, 1.0);
        if angle % 10 == 0 {
            let lbl = angle.abs().to_string();
            fonts.draw_aligned_transformed(
                scene,
                att_xf,
                &lbl,
                (-rung_w - 8.0, y),
                (10.0, 600, palette::DISPLAY_WHITE, TextAlign::Right),
            );
            fonts.draw_aligned_transformed(
                scene,
                att_xf,
                &lbl,
                (rung_w + 8.0, y),
                (10.0, 600, palette::DISPLAY_WHITE, TextAlign::Left),
            );
        }
    }
    scene.pop_layer();

    // Bank arc & pointer around (224, 155)
    let bank_center_xf = xf * Affine::translate((224.0, 155.0));
    let mut bank_arc = BezPath::new();
    for deg in (-150..=-30).step_by(3) {
        let a = f64::from(deg) * DEG;
        let pt = Point::new(a.cos() * 102.0, a.sin() * 102.0);
        if deg == -150 {
            bank_arc.move_to(pt);
        } else {
            bank_arc.line_to(pt);
        }
    }
    scene.stroke(&Stroke::new(1.0), bank_center_xf, palette::DISPLAY_WHITE, None, &bank_arc);

    for bank in [-60_i32, -45, -30, -20, -10, 0, 10, 20, 30, 45, 60] {
        let a = (-90.0 + f64::from(bank)) * DEG;
        let r_in = if bank.abs() % 30 == 0 { 91.0 } else { 96.0 };
        stroke_line(
            scene,
            bank_center_xf,
            (a.cos() * 102.0, a.sin() * 102.0),
            (a.cos() * r_in, a.sin() * r_in),
            palette::DISPLAY_WHITE,
            1.0,
        );
    }

    let bank_ptr_xf = bank_center_xf * Affine::rotate(-s.roll);
    let mut ptr = BezPath::new();
    ptr.move_to((0.0, -101.0));
    ptr.line_to((-5.0, -111.0));
    ptr.line_to((5.0, -111.0));
    ptr.close_path();
    scene.fill(Fill::NonZero, bank_ptr_xf, palette::DISPLAY_WHITE, None, &ptr);

    // Amber aircraft reference bars
    stroke_line(scene, xf, (178.0, 155.0), (205.0, 155.0), palette::DISPLAY_AMBER, 3.0);
    stroke_line(scene, xf, (205.0, 155.0), (205.0, 162.0), palette::DISPLAY_AMBER, 3.0);
    stroke_line(scene, xf, (243.0, 155.0), (270.0, 155.0), palette::DISPLAY_AMBER, 3.0);
    stroke_line(scene, xf, (243.0, 155.0), (243.0, 162.0), palette::DISPLAY_AMBER, 3.0);
    fill_and_stroke_box(
        scene,
        xf,
        Rect::new(221.0, 152.0, 227.0, 158.0),
        palette::DISPLAY_AMBER,
        palette::DISPLAY_AMBER,
    );

    // Left airspeed tape (7, 44, 66 x 215)
    let (tape_y, tape_h, center_y) = (44.0, 215.0, 155.0);
    let spd_tape_rect = Rect::new(7.0, tape_y, 73.0, tape_y + tape_h);
    fill_and_stroke_box(scene, xf, spd_tape_rect, palette::TAPE_BG, palette::PANEL_LINE);
    scene.push_layer(Fill::NonZero, Mix::Normal, 1.0, xf, &spd_tape_rect);
    let k_start = ((kias - 45.0) / 10.0).floor() as i32 * 10;
    let k_end = (kias + 50.0).ceil() as i32;
    for k in (k_start..k_end).step_by(10) {
        if k < 0 {
            continue;
        }
        let y = center_y + (kias - f64::from(k)) * 2.5;
        if y < tape_y + 5.0 || y > tape_y + tape_h - 4.0 {
            continue;
        }
        stroke_line(scene, xf, (55.0, y), (72.0, y), palette::DISPLAY_WHITE, 1.0);
        fonts.draw_aligned_transformed(
            scene,
            xf,
            &k.to_string(),
            (49.0, y),
            (12.0, 600, palette::DISPLAY_WHITE, TextAlign::Right),
        );
        if y - 12.5 >= tape_y + 4.0 {
            stroke_line(scene, xf, (64.0, y - 12.5), (72.0, y - 12.5), palette::DISPLAY_WHITE, 1.0);
        }
    }

    let mut speed_band = |x0: f64, x1: f64, low: f64, high: f64, color: Color| {
        let top = clamp(center_y + (kias - high) * 2.5, tape_y, tape_y + tape_h);
        let bottom = clamp(center_y + (kias - low) * 2.5, tape_y, tape_y + tape_h);
        if bottom > top {
            scene.fill(Fill::NonZero, xf, color, None, &Rect::new(x0, top, x1, bottom));
        }
    };
    speed_band(69.0, 73.0, TRAINER.v_speeds.stall_clean / KNOT, 129.0, palette::DISPLAY_GREEN);
    speed_band(69.0, 73.0, 129.0, 163.0, palette::DISPLAY_AMBER);
    speed_band(69.0, 73.0, 163.0, 300.0, palette::DISPLAY_RED);
    speed_band(
        65.5,
        68.8,
        TRAINER.v_speeds.stall_landing / KNOT,
        TRAINER.v_speeds.flaps_max / KNOT,
        palette::DISPLAY_WHITE,
    );
    scene.pop_layer();

    fill_and_stroke_box(
        scene,
        xf,
        Rect::new(2.0, 140.0, 72.0, 171.0),
        palette::PANEL_BG,
        palette::DISPLAY_WHITE,
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("{:3.0}", kias.round()),
        (61.0, 155.0),
        (22.0, 700, palette::DISPLAY_WHITE, TextAlign::Right),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        "KIAS",
        (40.0, 266.0),
        (9.0, 600, palette::DISPLAY_MUTED, TextAlign::Center),
    );
    let ap_spd_str = if ap.airspeed / KNOT < 1000.0 {
        format!("{} KT", (ap.airspeed / KNOT).round() as i32)
    } else {
        "---".to_owned()
    };
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &ap_spd_str,
        (39.0, 34.0),
        (11.0, 600, palette::DISPLAY_CYAN, TextAlign::Center),
    );

    // Right altitude tape (386, 44, 67 x 215)
    let alt_tape_rect = Rect::new(386.0, tape_y, 453.0, tape_y + tape_h);
    fill_and_stroke_box(scene, xf, alt_tape_rect, palette::TAPE_BG, palette::PANEL_LINE);
    scene.push_layer(Fill::NonZero, Mix::Normal, 1.0, xf, &alt_tape_rect);
    let a_start = ((feet - 450.0) / 100.0).floor() as i32 * 100;
    let a_end = (feet + 450.0).ceil() as i32;
    for alt in (a_start..a_end).step_by(100) {
        let y = center_y + (feet - f64::from(alt)) * 0.27;
        if y < tape_y + 5.0 || y > tape_y + tape_h - 4.0 {
            continue;
        }
        stroke_line(scene, xf, (387.0, y), (399.0, y), palette::DISPLAY_WHITE, 1.0);
        if !(134.0..=177.0).contains(&y) {
            fonts.draw_aligned_transformed(
                scene,
                xf,
                &alt.to_string(),
                (449.0, y),
                (11.0, 600, palette::DISPLAY_WHITE, TextAlign::Right),
            );
        }
        if y - 13.5 >= tape_y + 4.0 {
            stroke_line(scene, xf, (387.0, y - 13.5), (393.0, y - 13.5), palette::DISPLAY_WHITE, 1.0);
        }
    }
    scene.pop_layer();

    fill_and_stroke_box(
        scene,
        xf,
        Rect::new(384.0, 140.0, 458.0, 171.0),
        palette::PANEL_BG,
        palette::DISPLAY_WHITE,
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format_us_commas(feet.round() as i64),
        (451.0, 155.0),
        (19.0, 700, palette::DISPLAY_WHITE, TextAlign::Right),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format_us_commas((ap.altitude / FOOT).round() as i64),
        (420.0, 34.0),
        (11.0, 600, palette::DISPLAY_CYAN, TextAlign::Center),
    );

    // Vertical speed strip (x = 376)
    stroke_line(scene, xf, (376.0, 67.0), (376.0, 240.0), palette::DISPLAY_MUTED, 1.0);
    for rate in [-2000_i32, -1000, 0, 1000, 2000] {
        let y = 155.0 - f64::from(rate) / 25.0;
        stroke_line(scene, xf, (371.0, y), (381.0, y), palette::DISPLAY_WHITE, 1.0);
    }
    let vy = 155.0 - clamp(fpm, -2200.0, 2200.0) / 25.0;
    let mut v_ptr = BezPath::new();
    v_ptr.move_to((367.0, vy));
    v_ptr.line_to((374.0, vy - 4.0));
    v_ptr.line_to((374.0, vy + 4.0));
    v_ptr.close_path();
    scene.fill(Fill::NonZero, xf, palette::DISPLAY_WHITE, None, &v_ptr);

    let fpm_rounded = (fpm / 10.0).round() as i32 * 10;
    let fpm_str = if fpm_rounded >= 0 { format!("+{fpm_rounded}") } else { fpm_rounded.to_string() };
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &fpm_str,
        (381.0, 250.0),
        (10.0, 600, palette::DISPLAY_WHITE, TextAlign::Right),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        "FPM",
        (381.0, 261.0),
        (8.0, 600, palette::DISPLAY_MUTED, TextAlign::Right),
    );

    // Slip indicator below horizon (y = 246)
    stroke_line(scene, xf, (198.0, 246.0), (250.0, 246.0), palette::DISPLAY_WHITE, 1.0);
    stroke_line(scene, xf, (215.0, 240.0), (215.0, 252.0), palette::DISPLAY_WHITE, 1.0);
    stroke_line(scene, xf, (233.0, 240.0), (233.0, 252.0), palette::DISPLAY_WHITE, 1.0);
    // The ball goes against the side force (`ball_against`).
    let slip_x = 224.0 + clamp(ball_against(s.slip), -0.25, 0.25) * 90.0;
    scene.fill(Fill::NonZero, xf, palette::DISPLAY_WHITE, None, &Circle::new((slip_x, 246.0), 5.0));

    // Horizontal heading tape (82, 267, 285 x 29)
    fill_and_stroke_box(
        scene,
        xf,
        Rect::new(82.0, 267.0, 367.0, 296.0),
        palette::PANEL_BG,
        palette::PANEL_LINE,
    );
    let hdg = s.heading;
    for d in (-40..=40).step_by(5) {
        let direction = wrap360((hdg / 5.0).round() * 5.0 + f64::from(d));
        let delta = wrap_pi((direction - hdg) * DEG) / DEG;
        let x = 224.0 + delta * 3.4;
        if !(85.0..=364.0).contains(&x) {
            continue;
        }
        let dir_int = direction.round() as i32 % 360;
        let tick_y1 = if dir_int % 10 == 0 { 276.0 } else { 272.0 };
        stroke_line(scene, xf, (x, 268.0), (x, tick_y1), palette::DISPLAY_WHITE, 1.0);
        if dir_int % 10 == 0 {
            let lbl = match dir_int {
                0 => "N".to_owned(),
                90 => "E".to_owned(),
                180 => "S".to_owned(),
                270 => "W".to_owned(),
                _ => format!("{:02}", dir_int / 10),
            };
            fonts.draw_aligned_transformed(
                scene,
                xf,
                &lbl,
                (x, 286.0),
                (9.0, 600, palette::DISPLAY_WHITE, TextAlign::Center),
            );
        }
    }
    fill_and_stroke_box(
        scene,
        xf,
        Rect::new(201.0, 268.0, 247.0, 295.0),
        palette::PANEL_BG,
        palette::PANEL_LINE,
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("{:03}", (hdg.round() as i32).rem_euclid(360)),
        (224.0, 281.0),
        (16.0, 700, palette::DISPLAY_WHITE, TextAlign::Center),
    );

    // Bottom readouts
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("{:.3} M", s.mach),
        (7.0, 280.0),
        (10.0, 600, palette::DISPLAY_WHITE, TextAlign::Left),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("TAS {}", (s.tas / KNOT).round() as i32),
        (7.0, 295.0),
        (10.0, 600, palette::DISPLAY_MUTED, TextAlign::Left),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("RA {}", (s.agl / FOOT).round().max(0.0) as i32),
        (83.0, 309.0),
        (11.0, 600, palette::DISPLAY_WHITE, TextAlign::Left),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        "HDG TRUE",
        (224.0, 309.0),
        (9.0, 600, palette::DISPLAY_MUTED, TextAlign::Center),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("{qnh:.1} HPA"),
        (453.0, 309.0),
        (10.0, 600, palette::DISPLAY_CYAN, TextAlign::Right),
    );

    if s.stall > 0.02 {
        fill_and_stroke_box(
            scene,
            xf,
            Rect::new(174.0, 214.0, 274.0, 236.0),
            palette::STALL_BANNER_BG,
            palette::DISPLAY_AMBER,
        );
        fonts.draw_aligned_transformed(
            scene,
            xf,
            "STALL",
            (224.0, 225.0),
            (13.0, 700, palette::DISPLAY_AMBER, TextAlign::Center),
        );
    }
    if !s.valid {
        fill_and_stroke_box(
            scene,
            xf,
            Rect::new(150.0, 129.0, 300.0, 169.0),
            palette::PANEL_BG,
            palette::DISPLAY_RED,
        );
        fonts.draw_aligned_transformed(
            scene,
            xf,
            "ADC / AHRS",
            (225.0, 149.0),
            (15.0, 700, palette::DISPLAY_RED, TextAlign::Center),
        );
    }
}

/// Port of `drawND(canvas, snapshot, airports, runway, weather, history)` (`350 x 320` logical frame) into `rect`.
#[allow(clippy::too_many_arguments)]
pub fn draw_nd(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    snapshot: Option<&SimulationSnapshot>,
    airports: &[NavAirport],
    runway: &NavRunway,
    weather: &Weather,
    history: &[SimulationSnapshot],
) {
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::PANEL_BG, None, &rect);
    let (w, h) = (350.0, 320.0);
    let scale = (rect.width() / w).min(rect.height() / h);
    let xf = Affine::translate((
        rect.x0 + (rect.width() - w * scale) * 0.5,
        rect.y0 + (rect.height() - h * scale) * 0.5,
    )) * Affine::scale(scale);

    let Some(snapshot) = snapshot else {
        draw_waiting(scene, fonts, xf, w, h);
        return;
    };

    let s = &snapshot.sensors;
    let (cx, cy, radius, range) = (175.0, 171.0, 119.0, 10.0 * 1_852.0);

    fonts.draw_aligned_transformed(
        scene,
        xf,
        "GPS",
        (10.0, 15.0),
        (11.0, 600, palette::DISPLAY_GREEN, TextAlign::Left),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("TRK {:03} TRUE", (s.track.round() as i32).rem_euclid(360)),
        (175.0, 15.0),
        (11.0, 600, palette::DISPLAY_WHITE, TextAlign::Center),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        "10 NM",
        (340.0, 15.0),
        (10.0, 600, palette::DISPLAY_CYAN, TextAlign::Right),
    );

    scene.push_layer(Fill::NonZero, Mix::Normal, 1.0, xf, &Circle::new((cx, cy), radius + 5.0));
    scene.stroke(&Stroke::new(1.0), xf, palette::PANEL_LINE, None, &Circle::new((cx, cy), radius));
    scene.stroke(
        &Stroke::new(1.0).with_dashes(0.0, [3.0, 4.0]),
        xf,
        palette::PANEL_LINE,
        None,
        &Circle::new((cx, cy), radius * 0.5),
    );

    let project = |lat: f64, lon: f64| -> (f64, f64) {
        let [distance, bearing] = distance_bearing(s.location, Geodetic { lat, lon, altitude: 0.0 });
        let angle = bearing - s.heading * DEG;
        (cx + ((angle.sin() * distance) / range) * radius, cy - ((angle.cos() * distance) / range) * radius)
    };

    // Breadcrumb flight path history
    let start_idx = history.len().saturating_sub(1_800);
    let mut trail = BezPath::new();
    for (idx, sample) in history[start_idx..].iter().enumerate() {
        let (x, y) = project(sample.sensors.location.lat, sample.sensors.location.lon);
        if idx == 0 {
            trail.move_to((x, y));
        } else {
            trail.line_to((x, y));
        }
    }
    scene.stroke(&Stroke::new(1.0), xf, palette::TRAIL_GRAY, None, &trail);

    for airport in airports {
        let (x, y) = project(airport.lat, airport.lon);
        if (x - cx).hypot(y - cy) > radius {
            continue;
        }
        stroke_line(scene, xf, (x - 4.0, y), (x + 4.0, y), palette::DISPLAY_WHITE, 1.0);
        stroke_line(scene, xf, (x, y - 4.0), (x, y + 4.0), palette::DISPLAY_WHITE, 1.0);
        fonts.draw_aligned_transformed(
            scene,
            xf,
            &airport.icao,
            (x + 7.0, y - 6.0),
            (10.0, 600, palette::DISPLAY_WHITE, TextAlign::Left),
        );
    }

    let (x0, y0) = project(runway.lat, runway.lon);
    let (x1, y1) = project(runway.end_lat, runway.end_lon);
    stroke_line(scene, xf, (x0, y0), (x1, y1), palette::DISPLAY_CYAN, 4.0);

    let [rd, rb] = distance_bearing(s.location, Geodetic { lat: runway.lat, lon: runway.lon, altitude: 0.0 });
    let dh = wrap_pi((s.track - s.heading) * DEG);
    stroke_line(
        scene,
        xf,
        (cx, cy),
        (
            cx + ((dh.sin() * s.ground_speed * 120.0) / range) * radius,
            cy - ((dh.cos() * s.ground_speed * 120.0) / range) * radius,
        ),
        palette::DISPLAY_GREEN,
        1.0,
    );
    scene.pop_layer();

    for bearing in (0..360).step_by(10) {
        let a = (f64::from(bearing) - s.heading - 90.0) * DEG;
        stroke_line(
            scene,
            xf,
            (cx + a.cos() * radius, cy + a.sin() * radius),
            (cx + a.cos() * (radius - 6.0), cy + a.sin() * (radius - 6.0)),
            palette::DISPLAY_WHITE,
            1.0,
        );
        if bearing % 30 == 0 {
            let lbl = match bearing {
                0 => "N".to_owned(),
                90 => "E".to_owned(),
                180 => "S".to_owned(),
                270 => "W".to_owned(),
                _ => format!("{:02}", bearing / 10),
            };
            fonts.draw_aligned_transformed(
                scene,
                xf,
                &lbl,
                (cx + a.cos() * (radius - 17.0), cy + a.sin() * (radius - 17.0)),
                (11.0, 600, palette::DISPLAY_WHITE, TextAlign::Center),
            );
        }
    }

    let mut ship = BezPath::new();
    ship.move_to((cx, cy - 12.0));
    ship.line_to((cx - 7.0, cy + 9.0));
    ship.line_to((cx, cy + 5.0));
    ship.line_to((cx + 7.0, cy + 9.0));
    ship.close_path();
    scene.fill(Fill::NonZero, xf, palette::DISPLAY_AMBER, None, &ship);

    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("GS {}", (s.ground_speed / KNOT).round() as i32),
        (10.0, 40.0),
        (11.0, 600, palette::DISPLAY_WHITE, TextAlign::Left),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("TAS {}", (s.tas / KNOT).round() as i32),
        (10.0, 56.0),
        (10.0, 600, palette::DISPLAY_MUTED, TextAlign::Left),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!(
            "{:03}/{} KT",
            (weather.wind_direction.round() as i32).rem_euclid(360),
            (weather.wind_speed / KNOT).round() as i32
        ),
        (340.0, 40.0),
        (10.0, 600, palette::DISPLAY_WHITE, TextAlign::Right),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("RWY {}", runway.id),
        (10.0, 302.0),
        (11.0, 600, palette::DISPLAY_CYAN, TextAlign::Left),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("{:.1} NM", rd / 1_852.0),
        (340.0, 285.0),
        (12.0, 600, palette::DISPLAY_WHITE, TextAlign::Right),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("BRG {:03}", (wrap360(rb / DEG).round() as i32).rem_euclid(360)),
        (340.0, 302.0),
        (10.0, 600, palette::DISPLAY_MUTED, TextAlign::Right),
    );
}

/// Port of `drawEngine(canvas, snapshot)` (`170 x 320` logical frame) into `rect`.
pub fn draw_engine(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    snapshot: Option<&SimulationSnapshot>,
) {
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::PANEL_BG, None, &rect);
    let (w, h) = (170.0, 320.0);
    let scale = (rect.width() / w).min(rect.height() / h);
    let xf = Affine::translate((
        rect.x0 + (rect.width() - w * scale) * 0.5,
        rect.y0 + (rect.height() - h * scale) * 0.5,
    )) * Affine::scale(scale);

    let Some(snapshot) = snapshot else {
        draw_waiting(scene, fonts, xf, w, h);
        return;
    };

    let s = &snapshot.sensors;
    fonts.draw_aligned_transformed(
        scene,
        xf,
        "POWERPLANT",
        (85.0, 15.0),
        (10.0, 600, palette::DISPLAY_MUTED, TextAlign::Center),
    );

    let (cx, cy, r) = (85.0, 100.0, 57.0);
    for n in (0..=3000).step_by(100) {
        let a = (-220.0 + (f64::from(n) / 3000.0) * 260.0) * DEG;
        let color = if n >= 2700 {
            palette::DISPLAY_RED
        } else if n >= 2100 {
            palette::DISPLAY_GREEN
        } else {
            palette::DISPLAY_WHITE
        };
        let tick_len = if n % 500 == 0 { 9.0 } else { 4.0 };
        stroke_line(
            scene,
            xf,
            (cx + a.cos() * r, cy + a.sin() * r),
            (cx + a.cos() * (r - tick_len), cy + a.sin() * (r - tick_len)),
            color,
            2.0,
        );
        if n % 1000 == 0 {
            fonts.draw_aligned_transformed(
                scene,
                xf,
                &(n / 100).to_string(),
                (cx + a.cos() * (r - 20.0), cy + a.sin() * (r - 20.0)),
                (10.0, 600, palette::DISPLAY_MUTED, TextAlign::Center),
            );
        }
    }

    let a = (-220.0 + (clamp(s.rpm, 0.0, 3000.0) / 3000.0) * 260.0) * DEG;
    stroke_line(
        scene,
        xf,
        (cx, cy),
        (cx + a.cos() * (r - 12.0), cy + a.sin() * (r - 12.0)),
        palette::DISPLAY_WHITE,
        2.0,
    );
    let rpm_col = if s.rpm > 2700.0 { palette::DISPLAY_RED } else { palette::DISPLAY_WHITE };
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("{}", s.rpm.round() as i32),
        (cx, 143.0),
        (22.0, 700, rpm_col, TextAlign::Center),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        "RPM",
        (cx, 163.0),
        (10.0, 600, palette::DISPLAY_MUTED, TextAlign::Center),
    );

    let rows: [(&str, String, &str); 5] = [
        ("FUEL", format!("{:.1}", s.fuel / KG_PER_US_GAL_100LL), "US GAL"),
        ("FLOW", format!("{:.1}", (s.fuel_flow * 3600.0) / KG_PER_US_GAL_100LL), "GPH"),
        ("THR", format!("{}", (s.throttle * 100.0).round() as i32), "%"),
        ("FLAPS", format!("{}", (s.flaps * 30.0).round() as i32), "DEG"),
        ("TRIM", format!("{}", (s.trim * 100.0).round() as i32), "%"),
    ];

    for (i, (label, value, unit)) in rows.iter().enumerate() {
        let y = 191.0 + i as f64 * 25.0;
        stroke_line(scene, xf, (12.0, y - 12.0), (158.0, y - 12.0), palette::PANEL_LINE, 1.0);
        fonts.draw_aligned_transformed(
            scene,
            xf,
            label,
            (12.0, y),
            (9.0, 600, palette::DISPLAY_MUTED, TextAlign::Left),
        );
        fonts.draw_aligned_transformed(
            scene,
            xf,
            value,
            (128.0, y),
            (14.0, 600, palette::DISPLAY_WHITE, TextAlign::Right),
        );
        fonts.draw_aligned_transformed(
            scene,
            xf,
            unit,
            (158.0, y),
            (8.0, 600, palette::DISPLAY_MUTED, TextAlign::Right),
        );
    }
}

/// Port of `drawEngineering(canvas, history)` (`800 x 160` logical frame) into `rect`.
pub fn draw_engineering(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    history: &[SimulationSnapshot],
) {
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::PANEL_BG, None, &rect);
    let (w, h) = (800.0, 160.0);
    let scale = (rect.width() / w).min(rect.height() / h);
    let xf = Affine::translate((
        rect.x0 + (rect.width() - w * scale) * 0.5,
        rect.y0 + (rect.height() - h * scale) * 0.5,
    )) * Affine::scale(scale);

    fonts.draw_aligned_transformed(
        scene,
        xf,
        "ALTITUDE HISTORY / MSL",
        (10.0, 12.0),
        (10.0, 600, palette::DISPLAY_MUTED, TextAlign::Left),
    );

    let start_idx = history.len().saturating_sub(1_200);
    let points = &history[start_idx..];
    if points.len() < 2 {
        return;
    }

    let mut min_msl = f64::INFINITY;
    let mut max_msl = f64::NEG_INFINITY;
    for p in points {
        min_msl = min_msl.min(p.sensors.msl);
        max_msl = max_msl.max(p.sensors.msl);
    }
    if max_msl - min_msl < 20.0 {
        min_msl -= 10.0;
        max_msl += 10.0;
    }

    for i in 0..4 {
        let y = 30.0 + f64::from(i) * 35.0;
        stroke_line(scene, xf, (65.0, y), (790.0, y), palette::PANEL_LINE, 1.0);
        let alt_ft = ((max_msl - ((max_msl - min_msl) * f64::from(i)) / 3.0) / FOOT).round() as i32;
        fonts.draw_aligned_transformed(
            scene,
            xf,
            &alt_ft.to_string(),
            (55.0, y),
            (9.0, 600, palette::DISPLAY_MUTED, TextAlign::Right),
        );
    }

    let t0 = points[0].state.time;
    let t1 = points[points.len() - 1].state.time;
    let dt = (t1 - t0).max(0.01);
    let mut path = BezPath::new();
    for (i, p) in points.iter().enumerate() {
        let x = 65.0 + ((p.state.time - t0) / dt) * 725.0;
        let y = 135.0 - ((p.sensors.msl - min_msl) / (max_msl - min_msl)) * 105.0;
        if i == 0 {
            path.move_to((x, y));
        } else {
            path.line_to((x, y));
        }
    }
    scene.stroke(&Stroke::new(1.5), xf, palette::DISPLAY_GREEN, None, &path);

    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("{} S", t0.round() as i32),
        (65.0, 151.0),
        (9.0, 600, palette::DISPLAY_MUTED, TextAlign::Left),
    );
    fonts.draw_aligned_transformed(
        scene,
        xf,
        &format!("{} S", t1.round() as i32),
        (790.0, 151.0),
        (9.0, 600, palette::DISPLAY_MUTED, TextAlign::Right),
    );
}
