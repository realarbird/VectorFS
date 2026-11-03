//! Design tokens for VectorFS UI (`crates/vfs-ui`).
//!
//! Mirrors `docs/design/mockups/tokens.css` (Jeppesen chart paper, Garmin G1000 / Collins Pro Line
//! anodized dark slate, and ICAO / FAA airfield signage yellow).
//!
//! No hex or RGB color literal may appear anywhere in `crates/vfs-ui` outside this module;
//! `cargo xtask scan` enforces that invariant in CI.

use vello::peniko::Color;

// =============================================================================
// 1. Surfaces — Light (Jeppesen Chart Paper, used on menus, dialogs & cards)
// =============================================================================

/// Primary menu / sheet background (`#f2efe6`).
pub const PAPER_0: Color = Color::from_rgb8(0xF2, 0xEF, 0xE6);

/// Inset cells, table headers, input wells (`#e7e2d5`).
pub const PAPER_1: Color = Color::from_rgb8(0xE7, 0xE2, 0xD5);

/// Hovered / active row, pressed button (`#dad3c2`).
pub const PAPER_2: Color = Color::from_rgb8(0xDA, 0xD3, 0xC2);

/// `1 px` hairline borders on paper (`#b8b09f`).
pub const PAPER_RULE: Color = Color::from_rgb8(0xB8, 0xB0, 0x9F);

/// Section rules, table headers (`#7c7567`).
pub const PAPER_RULE_STRONG: Color = Color::from_rgb8(0x7C, 0x75, 0x67);

// =============================================================================
// 2. Surfaces — Dark (Anodized Panel, used on HUD strip, toolbar & map chrome)
// =============================================================================

/// Deep bezel / chassis background (`#14181b`).
pub const SLATE_0: Color = Color::from_rgb8(0x14, 0x18, 0x1B);

/// Primary dark panel surface (`#1b2024`).
pub const SLATE_1: Color = Color::from_rgb8(0x1B, 0x20, 0x24);

/// Raised button / inset well on dark (`#242b30`).
pub const SLATE_2: Color = Color::from_rgb8(0x24, 0x2B, 0x30);

/// Hovered / active dark control (`#2f383f`).
pub const SLATE_3: Color = Color::from_rgb8(0x2F, 0x38, 0x3F);

/// `1 px` hairline border on dark (`#38424a`).
pub const SLATE_RULE: Color = Color::from_rgb8(0x38, 0x42, 0x4A);

/// Active / outer bezel border on dark (`#52606b`).
pub const SLATE_RULE_STRONG: Color = Color::from_rgb8(0x52, 0x60, 0x6B);

/// Flat matte scrim over paused viewport (`rgba(27, 32, 36, 0.46)` — no blur).
pub const SCRIM: Color = Color::from_rgba8(27, 32, 36, 117);

/// Dark keycap badge fill on primary sign-yellow actions (`#1a1f23`).
pub const KBD_DARK_BG: Color = Color::from_rgb8(0x1A, 0x1F, 0x23);

// =============================================================================
// 3. Typography Ink & Chalk (Never pure white or pure black)
// =============================================================================

/// Primary ink on paper (`#171a1c`).
pub const INK_0: Color = Color::from_rgb8(0x17, 0x1A, 0x1C);

/// Secondary label ink on paper (`#3e4449`).
pub const INK_1: Color = Color::from_rgb8(0x3E, 0x44, 0x49);

/// Muted caption / unit ink on paper (`#666d73`).
pub const INK_2: Color = Color::from_rgb8(0x66, 0x6D, 0x73);

/// Primary silkscreen chalk on slate (`#eae6dc`).
pub const CHALK_0: Color = Color::from_rgb8(0xEA, 0xE6, 0xDC);

/// Secondary label chalk on slate (`#b2aea3`).
pub const CHALK_1: Color = Color::from_rgb8(0xB2, 0xAE, 0xA3);

/// Muted unit / hint on slate (`#7d827e`).
pub const CHALK_2: Color = Color::from_rgb8(0x7D, 0x82, 0x7E);

// =============================================================================
// 4. ICAO / FAA Airfield & Avionics Accents
// =============================================================================

/// ICAO taxiway mandatory sign yellow (`#f2c230`), used for focus rings and primary CTA.
pub const SIGN_YELLOW: Color = Color::from_rgb8(0xF2, 0xC2, 0x30);

/// Black ink on yellow sign (`#14181b`).
pub const SIGN_YELLOW_INK: Color = Color::from_rgb8(0x14, 0x18, 0x1B);

/// VFR sectional aeronautical blue (`#1d3c58`).
pub const CHART_NAVY: Color = Color::from_rgb8(0x1D, 0x3C, 0x58);

/// VFR airspace / course line magenta (`#7a2848`).
pub const CHART_MAGENTA: Color = Color::from_rgb8(0x7A, 0x28, 0x48);

/// Avionics normal / active / in-range green (`#2e9e5b`).
pub const AVIONICS_GREEN: Color = Color::from_rgb8(0x2E, 0x9E, 0x5B);

/// Avionics caution / armed / crosswind note amber (`#d9822b`).
pub const AVIONICS_AMBER: Color = Color::from_rgb8(0xD9, 0x82, 0x2B);

/// Avionics warning / destructive / exceed red (`#c93b2b`).
pub const AVIONICS_RED: Color = Color::from_rgb8(0xC9, 0x3B, 0x2B);

/// Fully transparent clear color for offscreen Vello layer initialization.
pub const TRANSPARENT: Color = Color::from_rgba8(0, 0, 0, 0);

// =============================================================================
// 5. Type Scale (`px`, strict 7-step ladder from `tokens.css`)
// =============================================================================

/// Micro unit labels (`KT`, `FT`, `INHG`), keycaps, sub-captions (`11 px`).
pub const TYPE_11: f32 = 11.0;

/// Table headers, field labels, secondary metadata (`12 px`).
pub const TYPE_12: f32 = 12.0;

/// Standard body copy, checklist items, control labels (`13 px`).
pub const TYPE_13: f32 = 13.0;

/// Primary menu items, button labels, card titles (`15 px`).
pub const TYPE_15: f32 = 15.0;

/// Section headers, primary numerical readouts (`18 px`).
pub const TYPE_18: f32 = 18.0;

/// Screen titles, primary ICAO identifier (`24 px`).
pub const TYPE_24: f32 = 24.0;

/// Hangar / briefing hero identifier (`32 px`).
pub const TYPE_32: f32 = 32.0;

// =============================================================================
// 6. Spacing Scale (`px`, 4 / 8 px grid)
// =============================================================================

pub const SP_1: f32 = 4.0;
pub const SP_2: f32 = 8.0;
pub const SP_3: f32 = 12.0;
pub const SP_4: f32 = 16.0;
pub const SP_6: f32 = 24.0;
pub const SP_8: f32 = 32.0;
pub const SP_12: f32 = 48.0;
pub const SP_16: f32 = 64.0;
pub const SP_24: f32 = 96.0;

// =============================================================================
// 7. Geometry & Strokes (`px`)
// =============================================================================

/// Maximum allowed corner radius (`2 px` chamfered corner, never pill-shaped).
pub const RADIUS_SM: f64 = 2.0;

/// Crisp `1 px` hairline rule.
pub const HAIRLINE: f64 = 1.0;

/// Heavy `1.5 px` section rule.
pub const STROKE_STRONG: f64 = 1.5;

/// High-contrast `3 px` `--sign-yellow` keyboard focus ring width.
pub const FOCUS_OUTLINE_WIDTH: f64 = 3.0;

/// Left-docked Pause Menu printed flight-manual sheet width (`540 px`).
pub const PAUSE_SHEET_WIDTH: f32 = 540.0;
