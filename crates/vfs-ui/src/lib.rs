//! Menus, HUD, maps, checklists, bindings and briefings (`vello` + `parley` + `taffy`).
//!
//! Strictly adheres to `docs/design/ui.md`:
//! - All colors and spacing come from [`tokens`] (`cargo xtask scan` rejects hex color literals
//!   anywhere else in `crates/vfs-ui`).
//! - Uses vendored `Barlow`, `B612`, and `B612 Mono` fonts (SIL OFL 1.1).
//! - Renders after tone mapping via [`vfs_render::OverlayPass`].

mod airport_chart;
pub mod airport_finder;
pub mod controls_calibration;
pub mod credits;
mod direct_to;
pub mod first_run;
pub mod fonts;
pub mod graphics_sheet;
pub mod hangar_home;
pub mod in_flight;
mod layer;
pub mod overlay;
pub mod pause_menu;
pub mod preflight_sheet;
pub mod tokens;
pub mod tooltip;
pub mod weather_sheet;
pub mod world_map;

pub use airport_finder::{AirportSize, AirportSource, ChartPoint};
pub use controls_calibration::{
    AxisCalibration, ControlsAction, ControlsCalibration, ControlsCalibrationLayout, FlightAxis,
};
pub use credits::Credits;
pub use first_run::{FirstRunAction, FirstRunLayout, FirstRunSheet};
pub use fonts::{TextSpec, UiFontFamily, UiFonts, format_thin_grouped_int};
pub use graphics_sheet::{
    GraphicsAction, GraphicsAudioLayout, GraphicsAudioSheet, GraphicsPreset, GraphicsState, RENDER_SCALES,
};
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
pub use preflight_sheet::{AircraftHandbookSpecs, PreflightAction, PreflightLayout, PreflightSheet};
pub use tooltip::{Tooltip, TooltipHandle};
/// What a screen's scene is built with.
pub use vello;
pub use weather_sheet::{
    CLOUD_BASE_MAX_FT, CLOUD_BASE_MIN_FT, HPA_PER_INHG, QNH_MAX_HPA, QNH_MIN_HPA, SeasonChoice,
    WIND_GUST_MAX_KT, WIND_SPEED_MAX_KT, WeatherAction, WeatherDraft, WeatherTimeLayout, WeatherTimeSheet,
};
pub use world_map::{
    AirportChoice, ChartLayer, InitialAircraftState, RunwayChoice, WorldMapAction, WorldMapLayout,
    WorldMapPlanner,
};
