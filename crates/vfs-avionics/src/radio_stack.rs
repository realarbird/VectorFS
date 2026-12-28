//! Vector renderer for the 6 rectangular cockpit displays:
//! Glareshield Annunciator, NAV/COM 1 LCD, Moving-Map GPS, Mode C/S Transponder,
//! Two-Axis Autopilot Mode Controller, and Wet Magnetic Compass Window.

use vello::Scene;
use vello::kurbo::{Affine, BezPath, Circle, Line, Rect, RoundedRect, Stroke};
use vello::peniko::{Fill, Mix};
use vfs_core::geodesy::{Geodetic, distance_bearing};
use vfs_core::math::{DEG, FOOT, wrap_pi, wrap360};
use vfs_core::types::VerticalMode;

use crate::fonts::{AvionicsFonts, TextAlign};
use crate::palette;
use crate::signals::Coupled;
use crate::state::{AvionicsState, CdiSource, InstrumentReadings, NavAirport, NavRunway, XpdrMode};

/// Identifiers for the 6 rectangular display quads in `trainer180_cockpit.glb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayRectKind {
    Annunciator,
    NavCom,
    GpsMap,
    Transponder,
    Autopilot,
    WetCompass,
}

impl DisplayRectKind {
    pub const ALL: [Self; 6] =
        [Self::Annunciator, Self::NavCom, Self::GpsMap, Self::Transponder, Self::Autopilot, Self::WetCompass];

    /// Matching mesh name in `trainer180_cockpit.glb`.
    pub const fn mesh_name(self) -> &'static str {
        match self {
            Self::Annunciator => "display_face_annunciator",
            Self::NavCom => "display_face_navcom",
            Self::GpsMap => "display_face_gps",
            Self::Transponder => "display_face_xpdr",
            Self::Autopilot => "display_face_ap",
            Self::WetCompass => "compass_window_quad",
        }
    }
}

/// Dispatches rendering of any [`DisplayRectKind`] into `rect`.
#[allow(clippy::too_many_arguments)]
pub fn draw_rectangular_display(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    kind: DisplayRectKind,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
    airports: &[NavAirport],
    runway: &NavRunway,
) {
    match kind {
        DisplayRectKind::Annunciator => draw_annunciator(scene, fonts, rect, readings),
        DisplayRectKind::NavCom => draw_navcom_lcd(scene, fonts, rect, readings, avionics),
        DisplayRectKind::GpsMap => {
            draw_gps_moving_map(scene, fonts, rect, readings, avionics, airports, runway)
        }
        DisplayRectKind::Transponder => draw_transponder_lcd(scene, fonts, rect, readings, avionics),
        DisplayRectKind::Autopilot => draw_autopilot_lcd(scene, fonts, rect, readings),
        DisplayRectKind::WetCompass => draw_wet_compass(scene, fonts, rect, readings),
    }
}

fn fill_lcd_frame(scene: &mut Scene, rect: Rect) {
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::LCD_CAVITY, None, &rect);
    let inset = Rect::new(rect.x0 + 1.0, rect.y0 + 1.0, rect.x1 - 1.0, rect.y1 - 1.0);
    scene.stroke(&Stroke::new(1.5), Affine::IDENTITY, palette::LCD_BORDER, None, &inset);
}

/// 1. Glareshield Warning & Caution Annunciator (`display_face_annunciator`).
pub fn draw_annunciator(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
) {
    fill_lcd_frame(scene, rect);
    let powered = readings.power.annunciators;
    let cells: [(&str, bool, bool); 6] = [
        ("LOW FUEL L", powered && readings.low_fuel_l, false),
        ("OIL PRESS", powered && readings.low_oil_press, true),
        ("LOW VACUUM", powered && readings.low_vacuum, false),
        ("LOW FUEL R", powered && readings.low_fuel_r, false),
        ("LOW VOLTS", powered && readings.low_volts, true),
        ("STALL WARN", powered && readings.stall_warning, true),
    ];

    let cols = 3_usize;
    let rows = 2_usize;
    let pad = (rect.height() * 0.08).max(2.0);
    let cell_w = (rect.width() - pad * 4.0) / cols as f64;
    let cell_h = (rect.height() - pad * 3.0) / rows as f64;

    for (idx, (label, lit, is_red)) in cells.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let x0 = rect.x0 + pad + col as f64 * (cell_w + pad);
        let y0 = rect.y0 + pad + row as f64 * (cell_h + pad);
        let r = RoundedRect::from_rect(Rect::new(x0, y0, x0 + cell_w, y0 + cell_h), 3.0);
        scene.fill(Fill::NonZero, Affine::IDENTITY, palette::ANNUN_CELL_OFF, None, &r);
        scene.stroke(&Stroke::new(1.0), Affine::IDENTITY, palette::LCD_BORDER, None, &r);

        let text_col = if *lit {
            if *is_red { palette::ANNUN_WARNING_RED } else { palette::ANNUN_CAUTION_AMBER }
        } else {
            palette::LED_AMBER_DIM
        };
        fonts.draw_mid_bold(
            scene,
            label,
            x0 + cell_w * 0.5,
            y0 + cell_h * 0.5,
            (cell_h * 0.44) as f32,
            text_col,
            TextAlign::Center,
        );
    }
}

/// 2. NAV/COM 1 Active & Standby Frequency LCD (`display_face_navcom`).
pub fn draw_navcom_lcd(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
) {
    fill_lcd_frame(scene, rect);
    if !readings.power.nav_com {
        return;
    }

    let w = rect.width();
    let h = rect.height();
    let mid_y = rect.y0 + h * 0.50;
    scene.stroke(
        &Stroke::new(1.2),
        Affine::IDENTITY,
        palette::LCD_BORDER,
        None,
        &Line::new((rect.x0 + 6.0, mid_y), (rect.x1 - 6.0, mid_y)),
    );

    // Top half: COM 1 Active & Standby
    fonts.draw_mid_bold(
        scene,
        "COM 1 ACT",
        rect.x0 + 10.0,
        rect.y0 + h * 0.11,
        (h * 0.085) as f32,
        palette::DIAL_MUTED,
        TextAlign::Left,
    );
    fonts.draw_mid_bold(
        scene,
        "TX",
        rect.x1 - 10.0,
        rect.y0 + h * 0.11,
        (h * 0.085) as f32,
        palette::LED_GREEN,
        TextAlign::Right,
    );
    fonts.draw_mid_bold(
        scene,
        &AvionicsState::format_com_khz(avionics.com1_active_khz),
        rect.x0 + w * 0.50,
        rect.y0 + h * 0.24,
        (h * 0.155) as f32,
        palette::LED_GREEN,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        &format!("STBY {}", AvionicsState::format_com_khz(avionics.com1_stby_khz)),
        rect.x0 + w * 0.50,
        rect.y0 + h * 0.40,
        (h * 0.110) as f32,
        palette::LED_AMBER,
        TextAlign::Center,
    );

    // Bottom half: NAV 1 Active & Standby
    let cdi_tag = match avionics.cdi_source {
        CdiSource::Gps => "GPS",
        CdiSource::Vloc => "VLOC",
    };
    fonts.draw_mid_bold(
        scene,
        "NAV 1 ACT",
        rect.x0 + 10.0,
        mid_y + h * 0.11,
        (h * 0.085) as f32,
        palette::DIAL_MUTED,
        TextAlign::Left,
    );
    // The station by its Morse, and the DME, once they're heard.
    let heard = match (&readings.nav_ident, &readings.dme) {
        (_, Some((ident, nm))) => Some(format!("{ident} {nm:.1}")),
        (Some(ident), None) => Some(ident.clone()),
        (None, None) => None,
    };
    if let Some(heard) = heard {
        fonts.draw_mid_bold(
            scene,
            &heard,
            rect.x0 + w * 0.58,
            mid_y + h * 0.11,
            (h * 0.085) as f32,
            palette::LED_GREEN,
            TextAlign::Center,
        );
    }
    fonts.draw_mid_bold(
        scene,
        cdi_tag,
        rect.x1 - 10.0,
        mid_y + h * 0.11,
        (h * 0.085) as f32,
        palette::GPS_CYAN,
        TextAlign::Right,
    );
    fonts.draw_mid_bold(
        scene,
        &AvionicsState::format_nav_khz(avionics.nav1_active_khz),
        rect.x0 + w * 0.50,
        mid_y + h * 0.24,
        (h * 0.155) as f32,
        palette::LED_GREEN,
        TextAlign::Center,
    );
    fonts.draw_mid(
        scene,
        &format!("STBY {}", AvionicsState::format_nav_khz(avionics.nav1_stby_khz)),
        rect.x0 + w * 0.50,
        mid_y + h * 0.40,
        (h * 0.110) as f32,
        palette::LED_AMBER,
        TextAlign::Center,
    );
}

/// Draws an aviation Direct-To (`D` pierced by a horizontal right arrow) vector glyph centered vertically at `cy`.
fn draw_direct_to_glyph(scene: &mut Scene, x0: f64, cy: f64, size: f64, color: vello::peniko::Color) -> f64 {
    let h = size;
    let d_w = size * 0.72;
    let mut d_path = BezPath::new();
    d_path.move_to((x0, cy - h * 0.46));
    d_path.line_to((x0 + d_w * 0.52, cy - h * 0.46));
    d_path.curve_to(
        (x0 + d_w * 1.05, cy - h * 0.46),
        (x0 + d_w * 1.05, cy + h * 0.46),
        (x0 + d_w * 0.52, cy + h * 0.46),
    );
    d_path.line_to((x0, cy + h * 0.46));
    d_path.close_path();
    scene.stroke(&Stroke::new((size * 0.13).max(1.6)), Affine::IDENTITY, color, None, &d_path);

    // Horizontal arrow shaft piercing the right side of the 'D'
    let shaft_x0 = x0 + d_w * 0.28;
    let tip_x = x0 + size * 1.38;
    scene.stroke(
        &Stroke::new((size * 0.13).max(1.6)),
        Affine::IDENTITY,
        color,
        None,
        &Line::new((shaft_x0, cy), (tip_x - size * 0.28, cy)),
    );
    let mut head = BezPath::new();
    head.move_to((tip_x, cy));
    head.line_to((tip_x - size * 0.36, cy - size * 0.24));
    head.line_to((tip_x - size * 0.36, cy + size * 0.24));
    head.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, color, None, &head);
    x0 + size * 1.56
}

/// 3. Moving-Map GPS Display (`display_face_gps`).
pub fn draw_gps_moving_map(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
    airports: &[NavAirport],
    runway: &NavRunway,
) {
    fill_lcd_frame(scene, rect);
    if !readings.power.gps {
        return;
    }

    let w = rect.width();
    let h = rect.height();
    let header_h = h * 0.16;
    let footer_h = h * 0.18;
    let map_rect = Rect::new(rect.x0 + 2.0, rect.y0 + header_h, rect.x1 - 2.0, rect.y1 - footer_h);

    // Header bar: Direct-To vector glyph + active waypoint + range
    scene.stroke(
        &Stroke::new(1.0),
        Affine::IDENTITY,
        palette::LCD_BORDER,
        None,
        &Line::new((rect.x0 + 2.0, map_rect.y0), (rect.x1 - 2.0, map_rect.y0)),
    );
    let wpt_x =
        draw_direct_to_glyph(scene, rect.x0 + 10.0, rect.y0 + header_h * 0.5, h * 0.088, palette::GPS_COURSE);
    fonts.draw_mid_bold(
        scene,
        &readings.active_waypoint_id,
        wpt_x,
        rect.y0 + header_h * 0.5,
        (h * 0.085) as f32,
        palette::GPS_COURSE,
        TextAlign::Left,
    );
    fonts.draw_mid_bold(
        scene,
        &format!("{} NM", avionics.map_range_nm),
        rect.x1 - 8.0,
        rect.y0 + header_h * 0.5,
        (h * 0.082) as f32,
        palette::GPS_CYAN,
        TextAlign::Right,
    );

    // Clipped moving map canvas
    scene.push_layer(Fill::NonZero, Mix::Normal, 1.0, Affine::IDENTITY, &map_rect);
    let cx = map_rect.center().x;
    let cy = map_rect.center().y + map_rect.height() * 0.10;
    let map_r = map_rect.width().min(map_rect.height()) * 0.42;
    let range_m = f64::from(avionics.map_range_nm.max(1)) * 1_852.0;

    scene.stroke(
        &Stroke::new(1.2),
        Affine::IDENTITY,
        palette::LCD_BORDER,
        None,
        &Circle::new((cx, cy), map_r),
    );
    scene.stroke(
        &Stroke::new(1.0),
        Affine::IDENTITY,
        palette::LCD_BORDER,
        None,
        &Circle::new((cx, cy), map_r * 0.5),
    );

    let project = |lat: f64, lon: f64| -> (f64, f64) {
        let [dist_m, brg_rad] = distance_bearing(readings.location, Geodetic { lat, lon, altitude: 0.0 });
        let rel = brg_rad - readings.true_heading_deg * DEG;
        (cx + (rel.sin() * dist_m / range_m) * map_r, cy - (rel.cos() * dist_m / range_m) * map_r)
    };

    // The line the GPS leads along, and the flight's runway
    if let Some(direct) = &avionics.direct {
        let [from, to] = [direct.from, direct.to].map(|place| project(place.lat, place.lon));
        scene.stroke(&Stroke::new(2.0), Affine::IDENTITY, palette::GPS_COURSE, None, &Line::new(from, to));
    }
    let (rx0, ry0) = project(runway.lat, runway.lon);
    let (rx1, ry1) = project(runway.end_lat, runway.end_lon);
    scene.stroke(
        &Stroke::new(3.5),
        Affine::IDENTITY,
        palette::GPS_CYAN,
        None,
        &Line::new((rx0, ry0), (rx1, ry1)),
    );

    for apt in airports {
        let (ax, ay) = project(apt.lat, apt.lon);
        if (ax - cx).hypot(ay - cy) <= map_r * 1.25 {
            scene.stroke(
                &Stroke::new(1.5),
                Affine::IDENTITY,
                palette::GPS_CYAN,
                None,
                &Circle::new((ax, ay), 4.0),
            );
            fonts.draw_mid_bold(
                scene,
                &apt.icao,
                ax + 7.0,
                ay - 4.0,
                (h * 0.070) as f32,
                palette::DIAL_WHITE,
                TextAlign::Left,
            );
        }
    }

    // Ownship chevron
    let mut ship = BezPath::new();
    ship.move_to((cx, cy - 8.0));
    ship.line_to((cx - 6.0, cy + 7.0));
    ship.line_to((cx, cy + 4.0));
    ship.line_to((cx + 6.0, cy + 7.0));
    ship.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::DIAL_WHITE, None, &ship);
    scene.pop_layer();

    // Footer bar: DIS, DTK, GS
    scene.stroke(
        &Stroke::new(1.0),
        Affine::IDENTITY,
        palette::LCD_BORDER,
        None,
        &Line::new((rect.x0 + 2.0, map_rect.y1), (rect.x1 - 2.0, map_rect.y1)),
    );
    let fy = map_rect.y1 + footer_h * 0.5;
    fonts.draw_mid_bold(
        scene,
        &format!("DIS {:.1}", readings.active_distance_nm),
        rect.x0 + 8.0,
        fy,
        (h * 0.078) as f32,
        palette::LED_GREEN,
        TextAlign::Left,
    );
    fonts.draw_mid_bold(
        scene,
        &format!("DTK {:03.0}", readings.active_track_deg.round()),
        rect.x0 + w * 0.50,
        fy,
        (h * 0.078) as f32,
        palette::DIAL_WHITE,
        TextAlign::Center,
    );
    fonts.draw_mid_bold(
        scene,
        &format!("GS {:02.0}", readings.ground_speed_knots.round()),
        rect.x1 - 8.0,
        fy,
        (h * 0.078) as f32,
        palette::GPS_CYAN,
        TextAlign::Right,
    );
}

/// 4. Mode C/S Digital Transponder Display (`display_face_xpdr`).
pub fn draw_transponder_lcd(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
) {
    fill_lcd_frame(scene, rect);
    if !readings.power.transponder || avionics.xpdr_mode == XpdrMode::Off {
        return;
    }

    let w = rect.width();
    let h = rect.height();
    let cy = rect.center().y;

    fonts.draw_mid_bold(
        scene,
        avionics.xpdr_mode.label(),
        rect.x0 + 10.0,
        cy - h * 0.14,
        (h * 0.24) as f32,
        palette::LED_AMBER,
        TextAlign::Left,
    );
    let reply_str = if avionics.xpdr_ident { "IDENT" } else { "R" };
    fonts.draw_mid_bold(
        scene,
        reply_str,
        rect.x0 + 10.0,
        cy + h * 0.22,
        (h * 0.20) as f32,
        palette::LED_GREEN,
        TextAlign::Left,
    );

    let code_str = avionics.xpdr_octal_string();
    fonts.draw_mid_bold(
        scene,
        &code_str,
        rect.x0 + w * 0.48,
        cy,
        (h * 0.50) as f32,
        palette::LED_AMBER,
        TextAlign::Center,
    );

    // Active digit cursor underline
    let cur = (avionics.xpdr_cursor % 4) as f64;
    let digit_w = h * 0.30;
    let start_x = rect.x0 + w * 0.48 - digit_w * 2.0 + cur * digit_w;
    scene.stroke(
        &Stroke::new(2.0),
        Affine::IDENTITY,
        palette::LED_AMBER,
        None,
        &Line::new(
            (start_x + digit_w * 0.08, rect.y1 - h * 0.14),
            (start_x + digit_w * 0.92, rect.y1 - h * 0.14),
        ),
    );

    if avionics.xpdr_mode == XpdrMode::Alt {
        let fl = (readings.pressure_altitude_ft / 100.0).round() as i32;
        fonts.draw_mid_bold(
            scene,
            &format!("FL {:03}", fl.max(0)),
            rect.x1 - 10.0,
            cy,
            (h * 0.25) as f32,
            palette::LED_AMBER,
            TextAlign::Right,
        );
    }
}

/// 5. Two-Axis Autopilot Mode Controller Display (`display_face_ap`).
pub fn draw_autopilot_lcd(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
) {
    fill_lcd_frame(scene, rect);
    if !readings.power.autopilot {
        return;
    }

    let w = rect.width();
    let h = rect.height();
    let cy = rect.center().y;
    let ap = &readings.autopilot;

    // What's chosen shows with the autopilot off too, in amber: switching it on flies it.
    let coupling = readings.signals.coupling;
    let course = coupling.map(|c| (c.course, if c.approach { "APR" } else { "NAV" }));
    let ap_col = if ap.enabled { palette::LED_GREEN } else { palette::LED_AMBER };
    let (lat_mode, lat_col) = match (course, ap.heading_hold, ap.enabled) {
        (Some((Coupled::On, name)), ..) => (name, ap_col),
        (Some((Coupled::Lost { lit }, name)), ..) => (if lit { name } else { "" }, palette::LED_AMBER),
        (_, true, _) => ("HDG", ap_col),
        (_, false, true) => ("---", ap_col),
        (_, false, false) => ("MAN", ap_col),
    };
    let slope = coupling.and_then(|c| c.slope);
    let vert_mode = match ap.vertical_mode {
        _ if slope == Some(Coupled::On) => "GS",
        VerticalMode::Altitude => "ALT",
        VerticalMode::VerticalSpeed => "VS",
        VerticalMode::Off => "---",
    };

    let size = (h * 0.42) as f32;
    if let Some(lit) = readings.signals.autopilot_off {
        if lit {
            fonts.draw_mid_bold(
                scene,
                "AP OFF",
                rect.x0 + 10.0,
                cy,
                size,
                palette::LED_AMBER,
                TextAlign::Left,
            );
        }
    } else {
        fonts.draw_mid_bold(scene, lat_mode, rect.x0 + 10.0, cy, size, lat_col, TextAlign::Left);
        let engaged = if ap.enabled { "AP" } else { "FD" };
        fonts.draw_mid_bold(scene, engaged, rect.x0 + w * 0.28, cy, size, ap_col, TextAlign::Center);
    }
    // What waits for its needle, under what flies until then, and what the vertical mode can't do.
    let mut under = |text: &str, x: f64, align| {
        let (y, size) = (rect.y1 - h * 0.13, (h * 0.2) as f32);
        fonts.draw_mid_bold(scene, text, x, y, size, palette::LED_AMBER, align);
    };
    if let Some((Coupled::Armed, name)) = course {
        under(&format!("{name} ARM"), rect.x0 + 10.0, TextAlign::Left);
    }
    if readings.signals.low_speed {
        under("LOW SPD", rect.x0 + w * 0.46, TextAlign::Center);
    } else if slope == Some(Coupled::Armed) {
        under("GS ARM", rect.x0 + w * 0.46, TextAlign::Center);
    }
    if ap.throttle_hold {
        fonts.draw_mid_bold(scene, "SPD", rect.x0 + w * 0.6, cy, size, ap_col, TextAlign::Center);
    }
    fonts.draw_mid_bold(
        scene,
        vert_mode,
        rect.x0 + w * 0.46,
        cy,
        (h * 0.42) as f32,
        ap_col,
        TextAlign::Center,
    );

    let sel_str = if ap.vertical_mode == VerticalMode::VerticalSpeed {
        let fpm = ((ap.vertical_speed / FOOT) * 60.0).round() as i32;
        format!("{fpm:+5} FPM")
    } else {
        let alt_ft = ((ap.altitude / FOOT) / 10.0).round() as i32 * 10;
        format!("{alt_ft:5} FT")
    };
    fonts.draw_mid_bold(
        scene,
        &sel_str,
        rect.x1 - 10.0,
        cy,
        (h * 0.42) as f32,
        palette::LED_AMBER,
        TextAlign::Right,
    );
}

/// 6. Wet Magnetic Compass Window (`compass_window_quad`).
pub fn draw_wet_compass(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    rect: Rect,
    readings: &InstrumentReadings,
) {
    fill_lcd_frame(scene, rect);
    scene.push_layer(Fill::NonZero, Mix::Normal, 1.0, Affine::IDENTITY, &rect);

    let cx = rect.center().x;
    let cy = rect.center().y;
    let h = rect.height();
    let px_per_deg = rect.width() / 55.0;
    let hdg = readings.wet_compass_deg;

    for offset in (-35..=35).step_by(5) {
        let mark_deg = wrap360((hdg / 5.0).round() * 5.0 + f64::from(offset));
        let delta = wrap_pi((mark_deg - hdg) * DEG) / DEG;
        let x = cx + delta * px_per_deg;
        let deg_int = mark_deg.round() as i32 % 360;
        let is_major = deg_int % 10 == 0;
        let tick_h = if is_major { h * 0.28 } else { h * 0.16 };
        scene.stroke(
            &Stroke::new(1.8),
            Affine::IDENTITY,
            palette::DIAL_WHITE,
            None,
            &Line::new((x, rect.y0 + 3.0), (x, rect.y0 + 3.0 + tick_h)),
        );
        if deg_int % 30 == 0 {
            let lbl = match deg_int {
                0 => "N".to_owned(),
                90 => "E".to_owned(),
                180 => "S".to_owned(),
                270 => "W".to_owned(),
                _ => (deg_int / 10).to_string(),
            };
            fonts.draw_mid_bold(
                scene,
                &lbl,
                x,
                cy + h * 0.14,
                (h * 0.40) as f32,
                palette::DIAL_WHITE,
                TextAlign::Center,
            );
        }
    }

    // Center orange lubber wire
    scene.stroke(
        &Stroke::new(2.4),
        Affine::IDENTITY,
        palette::NEEDLE_ORANGE,
        None,
        &Line::new((cx, rect.y0 + 1.0), (cx, rect.y1 - 1.0)),
    );
    scene.pop_layer();
}
