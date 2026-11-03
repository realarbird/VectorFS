//! Menus, HUD, maps, checklists, bindings and briefings (`vello` + `parley` + `taffy`).
//!
//! Strictly adheres to `docs/design/ui.md`:
//! - All colors and spacing come from [`tokens`] (`cargo xtask scan` rejects hex color literals
//!   anywhere else in `crates/vfs-ui`).
//! - Uses vendored `Barlow`, `B612`, and `B612 Mono` fonts (SIL OFL 1.1).
//! - Renders after tone mapping via [`vfs_render::OverlayPass`].

pub mod fonts;
pub mod overlay;
pub mod pause_menu;
pub mod tokens;

pub use fonts::{TextSpec, UiFontFamily, UiFonts, format_thin_grouped_int};
pub use overlay::{UiOverlay, capture_pause_menu_png};
pub use pause_menu::{FlightSummary, PauseAction, PauseMenu, PauseMenuLayout, SampleFlightSummary};
