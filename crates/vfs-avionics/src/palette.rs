//! Centralized color palette for steam gauges, radio/GPS displays, and detached avionics panels.
//!
//! No hex or RGB color literals may appear in `crates/vfs-avionics` outside this module.

use vello::peniko::Color;

/// Transparent clear color for offscreen renders.
pub const TRANSPARENT: Color = Color::from_rgba8(0, 0, 0, 0);

/// Deep matte black cockpit atlas backdrop.
pub const ATLAS_BG: Color = Color::from_rgb8(0x09, 0x0B, 0x0E);

// =============================================================================
// 1. Steam-Gauge Dial Faces, Bezels, Operating Arcs & Needles
// =============================================================================

/// Matte charcoal-black aircraft instrument dial face (`#111418`).
pub const DIAL_FACE: Color = Color::from_rgb8(0x11, 0x14, 0x18);
/// Recessed inner sub-dial or drum cutout (`#0A0C0F`).
pub const DIAL_RECESS: Color = Color::from_rgb8(0x0A, 0x0C, 0x0F);
/// Stepped outer bezel ring (`#1B1F26`).
pub const DIAL_BEZEL: Color = Color::from_rgb8(0x1B, 0x1F, 0x26);
/// Inner bezel highlight rim (`#2E3540`).
pub const DIAL_RIM: Color = Color::from_rgb8(0x2E, 0x35, 0x40);
/// High-contrast white dial numerals and primary radial ticks (`#F2F4F7`).
pub const DIAL_WHITE: Color = Color::from_rgb8(0xF2, 0xF4, 0xF7);
/// Secondary / unit legend ink on instrument faces (`#9AA4B2`).
pub const DIAL_MUTED: Color = Color::from_rgb8(0x9A, 0xA4, 0xB2);
/// Subtle hairlines and inner card rings (`#3B4351`).
pub const DIAL_RULE: Color = Color::from_rgb8(0x3B, 0x43, 0x51);

/// Primary pointer needle white (`#F6F7F9`).
pub const NEEDLE_WHITE: Color = Color::from_rgb8(0xF6, 0xF7, 0xF9);
/// Heading bug / EGT reference pointer / lubber orange (`#F97316`).
pub const NEEDLE_ORANGE: Color = Color::from_rgb8(0xF9, 0x73, 0x16);
/// Warning flag / redline pointer (`#EF4444`).
pub const NEEDLE_RED: Color = Color::from_rgb8(0xEF, 0x44, 0x44);
/// Center pointer hub cap (`#1E232B`).
pub const NEEDLE_HUB: Color = Color::from_rgb8(0x1E, 0x23, 0x2B);
/// Center pointer hub screw (`#475061`).
pub const NEEDLE_HUB_SCREW: Color = Color::from_rgb8(0x47, 0x50, 0x61);

/// White flap operating range arc (`Vso` to `Vfe`, `#F0F2F5`).
pub const ARC_WHITE: Color = Color::from_rgb8(0xF0, 0xF2, 0xF5);
/// Normal operating green arc (`Vs1` to `Vno`, `#38B261`).
pub const ARC_GREEN: Color = Color::from_rgb8(0x38, 0xB2, 0x61);
/// Caution yellow arc (`Vno` to `Vne`, `#EAB308`).
pub const ARC_YELLOW: Color = Color::from_rgb8(0xEA, 0xB3, 0x08);
/// Never-exceed / limit red radial (`Vne`, `#EF4444`).
pub const ARC_RED: Color = Color::from_rgb8(0xEF, 0x44, 0x44);

/// Attitude indicator gyro sky hemisphere (`#255783`).
pub const GYRO_SKY: Color = Color::from_rgb8(0x25, 0x57, 0x83);
/// Attitude indicator gyro ground hemisphere (`#5A4631`).
pub const GYRO_GROUND: Color = Color::from_rgb8(0x5A, 0x46, 0x31);
/// Miniature aircraft symbol amber-gold (`#F59E0B`).
pub const MINI_AIRCRAFT: Color = Color::from_rgb8(0xF5, 0x9E, 0x0B);

/// Turn-coordinator liquid inclinometer tube background (`#1D242B`).
pub const INCLINOMETER_TUBE: Color = Color::from_rgb8(0x1D, 0x24, 0x2B);
/// Agate black slip/skid ball (`#0B0D10`).
pub const INCLINOMETER_BALL: Color = Color::from_rgb8(0x0B, 0x0D, 0x10);

// =============================================================================
// 2. Center Radio Stack, Moving-Map GPS, Transponder & Annunciator Strip
// =============================================================================

/// Recessed gas-discharge / OLED avionics screen cavity (`#080B0E`).
pub const LCD_CAVITY: Color = Color::from_rgb8(0x08, 0x0B, 0x0E);
/// Avionics display frame border (`#252C37`).
pub const LCD_BORDER: Color = Color::from_rgb8(0x25, 0x2C, 0x37);
/// Classic Bendix/King gas-discharge amber-orange active/standby readout (`#FF8A2B`).
pub const LED_AMBER: Color = Color::from_rgb8(0xFF, 0x8A, 0x2B);
/// Dimmed gas-discharge label / inactive segment (`#6E421C`).
pub const LED_AMBER_DIM: Color = Color::from_rgb8(0x6E, 0x42, 0x1C);
/// Active frequency / GPS annunciator green (`#4ADE80`).
pub const LED_GREEN: Color = Color::from_rgb8(0x4A, 0xDE, 0x80);
/// Moving-map active course & waypoint cyan (`#65D6ED`).
pub const GPS_CYAN: Color = Color::from_rgb8(0x65, 0xD6, 0xED);
/// Moving-map direct-to course amber (`#F59E0B`).
pub const GPS_COURSE: Color = Color::from_rgb8(0xF5, 0x9E, 0x0B);
/// Unlit glareshield annunciator cell (`#16191E`).
pub const ANNUN_CELL_OFF: Color = Color::from_rgb8(0x16, 0x19, 0x1E);
/// Lit red warning annunciator (`OIL PRESS`, `STALL`, `#EF4444`).
pub const ANNUN_WARNING_RED: Color = Color::from_rgb8(0xEF, 0x44, 0x44);
/// Lit amber caution annunciator (`LOW FUEL`, `VACUUM`, `LOW VOLTS`, `#F59E0B`).
pub const ANNUN_CAUTION_AMBER: Color = Color::from_rgb8(0xF5, 0x9E, 0x0B);

// =============================================================================
// 3. Detached 2D Displays (the web build's `displays.ts` Parity Palette, tag `web-final`)
// =============================================================================

/// Panel background (`#0B0D10`).
pub const PANEL_BG: Color = Color::from_rgb8(0x0B, 0x0D, 0x10);
/// Panel divider & box rule (`#2A303C`).
pub const PANEL_LINE: Color = Color::from_rgb8(0x2A, 0x30, 0x3C);
/// Speed and altitude tape background (`#171D25`).
pub const TAPE_BG: Color = Color::from_rgb8(0x17, 0x1D, 0x25);
/// Primary display white (`#F0F2F5`).
pub const DISPLAY_WHITE: Color = Color::from_rgb8(0xF0, 0xF2, 0xF5);
/// Muted display gray (`#87929F`).
pub const DISPLAY_MUTED: Color = Color::from_rgb8(0x87, 0x92, 0x9F);
/// ND breadcrumb history trail (`#79838E`).
pub const TRAIL_GRAY: Color = Color::from_rgb8(0x79, 0x83, 0x8E);
/// Display green (`#4ADE80`).
pub const DISPLAY_GREEN: Color = Color::from_rgb8(0x4A, 0xDE, 0x80);
/// Display cyan (`#65D6ED`).
pub const DISPLAY_CYAN: Color = Color::from_rgb8(0x65, 0xD6, 0xED);
/// Display amber (`#EAB308`).
pub const DISPLAY_AMBER: Color = Color::from_rgb8(0xEA, 0xB3, 0x08);
/// Display red (`#EF4444`).
pub const DISPLAY_RED: Color = Color::from_rgb8(0xEF, 0x44, 0x44);
/// PFD stall banner fill (`#3A2013`).
pub const STALL_BANNER_BG: Color = Color::from_rgb8(0x3A, 0x20, 0x13);
