//! Menus, HUD, maps, checklists, bindings and briefings (`vello` + `parley` + `taffy`).
//!
//! Strictly adheres to `docs/design/ui.md`:
//! - All colors and spacing come from [`tokens`] (`cargo xtask scan` rejects hex color literals
//!   anywhere else in `crates/vfs-ui`).
//! - Uses vendored `Barlow`, `B612`, and `B612 Mono` fonts (SIL OFL 1.1).
//! - Renders after tone mapping via [`vfs_render::OverlayPass`].

pub mod controls_calibration;
pub mod credits;
pub mod fonts;
pub mod hangar_home;
pub mod in_flight;
mod layer;
pub mod overlay;
pub mod pause_menu;
pub mod tokens;
pub mod tooltip;
pub mod world_map;

pub use controls_calibration::{
    AxisCalibration, ControlsAction, ControlsCalibration, ControlsCalibrationLayout, FlightAxis,
};
pub use credits::Credits;
pub use fonts::{TextSpec, UiFontFamily, UiFonts, format_thin_grouped_int};
pub use hangar_home::{HangarAction, HangarHome, HangarHomeLayout};
pub use in_flight::{
    CameraMode, ChecklistItem, InFlightAction, InFlightHud, InFlightLayout, InFlightToolbarItem,
    POINTER_AUTO_HIDE_SECONDS, default_before_landing_checklist,
};
pub use overlay::{
    UiEventAction, UiOverlay, UiOverlayHandle, UiOverlayPass, UiScreen, capture_pause_menu_png,
    capture_ui_screen_png,
};
pub use pause_menu::{FlightSummary, PauseAction, PauseMenu, PauseMenuLayout, SampleFlightSummary};
pub use tooltip::{Tooltip, TooltipHandle};
pub use world_map::{ChartLayer, InitialAircraftState, WorldMapAction, WorldMapLayout, WorldMapPlanner};
