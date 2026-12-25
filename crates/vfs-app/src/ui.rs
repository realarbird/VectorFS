//! Product UI integration (`crates/vfs-ui` -> `crates/vfs-app`), per `docs/design/m8-ui-app-wiring.md`.
//!
//! Keeps [`LiveFlightSummary`], modal hold/pause lifecycle, key-routing ownership, and
//! `ControlsCalibration` <-> [`AxisMapping`] synchronization pure and unit-testable without a
//! window or event loop.

use std::time::Instant;

use chrono::{DateTime, Timelike};
use vfs_avionics::KG_PER_US_GAL_100LL;
use vfs_core::math::{DEG, FOOT, KNOT};
use vfs_core::types::{AircraftDefinition, SimulationSnapshot, Weather};
use vfs_input::{AxisMapping, Pad};
use vfs_ui::{
    AircraftHandbookSpecs, CameraMode, ControlsAction, ControlsCalibration, FlightAxis, FlightSummary,
    GraphicsAction, HangarAction, InFlightAction, SeasonChoice, UiEventAction, UiOverlayHandle, UiScreen,
    WeatherDraft, WorldMapAction,
};
use vfs_world::airports::{Airport, Runway};
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::{dev, flight, panel};

/// Standard ICAO / WMO conversion: 1 inHg = 33.86389 hPa (`25.4 mmHg * 133.322387415 Pa/mmHg / 100`).
const HPA_PER_INHG: f64 = 33.863_89;
/// Vendored product UI font attribution line per `NOTICE.md`.
pub(crate) const UI_FONTS_ATTRIBUTION: &str =
    "UI typefaces: Barlow & B612 / B612 Mono — SIL Open Font License 1.1";
/// Runway surface placeholder: `vfs_world::airports::Runway` carries no surface field.
const UNKNOWN_FIELD: &str = "—";

/// Live [`FlightSummary`] populated exclusively from the active simulation snapshot, airport,
/// runway, weather, and aircraft definition (zero hardcoded sample strings).
#[derive(Clone, Debug, PartialEq)]
pub struct LiveFlightSummary {
    altitude_msl_ft: f64,
    altitude_agl_ft: f64,
    ias_kt: f64,
    airspeed_regime: String,
    heading_mag_deg: f64,
    track_true_deg: f64,
    fuel_gal: f64,
    endurance: (u32, u32),
    wind_dir_deg: u32,
    wind_speed_kt: u32,
    wind_crosswind_note: String,
    altimeter_inhg: f64,
    scenario_title: String,
    scenario_subtitle: String,
    pause_clock_text: String,
    coordinates_text: String,
    destination_icao_and_name: String,
    destination_elev_ft: i64,
    destination_runway_label: String,
    destination_runway_length_ft: i64,
    destination_runway_width_ft: i64,
    destination_runway_surface: &'static str,
    destination_tower_mhz: &'static str,
    destination_atis_mhz: &'static str,
    build_footer_version: String,
}

impl Default for LiveFlightSummary {
    fn default() -> Self {
        Self {
            altitude_msl_ft: 0.0,
            altitude_agl_ft: 0.0,
            ias_kt: 0.0,
            airspeed_regime: "IAS · Ground".to_owned(),
            heading_mag_deg: 0.0,
            track_true_deg: 0.0,
            fuel_gal: 0.0,
            endurance: (0, 0),
            wind_dir_deg: 0,
            wind_speed_kt: 0,
            wind_crosswind_note: "Calm".to_owned(),
            altimeter_inhg: 1013.25 / HPA_PER_INHG,
            scenario_title: "VectorFS".to_owned(),
            scenario_subtitle: String::new(),
            pause_clock_text: "00:00Z".to_owned(),
            coordinates_text: "00°00.0'N  000°00.0'E".to_owned(),
            destination_icao_and_name: UNKNOWN_FIELD.to_owned(),
            destination_elev_ft: 0,
            destination_runway_label: UNKNOWN_FIELD.to_owned(),
            destination_runway_length_ft: 0,
            destination_runway_width_ft: 0,
            destination_runway_surface: UNKNOWN_FIELD,
            destination_tower_mhz: UNKNOWN_FIELD,
            destination_atis_mhz: UNKNOWN_FIELD,
            build_footer_version: format!("VectorFS {}", env!("CARGO_PKG_VERSION")),
        }
    }
}

impl LiveFlightSummary {
    /// Builds a [`LiveFlightSummary`] from the live simulation state.
    ///
    /// Wind comes strictly from mean `weather.wind_direction` / `weather.wind_speed` plus
    /// `weather.gust` (ATIS-style), never from the instantaneous `FlightModelFrame.wind` gust.
    #[allow(dead_code, clippy::too_many_arguments)]
    pub fn from_live(
        snapshot: &SimulationSnapshot,
        airport: &Airport,
        runway_id: &str,
        weather: &Weather,
        aircraft: &AircraftDefinition,
        cold: bool,
        on_runway: bool,
    ) -> Self {
        Self::from_live_at_utc(
            snapshot,
            snapshot.sensors.utc,
            airport,
            runway_id,
            weather,
            aircraft,
            cold,
            on_runway,
        )
    }

    /// Same as [`Self::from_live`], formatting the pause/toolbar UTC clock from `display_utc_ms`.
    #[allow(clippy::too_many_arguments)]
    pub fn from_live_at_utc(
        snapshot: &SimulationSnapshot,
        display_utc_ms: f64,
        airport: &Airport,
        runway_id: &str,
        weather: &Weather,
        aircraft: &AircraftDefinition,
        cold: bool,
        on_runway: bool,
    ) -> Self {
        let s = &snapshot.sensors;
        let altitude_msl_ft = finite_or(s.altitude_indicated / FOOT, 0.0);
        let altitude_agl_ft = finite_or(s.agl.max(0.0) / FOOT, 0.0);
        let ias_kt = finite_or(s.ias.max(0.0) / KNOT, 0.0);
        let on_ground = s.weight_on_wheels || snapshot.state.contact_mode;
        let airspeed_regime = airspeed_regime(on_ground, s.ias, snapshot.controls.flaps, aircraft).to_owned();
        let heading_mag_deg = finite_or(panel::magnetic_heading_deg(s), 0.0);
        let track_true_deg = normalize_deg(s.track);

        let fuel_kg = finite_or(snapshot.state.fuel.max(0.0), 0.0);
        let fuel_gal = fuel_kg / KG_PER_US_GAL_100LL;
        let fuel_flow_kg_s = snapshot.systems.as_ref().map_or(s.fuel_flow, |sys| sys.engine.fuel_flow_kg_s);
        let endurance = endurance_hm(fuel_kg, fuel_flow_kg_s);

        let runway = airport.runways.iter().find(|r| r.id == runway_id).or_else(|| airport.runways.first());
        let rwy_label = runway.map_or(runway_id, |r| r.id.as_str());
        let wind_dir_deg = normalize_deg(weather.wind_direction).round() as u32 % 360;
        let wind_speed_kt = finite_or(weather.wind_speed.max(0.0) / KNOT, 0.0).round() as u32;
        let wind_gust_kt = finite_or(weather.gust.max(0.0) / KNOT, 0.0).round() as u32;
        let wind_crosswind_note =
            format_wind_note(weather.wind_direction, wind_speed_kt, wind_gust_kt, runway, rwy_label);

        let altimeter_inhg = finite_or(weather.qnh, 1013.25) / HPA_PER_INHG;
        let model_label = flight::model_label(aircraft);
        let start_kind = pause_start_kind(cold, on_runway);
        let scenario_title = format!("{} — Rwy {rwy_label}", airport.name);
        let scenario_subtitle = format!("{} · {start_kind} Rwy {rwy_label}{model_label}", aircraft.name);

        let pause_clock_text = format_utc_clock(display_utc_ms);
        let coordinates_text = format_coordinates(s.location.lat / DEG, s.location.lon / DEG);
        let short_name = short_airport_name(&airport.name);
        let destination_icao_and_name = format!("{} · {short_name}", airport.icao);
        let destination_elev_ft = finite_or(airport.elevation / FOOT, 0.0).round() as i64;
        let destination_runway_label = format!("Rwy {rwy_label}");
        let destination_runway_length_ft =
            runway.map_or(0, |r| finite_or(r.length / FOOT, 0.0).round() as i64);
        let destination_runway_width_ft = runway.map_or(0, |r| finite_or(r.width / FOOT, 0.0).round() as i64);

        Self {
            altitude_msl_ft,
            altitude_agl_ft,
            ias_kt,
            airspeed_regime,
            heading_mag_deg,
            track_true_deg,
            fuel_gal,
            endurance,
            wind_dir_deg,
            wind_speed_kt,
            wind_crosswind_note,
            altimeter_inhg,
            scenario_title,
            scenario_subtitle,
            pause_clock_text,
            coordinates_text,
            destination_icao_and_name,
            destination_elev_ft,
            destination_runway_label,
            destination_runway_length_ft,
            destination_runway_width_ft,
            destination_runway_surface: UNKNOWN_FIELD,
            destination_tower_mhz: UNKNOWN_FIELD,
            destination_atis_mhz: UNKNOWN_FIELD,
            build_footer_version: format!("VectorFS {}", env!("CARGO_PKG_VERSION")),
        }
    }
}

impl FlightSummary for LiveFlightSummary {
    fn altitude_ft(&self) -> f64 {
        self.altitude_msl_ft
    }
    fn altitude_agl_ft(&self) -> f64 {
        self.altitude_agl_ft
    }
    fn airspeed_kt(&self) -> f64 {
        self.ias_kt
    }
    fn airspeed_regime(&self) -> &str {
        &self.airspeed_regime
    }
    fn heading_mag_deg(&self) -> f64 {
        self.heading_mag_deg
    }
    fn track_true_deg(&self) -> f64 {
        self.track_true_deg
    }
    fn fuel_remaining_gal(&self) -> f64 {
        self.fuel_gal
    }
    fn endurance_hm(&self) -> (u32, u32) {
        self.endurance
    }
    fn wind_dir_deg(&self) -> u32 {
        self.wind_dir_deg
    }
    fn wind_speed_kt(&self) -> u32 {
        self.wind_speed_kt
    }
    fn wind_crosswind_note(&self) -> &str {
        &self.wind_crosswind_note
    }
    fn altimeter_inhg(&self) -> f64 {
        self.altimeter_inhg
    }
    fn altimeter_hpa(&self) -> u32 {
        (self.altimeter_inhg * HPA_PER_INHG).round() as u32
    }
    fn scenario_title(&self) -> &str {
        &self.scenario_title
    }
    fn scenario_subtitle(&self) -> &str {
        &self.scenario_subtitle
    }
    fn pause_clock_text(&self) -> &str {
        &self.pause_clock_text
    }
    fn coordinates_text(&self) -> &str {
        &self.coordinates_text
    }
    fn destination_icao_and_name(&self) -> &str {
        &self.destination_icao_and_name
    }
    fn destination_elev_ft(&self) -> i64 {
        self.destination_elev_ft
    }
    fn destination_runway_label(&self) -> &str {
        &self.destination_runway_label
    }
    fn destination_runway_length_ft(&self) -> i64 {
        self.destination_runway_length_ft
    }
    fn destination_runway_width_ft(&self) -> i64 {
        self.destination_runway_width_ft
    }
    fn destination_runway_surface(&self) -> &str {
        self.destination_runway_surface
    }
    fn destination_tower_mhz(&self) -> &str {
        self.destination_tower_mhz
    }
    fn destination_atis_mhz(&self) -> &str {
        self.destination_atis_mhz
    }
    fn build_footer_version(&self) -> &str {
        &self.build_footer_version
    }
}

pub(crate) fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() { v } else { fallback }
}

pub(crate) fn normalize_deg(deg: f64) -> f64 {
    if deg.is_finite() { deg.rem_euclid(360.0) } else { 0.0 }
}

/// Derives the airspeed regime strictly from the aircraft's own `v_speeds`.
pub(crate) fn airspeed_regime(
    on_ground: bool,
    ias_mps: f64,
    flaps: f64,
    aircraft: &AircraftDefinition,
) -> &'static str {
    if on_ground {
        "IAS · Ground"
    } else if ias_mps.is_finite()
        && ias_mps <= aircraft.v_speeds.flaps_max
        && (flaps > 0.01 || ias_mps <= aircraft.v_speeds.approach)
    {
        "IAS · Approach"
    } else {
        "IAS · Cruise"
    }
}

fn endurance_hm(fuel_kg: f64, fuel_flow_kg_s: f64) -> (u32, u32) {
    if !fuel_kg.is_finite() || !fuel_flow_kg_s.is_finite() || fuel_kg <= 0.0 || fuel_flow_kg_s <= 1e-6 {
        return (0, 0);
    }
    let total_minutes = ((fuel_kg / fuel_flow_kg_s) / 60.0).min(99.0 * 60.0).round() as u32;
    (total_minutes / 60, total_minutes % 60)
}

fn short_airport_name(name: &str) -> String {
    let trimmed = name
        .strip_suffix(" International Airport")
        .or_else(|| name.strip_suffix(" Regional Airport"))
        .or_else(|| name.strip_suffix(" Municipal Airport"))
        .or_else(|| name.strip_suffix(" Airport"))
        .unwrap_or(name)
        .trim();
    if trimmed.chars().count() <= 18 {
        trimmed.to_owned()
    } else {
        let prefix: String = trimmed.chars().take(17).collect();
        format!("{}…", prefix.trim_end())
    }
}

fn format_wind_note(
    wind_dir_deg: f64,
    speed_kt: u32,
    gust_kt: u32,
    runway: Option<&Runway>,
    rwy_label: &str,
) -> String {
    if speed_kt < 1 && gust_kt < 1 {
        return "Calm".to_owned();
    }
    let gust_suffix = if gust_kt > speed_kt { format!(" · G{gust_kt}") } else { String::new() };
    let Some(rwy) = runway else {
        return if gust_kt > speed_kt {
            format!("{speed_kt} kt · G{gust_kt}")
        } else {
            format!("{speed_kt} kt")
        };
    };
    let diff_rad = (normalize_deg(wind_dir_deg) - normalize_deg(rwy.heading / DEG)) * DEG;
    let xwind = (f64::from(speed_kt) * diff_rad.sin()).round() as i32;
    let component = if xwind == 0 {
        let head = (f64::from(speed_kt) * diff_rad.cos()).round() as i32;
        if head >= 0 { format!("{head} kt Hwind") } else { format!("{} kt Twind", -head) }
    } else if xwind > 0 {
        format!("{xwind} kt R-Xwind")
    } else {
        format!("{} kt L-Xwind", -xwind)
    };
    if gust_suffix.is_empty() {
        format!("{component} Rwy {rwy_label}")
    } else {
        format!("{component}{gust_suffix}")
    }
}

fn format_utc_clock(utc_ms: f64) -> String {
    if !utc_ms.is_finite() {
        return "00:00Z".to_owned();
    }
    DateTime::from_timestamp_millis(utc_ms.round() as i64)
        .map_or_else(|| "00:00Z".to_owned(), |dt| dt.format("%H:%MZ").to_string())
}

fn format_coordinates(lat_deg: f64, lon_deg: f64) -> String {
    let lat = finite_or(lat_deg, 0.0);
    let lon = finite_or(lon_deg, 0.0);
    let lat_hemi = if lat >= 0.0 { 'N' } else { 'S' };
    let lon_hemi = if lon >= 0.0 { 'E' } else { 'W' };
    let lat_abs = lat.abs();
    let lon_abs = lon.abs();
    let lat_d = lat_abs.floor() as u32;
    let lat_m = (lat_abs - f64::from(lat_d)) * 60.0;
    let lon_d = lon_abs.floor() as u32;
    let lon_m = (lon_abs - f64::from(lon_d)) * 60.0;
    format!("{lat_d:02}°{lat_m:04.1}'{lat_hemi}  {lon_d:03}°{lon_m:04.1}'{lon_hemi}")
}

/// Outcome of routing a [`WindowEvent`] through [`UiController`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RouteResult {
    /// Action emitted by the product UI, if any.
    pub action: Option<UiEventAction>,
    /// True if the UI took ownership of this event and the shell must NOT pass it to `flight_key`,
    /// shell camera F-keys, or cockpit/chase pointer handlers.
    pub consumed: bool,
    /// Modal hold transition: `Some(true)` means enter modal hold (release keys/grip, hold sim);
    /// `Some(false)` means leave modal hold (restore prior hold state if not waiting for terrain).
    pub modal_hold: Option<bool>,
}

/// Coordinates [`UiOverlayHandle<LiveFlightSummary>`] with `Shell`'s modal pause, mute, and
/// input-routing rules (pure, GPU-free, testable directly).
pub(crate) struct UiController {
    pub handle: UiOverlayHandle<LiveFlightSummary>,
    /// Whether the user had manually held/paused the sim (e.g. `Space`) before entering a modal.
    prior_held: Option<bool>,
    /// Whether audio is muted via the in-flight HUD button, Graphics sheet, or `--mute`.
    pub muted: bool,
}

impl UiController {
    pub(crate) fn new(handle: UiOverlayHandle<LiveFlightSummary>, muted: bool) -> Self {
        handle.set_muted(muted);
        Self { handle, prior_held: None, muted }
    }

    /// True while audio should be emitted (not waiting for terrain, not held, not paused, not muted).
    pub(crate) fn audio_active(
        &self,
        waiting_for_terrain: bool,
        flight_held: bool,
        snapshot_paused: bool,
    ) -> bool {
        !waiting_for_terrain && !flight_held && !snapshot_paused && !self.muted
    }

    /// Routes `event` through the product UI.
    ///
    /// Ownership is decided by the emitted action (`Some(action)`), NOT by `handle_window_event`'s
    /// visual-dirty bool:
    /// - While modal (before or after handling), all key presses and pointer events are consumed.
    /// - On `InFlight`, a key press that emits `Some(action)` is consumed (so e.g. `Alt+W` never
    ///   throttles up and `M` opens the map without reaching `Key::Panel`), while a key press with
    ///   `None` passes through unobstructed.
    /// - Key releases are NEVER consumed so held flight keys are always released cleanly.
    /// - Pointer presses/wheels over `wants_pointer()` are consumed; pointer moves still reach
    ///   `Shell` only to keep `self.cursor` fresh, while `wants_pointer()` blocks drags/tooltips.
    pub(crate) fn route_event(
        &mut self,
        event: &WindowEvent,
        currently_held: bool,
        waiting_for_terrain: bool,
    ) -> RouteResult {
        let was_modal = self.handle.is_modal();
        let was_typing = self.handle.is_typing();
        let action = self.handle.handle_screen_event(event);
        let is_modal = self.handle.is_modal();

        let modal_hold = if !was_modal && is_modal {
            self.prior_held = Some(currently_held);
            Some(true)
        } else if was_modal && !is_modal {
            let restore = self.prior_held.take().unwrap_or(false);
            if waiting_for_terrain { None } else { Some(restore) }
        } else {
            None
        };

        if let Some(
            UiEventAction::InFlight(InFlightAction::ToggleMute(muted))
            | UiEventAction::Graphics(GraphicsAction::ToggleMute(muted)),
        ) = action
        {
            self.muted = muted;
            self.handle.set_muted(muted);
        }

        let consumed = match event {
            WindowEvent::KeyboardInput { event: KeyEvent { state: ElementState::Released, .. }, .. } => false,
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(KeyCode::Backquote), .. },
                ..
            } => false,
            WindowEvent::KeyboardInput { event: KeyEvent { state: ElementState::Pressed, .. }, .. } => {
                was_modal || is_modal || was_typing || action.is_some()
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } | WindowEvent::MouseWheel { .. } => {
                was_modal || is_modal || self.handle.wants_pointer()
            }
            _ => false,
        };

        RouteResult { action, consumed, modal_hold }
    }

    /// Resets modal hold memory on a fresh flight restart (`RestartApproach` / `LaunchFlight`).
    pub(crate) fn clear_prior_hold(&mut self) {
        self.prior_held = None;
    }

    /// Called when `waiting_for_terrain` clears and `flight.release()` runs.
    ///
    /// If a modal screen is open at that instant, the flight must stay held until the modal closes
    /// and leaving the modal must resume (`prior_held = Some(false)`) rather than stay stuck on the
    /// terrain wait's `true`. Returns `true` when the caller must re-apply `flight.set_held(true)`.
    pub(crate) fn terrain_released_under_modal(&mut self) -> bool {
        if self.handle.is_modal() {
            self.prior_held = Some(false);
            true
        } else {
            false
        }
    }

    /// Pushes live gamepad axis telemetry into `ControlsCalibration` and returns whether anything
    /// changed visually.
    pub(crate) fn sync_pad_telemetry(&self, pad: Option<&Pad>, mapping: &AxisMapping) {
        let Some(pad) = pad else {
            return;
        };
        let axis_val = |idx: usize| pad.axes.get(idx).copied().unwrap_or(0.0).clamp(-1.0, 1.0) as f32;
        let brake = pad.buttons.get(6).copied().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
        self.handle.with_controls_mut(|ctrl| {
            ctrl.axes[0].live_raw_input = axis_val(mapping.pitch);
            ctrl.axes[1].live_raw_input = axis_val(mapping.roll);
            ctrl.axes[2].live_raw_input = axis_val(mapping.yaw);
            ctrl.axes[3].live_raw_input = axis_val(mapping.throttle);
            ctrl.axes[4].live_raw_input = brake;
        });
    }

    /// Applies an [`AxisMapping`] onto `ControlsCalibration` (e.g. on open, `UpdateAxis`, or
    /// `ResetDefaults`) so shaped axis rows reflect the shared checked curve while unshaped rows
    /// (`ToeBrakes`, and `Throttle` when `absolute_throttle` is true) stay linear.
    pub(crate) fn load_mapping_into_controls(&self, mapping: &AxisMapping) {
        let checked = mapping.checked();
        self.handle.with_controls_mut(|ctrl| {
            ctrl.absolute_throttle = checked.absolute_throttle;
            for (idx, axis) in FlightAxis::ALL.iter().copied().enumerate() {
                if ctrl.is_axis_shaped(axis) {
                    ctrl.axes[idx].deadzone = checked.deadzone as f32;
                    ctrl.axes[idx].exponent = checked.curve as f32;
                } else {
                    ctrl.axes[idx].deadzone = 0.0;
                    ctrl.axes[idx].exponent = 1.0;
                }
            }
        });
    }

    /// Syncs a shaped axis's calibration curve back into `mapping` through
    /// `AxisMapping::checked()`, then reloads all axis rows so the screen reflects the live shared
    /// mapping truthfully. Unshaped axes (`ToeBrakes`, and `Throttle` when `absolute_throttle` is
    /// true) are read-only and leave `mapping` unchanged.
    pub(crate) fn apply_controls_action(&self, action: ControlsAction, mapping: &mut AxisMapping) {
        match action {
            ControlsAction::ResetDefaults => {
                let defaults = AxisMapping::default().checked();
                mapping.deadzone = defaults.deadzone;
                mapping.curve = defaults.curve;
                self.load_mapping_into_controls(mapping);
            }
            ControlsAction::UpdateAxis(axis) => {
                if axis == FlightAxis::ToeBrakes
                    || (axis == FlightAxis::Throttle && mapping.absolute_throttle)
                {
                    self.load_mapping_into_controls(mapping);
                    return;
                }
                let cal = self.handle.with_controls_mut(|ctrl| {
                    let idx = FlightAxis::ALL.iter().position(|&a| a == axis).unwrap_or(0);
                    ctrl.axes[idx]
                });
                mapping.deadzone = f64::from(cal.deadzone);
                mapping.curve = f64::from(cal.exponent);
                *mapping = mapping.checked();
                self.load_mapping_into_controls(mapping);
            }
            ControlsAction::SelectAxis(_) | ControlsAction::Back => {}
        }
    }

    /// Synchronizes the camera highlight in `InFlightHud` with `in_cockpit`.
    pub(crate) fn sync_camera(&self, in_cockpit: bool) {
        self.handle.set_camera(if in_cockpit { CameraMode::Cockpit } else { CameraMode::Exterior });
    }

    /// Synchronizes `PauseMenu`'s summary, `InFlightHud`'s weather/time pill, `HangarHome`'s
    /// active-flight release card, and `WorldMapPlanner`'s launch labels from the live flight state.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync_live_screens(
        &self,
        summary: LiveFlightSummary,
        airport: &Airport,
        runway_id: &str,
        cold: bool,
        on_runway: bool,
        aircraft: &AircraftDefinition,
    ) {
        let toolbar_weather = format!(
            "{} · {:03}°/{:02} kt",
            summary.pause_clock_text(),
            summary.wind_dir_deg(),
            summary.wind_speed_kt()
        );
        let airport_code = format!("{} · RWY {runway_id}", airport.icao);
        let route_title = short_airport_name(&airport.name);
        let final_nm = airport.runways.iter().find(|r| r.id == runway_id).map_or(3, crate::flight::final_nm);
        let start_kind = match (cold, on_runway) {
            (false, false) => format!("{final_nm} nm final"),
            _ => hangar_start_kind(cold, on_runway).to_owned(),
        };
        let meta = format!("{start_kind} · {}", summary.pause_clock_text());
        self.handle.set_weather_summary(toolbar_weather);
        self.handle.set_hangar_release(&airport_code, &route_title, &meta, &aircraft.name);
        self.handle.set_world_map_launch(&airport.icao, runway_id);
        self.handle.set_summary(summary);
    }
}

/// Start-mode label shown in `PauseMenu`'s scenario subtitle.
pub(crate) fn pause_start_kind(cold: bool, on_runway: bool) -> &'static str {
    match (cold, on_runway) {
        (true, _) => "Cold & dark",
        (false, true) => "Runway ready",
        (false, false) => "Approach",
    }
}

/// Start-mode label shown in `HangarHome`'s active-flight release card.
pub(crate) fn hangar_start_kind(cold: bool, on_runway: bool) -> &'static str {
    match (cold, on_runway) {
        (true, _) => "Cold & dark",
        (false, true) => "Runway ready",
        (false, false) => "3 nm final",
    }
}

/// Logs an explicit notice for unimplemented camera modes or planned sub-sheets (never a silent no-op).
pub(crate) fn describe_unimplemented_action(action: UiEventAction) -> Option<&'static str> {
    match action {
        UiEventAction::InFlight(InFlightAction::SelectCamera(CameraMode::FlyBy)) => {
            Some("Fly-by camera mode is not yet implemented")
        }
        UiEventAction::InFlight(InFlightAction::SelectCamera(CameraMode::Free)) => {
            Some("Free camera mode is not yet implemented")
        }
        UiEventAction::Hangar(HangarAction::TrafficPatternsAndApproaches) => {
            Some("Traffic patterns & approaches sub-sheet is planned for M8 Step 3")
        }
        _ => None,
    }
}

/// Maps `WorldMapAction::LaunchFlight(state)` to `(cold, on_runway)` for launching a flight.
pub(crate) fn launch_start_mode(state: vfs_ui::InitialAircraftState) -> (bool, bool) {
    match state {
        vfs_ui::InitialAircraftState::RampColdAndDark => (true, true),
        vfs_ui::InitialAircraftState::RunwayReady => (false, true),
        vfs_ui::InitialAircraftState::FinalApproach => (false, false),
    }
}

/// Decides whether `DevOverlay` (`egui`) should be allocated and toggled by `Backquote`.
///
/// - Without `--ui`: unchanged (`true`).
/// - With `--ui` and without `--dev`: quarantined (`false`, never allocated or drawn).
/// - With `--ui --dev`: enabled (`true`, all engineering tools reachable via `Backquote`).
pub(crate) const fn should_allocate_dev_overlay(ui_enabled: bool, dev_enabled: bool) -> bool {
    !ui_enabled || dev_enabled
}

/// Chooses the opening product UI screen on an interactive `--ui` launch.
pub(crate) const fn initial_ui_screen(first_run_completed: bool, cli_first_run: bool) -> UiScreen {
    if !first_run_completed || cli_first_run { UiScreen::FirstRun } else { UiScreen::InFlight }
}

pub(crate) const fn graphics_preset_to_table(
    preset: vfs_ui::GraphicsPreset,
) -> Option<crate::presets::Preset> {
    match preset {
        vfs_ui::GraphicsPreset::Performance => Some(crate::presets::Preset::Performance),
        vfs_ui::GraphicsPreset::Balanced => Some(crate::presets::Preset::Balanced),
        vfs_ui::GraphicsPreset::Quality => Some(crate::presets::Preset::Quality),
        vfs_ui::GraphicsPreset::Custom => None,
    }
}

pub(crate) fn preset_table_values(output_height: u32) -> [(f32, bool, bool); 3] {
    crate::presets::Preset::ALL.map(|p| {
        let g = crate::presets::values(p);
        let scale = match g.render {
            crate::presets::RenderSize::Scale(s) => s,
            crate::presets::RenderSize::Height(h) => (h / output_height.max(1) as f32).clamp(0.5, 1.0),
        };
        (scale, g.sharpen, g.reflections)
    })
}

/// Builds the single-source attribution list shown in both `FirstRunSheet` and `GraphicsAudioSheet`
/// from `main.rs::window_credits(...)` plus `vfs_world::stream::ATTRIBUTION` and vendored UI fonts.
pub(crate) fn ui_attribution_lines(mut session_credits: Vec<String>) -> Vec<String> {
    if let Some((first, rest)) = vfs_world::stream::ATTRIBUTION.split_first() {
        session_credits.push((*first).to_owned());
        if !rest.is_empty() {
            session_credits.push(rest.join(" "));
        }
    }
    session_credits.push(UI_FONTS_ATTRIBUTION.to_owned());
    session_credits
}

/// Converts every airport in `vfs_world::airports::airports()` into [`AirportChoice`] entries with
/// true headings (`T`) and dimensions in feet for `WorldMapPlanner`.
#[cfg(test)]
pub(crate) fn airport_choices() -> Vec<vfs_ui::AirportChoice> {
    vfs_world::airports::airports().iter().map(crate::map_airports::choice).collect()
}

/// Builds read-only [`AircraftHandbookSpecs`] strictly from `aircraft` and the single-source start
/// fuel function (zero hardcoded Trainer 180 or MTOW literals).
pub(crate) fn preflight_specs_from(
    aircraft: &AircraftDefinition,
    start_fuel_kg: f64,
) -> AircraftHandbookSpecs {
    let fuel_cap_kg = finite_or(aircraft.fuel_capacity.max(0.0), 0.0);
    let start_kg = finite_or(start_fuel_kg.clamp(0.0, fuel_cap_kg), 0.0);
    AircraftHandbookSpecs {
        name: aircraft.name.clone(),
        registration: UNKNOWN_FIELD.to_owned(),
        empty_mass_kg: finite_or(aircraft.empty_mass.max(0.0), 0.0),
        payload_mass_kg: finite_or(aircraft.payload_mass.max(0.0), 0.0),
        fuel_capacity_kg: fuel_cap_kg,
        start_fuel_kg: start_kg,
        kg_per_us_gal: KG_PER_US_GAL_100LL,
        v_stall_clean_kt: finite_or(aircraft.v_speeds.stall_clean / KNOT, 0.0),
        v_stall_flaps_kt: finite_or(aircraft.v_speeds.stall_landing / KNOT, 0.0),
        v_y_kt: finite_or(aircraft.v_speeds.best_climb / KNOT, 0.0),
        v_approach_kt: finite_or(aircraft.v_speeds.approach / KNOT, 0.0),
        v_flaps_max_kt: finite_or(aircraft.v_speeds.flaps_max / KNOT, 0.0),
        v_ne_kt: finite_or(aircraft.v_speeds.never_exceed / KNOT, 0.0),
    }
}

/// Converts a clamped [`WeatherDraft`] into the exact `dev::Request` sequence that `dev.rs` uses,
/// guaranteeing flight recording and replay parity.
pub(crate) fn weather_draft_to_requests(base: Weather, draft: &WeatherDraft) -> Vec<dev::Request> {
    let d = draft.clamped();
    let weather = Weather {
        wind_direction: f64::from(d.wind_dir_deg),
        wind_speed: f64::from(d.wind_speed_kt) * KNOT,
        gust: f64::from(d.wind_gust_kt) * KNOT,
        qnh: f64::from(d.qnh_hpa),
        cloud_coverage: f64::from(d.cumulus_cover),
        cloud_base: f64::from(d.cloud_base_ft) * FOOT,
        ..base
    };
    vec![
        dev::Request::Sim(flight::Command::Weather(weather)),
        dev::Request::Cirrus(dev::Cirrus { cover: d.cirrus_cover, base_agl: 7_500.0 }),
        dev::Request::Rain(d.rain),
        dev::Request::Snow(d.snow),
        dev::Request::Wetness(d.wetness),
        dev::Request::SnowCover(d.snow_cover),
    ]
}

/// Builds a [`WeatherDraft`] from the live session's weather & precipitation state.
pub(crate) fn weather_draft_from_live(
    weather: &Weather,
    cirrus: dev::Cirrus,
    rain: f32,
    snow: f32,
    wetness: f32,
    snow_cover: f32,
) -> WeatherDraft {
    WeatherDraft {
        wind_dir_deg: normalize_deg(weather.wind_direction) as f32,
        wind_speed_kt: finite_or(weather.wind_speed / KNOT, 0.0) as f32,
        wind_gust_kt: finite_or(weather.gust / KNOT, 0.0) as f32,
        qnh_hpa: finite_or(weather.qnh, 1013.25) as f32,
        cumulus_cover: finite_or(weather.cloud_coverage, 0.0) as f32,
        cloud_base_ft: finite_or(weather.cloud_base / FOOT, 3_500.0) as f32,
        cirrus_cover: cirrus.cover,
        rain,
        snow,
        wetness,
        snow_cover,
    }
    .clamped()
}

pub(crate) const fn season_to_dev(season: SeasonChoice) -> dev::Season {
    match season {
        SeasonChoice::Auto => dev::Season::Auto,
        SeasonChoice::Spring => dev::Season::Spring,
        SeasonChoice::Summer => dev::Season::Summer,
        SeasonChoice::Autumn => dev::Season::Autumn,
        SeasonChoice::Winter => dev::Season::Winter,
    }
}

pub(crate) const fn dev_to_season(season: dev::Season) -> SeasonChoice {
    match season {
        dev::Season::Spring => SeasonChoice::Spring,
        dev::Season::Summer => SeasonChoice::Summer,
        dev::Season::Autumn => SeasonChoice::Autumn,
        dev::Season::Winter => SeasonChoice::Winter,
        dev::Season::Auto | dev::Season::Day(_) | dev::Season::Date(_) => SeasonChoice::Auto,
    }
}

/// Extracts UTC minutes since midnight (`0..1440`) from epoch milliseconds.
pub(crate) fn utc_minutes_from_ms(utc_ms: f64) -> u16 {
    if !utc_ms.is_finite() {
        return 19 * 60 + 30;
    }
    DateTime::from_timestamp_millis(utc_ms.round() as i64)
        .map_or(19 * 60 + 30, |dt| (dt.hour() * 60 + dt.minute()) as u16)
}

/// Computes the millisecond offset needed so `sim_utc_ms + offset` lands on `target_minutes` UTC
/// on the same calendar day as `sim_utc_ms`.
pub(crate) fn utc_offset_for_minutes(sim_utc_ms: f64, target_minutes: u16) -> f64 {
    let cur = i64::from(utc_minutes_from_ms(sim_utc_ms));
    let want = i64::from(target_minutes % 1440);
    ((want - cur) * 60_000) as f64
}

/// Live METAR fetch & easing controller shared by `WeatherTimeSheet` when `--ui` runs with or
/// without `--dev`, using `dev.rs`'s exact `Metar` / `Live` / `*_from_metar` logic.
#[derive(Default)]
pub(crate) struct UiMetarSession {
    metar: dev::Metar,
    live: dev::Live,
    pub(crate) last_raw: Option<String>,
    /// When the last report was made, and where it's another airport's, whose and how far away.
    pub(crate) last_observed: Option<String>,
    pub(crate) last_error: Option<String>,
}

impl UiMetarSession {
    pub(crate) fn is_live(&self) -> bool {
        self.live.on
    }

    pub(crate) fn set_live(&mut self, on: bool, airport: &Airport, base: Weather) {
        self.live.on = on;
        if on {
            self.live.next_fetch = None;
            self.live.jump = self.last_raw.is_none();
            if !self.metar.fetching() {
                self.metar.fetch(airport, base);
            }
        } else {
            self.live.ease = None;
        }
    }

    pub(crate) fn cancel_live_on_manual_edit(&mut self) {
        self.live.on = false;
        self.live.ease = None;
    }

    pub(crate) fn fetch_now(&mut self, airport: &Airport, base: Weather) {
        self.last_error = None;
        self.live.ease = None;
        self.live.jump = true;
        self.metar.fetch(airport, base);
    }

    pub(crate) fn restarted(&mut self) {
        self.live.ease = None;
        self.live.next_fetch = None;
        self.live.jump = true;
        self.last_raw = None;
        self.last_observed = None;
        self.last_error = None;
    }

    /// Advances live METAR polling & easing, returning any `dev::Request`s to apply and whether
    /// the METAR status text changed.
    pub(crate) fn poll(
        &mut self,
        airport: &Airport,
        current: dev::Shown,
        now: Instant,
    ) -> (Vec<dev::Request>, bool) {
        let mut requests = Vec::new();
        let mut status_changed = false;
        if self.live.fetch_due(now, self.metar.fetching()) {
            self.metar.fetch(airport, current.weather);
        }
        let had_report = self.metar.raw(&airport.icao).is_some();
        match self.metar.poll(&airport.icao) {
            Some(Ok(obs)) => {
                status_changed = true;
                self.last_raw = Some(obs.raw.clone());
                let away = crate::stations::away(airport, &obs.station);
                let from = away.map_or(String::new(), |away| format!("; {away}"));
                self.last_observed = Some(format!("{}{from}", obs.observed_at));
                self.last_error = None;
                let to = dev::Shown {
                    weather: dev::weather_from_metar(&obs),
                    wetness: dev::wetness_from_metar(&obs.raw),
                    rain: dev::rain_from_metar(&obs.raw),
                    snow: dev::snow_from_metar(&obs.raw),
                    snow_cover: dev::snow_cover_from_metar(&obs.raw),
                    cirrus: dev::cirrus_from_metar(&obs),
                };
                if self.live.eases(had_report) {
                    self.live.ease = Some(dev::Ease { from: current, to, start: now });
                    self.live.last_step = None;
                } else {
                    push_shown_requests(to, &mut requests);
                }
            }
            Some(Err(err)) => {
                status_changed = true;
                self.last_error = Some(err);
            }
            None => {}
        }
        if let Some(shown) = self.live.step(now) {
            push_shown_requests(shown, &mut requests);
        }
        (requests, status_changed)
    }
}

fn push_shown_requests(shown: dev::Shown, requests: &mut Vec<dev::Request>) {
    requests.push(dev::Request::Sim(flight::Command::Weather(shown.weather)));
    requests.push(dev::Request::Wetness(shown.wetness));
    requests.push(dev::Request::Rain(shown.rain));
    requests.push(dev::Request::Snow(shown.snow));
    requests.push(dev::Request::SnowCover(shown.snow_cover));
    requests.push(dev::Request::Cirrus(shown.cirrus));
}

/// Kept for exhaustiveness verification in tests.
#[allow(dead_code)]
pub(crate) fn _controls_type_anchor(_: &ControlsCalibration, _: WorldMapAction) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use vfs_core::flight_model::{FlightModelFrame, WindDisturbanceFrame};
    use vfs_core::geodesy::Geodetic;
    use vfs_core::systems::SystemsInitialCondition;
    use vfs_render::{CAPTURE_FORMAT, Capture};
    use vfs_sim::types::EnvironmentSnapshot;
    use vfs_ui::{InitialAircraftState, UiOverlayPass, UiScreen};
    use vfs_world::geoid::Geoid;
    use vfs_world::surface::SurfaceSnapshot;
    use winit::dpi::PhysicalPosition;
    use winit::event::{DeviceId, Modifiers, MouseButton};
    use winit::keyboard::ModifiersState;

    use crate::keys::{FLIGHT_KEYS, flight_key};
    use crate::world;

    fn test_surface(airport: &Airport) -> SurfaceSnapshot {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(path).expect("geoid file")).expect("geoid");
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        surface.set_airport(airport).expect("set_airport");
        surface
    }

    fn base_snapshot() -> SimulationSnapshot {
        let kjac = world::airport("KJAC").expect("KJAC");
        let surface = Arc::new(test_surface(&kjac));
        let start = flight::approach_start(&kjac, "19", &surface).expect("approach");
        let env = EnvironmentSnapshot {
            terrain: surface,
            weather: Weather::default(),
            utc: flight::afternoon_utc(),
            turbulence_seed: 1,
        };
        let (eng, _ac) =
            flight::engine(env, &start, SystemsInitialCondition::Running, flight::Model::Systems)
                .expect("engine");
        eng.snapshot().expect("snapshot")
    }

    fn sample_snapshot(lat_deg: f64, lon_deg: f64) -> SimulationSnapshot {
        let mut snap = base_snapshot();
        snap.sensors.altitude_indicated = 7_340.0 * FOOT;
        snap.sensors.agl = 889.0 * FOOT;
        snap.sensors.ias = 108.0 * KNOT;
        snap.sensors.heading = 194.0;
        snap.sensors.track = 196.0;
        snap.sensors.location = Geodetic { lat: lat_deg * DEG, lon: lon_deg * DEG, altitude: 2237.0 };
        snap.sensors.utc = 1_783_798_200_000.0; // 2026-07-11 19:30:00Z
        snap.sensors.fuel_flow = (9.0 * KG_PER_US_GAL_100LL) / 3_600.0;
        if let Some(sys) = &mut snap.systems {
            sys.engine.fuel_flow_kg_s = snap.sensors.fuel_flow;
        }
        snap.state.fuel = 36.0 * KG_PER_US_GAL_100LL;
        snap.state.contact_mode = false;
        snap.sensors.weight_on_wheels = false;
        snap
    }

    fn move_cursor(x: f64, y: f64) -> WindowEvent {
        WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position: PhysicalPosition::new(x, y) }
    }

    fn click_left() -> WindowEvent {
        WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        }
    }

    fn write_rgba_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) -> anyhow::Result<()> {
        let file = std::fs::File::create(path)?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(rgba)?;
        Ok(())
    }

    #[test]
    fn gate_8_2_live_flight_summary_kjac_and_kbos_no_leakage_and_weather_wind_only() {
        let aircraft = flight::Model::M7GroundWind.aircraft();
        let kjac = world::airport("KJAC").expect("KJAC");
        let kbos = world::airport("KBOS").expect("KBOS");
        let weather = Weather {
            wind_direction: 210.0,
            wind_speed: 9.0 * KNOT,
            gust: 15.0 * KNOT,
            qnh: 1020.0,
            ..Weather::default()
        };

        let mut snap = sample_snapshot(43.65, -110.73);
        let kjac_sum = LiveFlightSummary::from_live(&snap, &kjac, "19", &weather, &aircraft, false, false);
        assert!((kjac_sum.altitude_ft() - 7_340.0).abs() < 1e-6);
        assert!((kjac_sum.altitude_agl_ft() - 889.0).abs() < 1e-6);
        assert!((kjac_sum.airspeed_kt() - 108.0).abs() < 1e-6);
        assert_eq!(kjac_sum.airspeed_regime(), "IAS · Cruise");
        // 194° true, with 10.5° of easterly variation there in 2026.
        assert!((kjac_sum.heading_mag_deg() - 183.5).abs() < 0.3, "{}", kjac_sum.heading_mag_deg());
        assert!((kjac_sum.track_true_deg() - 196.0).abs() < 1e-6);
        assert!((kjac_sum.fuel_remaining_gal() - 36.0).abs() < 1e-6);
        assert_eq!(kjac_sum.endurance_hm(), (4, 0));
        assert_eq!(kjac_sum.wind_dir_deg(), 210);
        assert_eq!(kjac_sum.wind_speed_kt(), 9);
        assert!(kjac_sum.wind_crosswind_note().contains("G15"), "{}", kjac_sum.wind_crosswind_note());
        assert!(kjac_sum.wind_crosswind_note().contains("R-Xwind"), "{}", kjac_sum.wind_crosswind_note());
        assert_eq!(kjac_sum.altimeter_hpa(), 1020);
        assert_eq!(kjac_sum.destination_runway_surface(), "—");
        assert_eq!(kjac_sum.pause_clock_text(), "19:30Z");
        assert!(kjac_sum.scenario_subtitle().contains("M7 ground+wind"), "{}", kjac_sum.scenario_subtitle());

        // Instantaneous gust state in FlightModelFrame.wind must NEVER leak into LiveFlightSummary.
        snap.flight_model = Some(FlightModelFrame {
            model_id: "m7-ground-wind-v1".to_owned(),
            wind: Some(WindDisturbanceFrame {
                linear_gust_body_mps: [25.0, -30.0, 4.0],
                rotary_gust_body_rad_s: [0.1, -0.2, 0.05],
                ridge_updraft_mps: 3.5,
                thermal_updraft_mps: 2.0,
                noise_counter: 42,
            }),
            ground: None,
        });
        let kjac_with_gust_frame =
            LiveFlightSummary::from_live(&snap, &kjac, "19", &weather, &aircraft, false, false);
        assert_eq!(kjac_with_gust_frame.wind_dir_deg(), kjac_sum.wind_dir_deg());
        assert_eq!(kjac_with_gust_frame.wind_speed_kt(), kjac_sum.wind_speed_kt());
        assert_eq!(kjac_with_gust_frame.wind_crosswind_note(), kjac_sum.wind_crosswind_note());

        // KBOS must carry zero KJAC or Teton strings anywhere.
        let kbos_rwy = kbos.runways[0].id.clone();
        let kbos_snap = sample_snapshot(42.3656, -71.0096);
        let kbos_sum =
            LiveFlightSummary::from_live(&kbos_snap, &kbos, &kbos_rwy, &weather, &aircraft, true, true);
        for text in [
            kbos_sum.scenario_title(),
            kbos_sum.scenario_subtitle(),
            kbos_sum.destination_icao_and_name(),
            kbos_sum.destination_runway_label(),
            kbos_sum.destination_runway_surface(),
            kbos_sum.destination_tower_mhz(),
            kbos_sum.destination_atis_mhz(),
            kbos_sum.wind_crosswind_note(),
        ] {
            assert!(!text.contains("KJAC") && !text.contains("Jackson") && !text.contains("Teton"), "{text}");
        }
        assert!(kbos_sum.destination_icao_and_name().starts_with("KBOS"));
        assert_eq!(kbos_sum.destination_runway_surface(), "—");
        assert!(kbos_sum.destination_runway_length_ft() > 1_000);
        assert!(kbos_sum.destination_runway_width_ft() > 50);
    }

    #[test]
    fn gate_8_2_airspeed_regime_follows_v_speeds_and_cold_dark_never_nans() {
        let aircraft = flight::Model::Systems.aircraft();
        let kjac = world::airport("KJAC").expect("KJAC");

        assert_eq!(airspeed_regime(true, 0.0, 0.0, &aircraft), "IAS · Ground");
        assert_eq!(airspeed_regime(true, 100.0, 0.0, &aircraft), "IAS · Ground");
        assert_eq!(
            airspeed_regime(false, aircraft.v_speeds.approach - 0.5, 0.0, &aircraft),
            "IAS · Approach"
        );
        assert_eq!(airspeed_regime(false, aircraft.v_speeds.approach + 0.5, 0.0, &aircraft), "IAS · Cruise");
        assert_eq!(
            airspeed_regime(false, aircraft.v_speeds.flaps_max - 0.5, 0.2, &aircraft),
            "IAS · Approach"
        );
        assert_eq!(airspeed_regime(false, aircraft.v_speeds.flaps_max + 0.5, 0.2, &aircraft), "IAS · Cruise");

        let mut cold = base_snapshot();
        cold.state.contact_mode = true;
        cold.sensors.weight_on_wheels = true;
        cold.sensors.ias = 0.0;
        cold.sensors.fuel_flow = 0.0;
        if let Some(sys) = &mut cold.systems {
            sys.engine.fuel_flow_kg_s = 0.0;
        }
        let calm = Weather { wind_speed: 0.0, gust: 0.0, ..Weather::default() };
        let sum = LiveFlightSummary::from_live(&cold, &kjac, "19", &calm, &aircraft, true, true);
        assert!(sum.altitude_ft().is_finite());
        assert!(sum.altitude_agl_ft().is_finite());
        assert!(sum.airspeed_kt().is_finite());
        assert!(sum.fuel_remaining_gal().is_finite());
        assert!(sum.altimeter_inhg().is_finite());
        assert_eq!(sum.endurance_hm(), (0, 0));
        assert_eq!(sum.wind_crosswind_note(), "Calm");
        assert_eq!(sum.airspeed_regime(), "IAS · Ground");
    }

    #[test]
    fn gate_8_2_ui_rs_has_no_inline_unit_conversion_literals() {
        let src = include_str!("ui.rs");
        let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
        for banned in ["3.28", "1.94", "0.72", "0.3048"] {
            assert!(!prod.contains(banned), "inline unit conversion literal `{banned}` found in ui.rs");
        }
    }

    #[test]
    fn gate_8_3_flight_keys_table_invariant_with_and_without_alt_and_modal() {
        assert_eq!(FLIGHT_KEYS.len(), 15);
        for &(code, key) in &FLIGHT_KEYS {
            assert_eq!(flight_key(code), Some(key), "{code:?}");
        }

        // Without --ui: every FLIGHT_KEYS entry reaches flight_key, including M -> Key::Panel.
        assert_eq!(flight_key(KeyCode::KeyM), Some(vfs_input::Key::Panel));
        assert_eq!(flight_key(KeyCode::KeyW), Some(vfs_input::Key::ThrottleUp));

        // With --ui on InFlight: walk the REAL FLIGHT_KEYS table with and without Alt.
        // Exactly one of {UI acts on it, reaches flight_key} holds for every entry!
        for alt in [false, true] {
            for &(code, _key) in &FLIGHT_KEYS {
                let mut hud = vfs_ui::InFlightHud::new();
                if alt {
                    let _ = hud.handle_window_event(&WindowEvent::ModifiersChanged(Modifiers::from(
                        ModifiersState::ALT,
                    )));
                }
                let (_changed, ui_action) = hud.handle_key_press(code);
                let ui_acted = ui_action.is_some();
                let reaches_flight_key = !ui_acted && flight_key(code).is_some();
                assert_ne!(
                    ui_acted, reaches_flight_key,
                    "InFlight invariant failed for {code:?} (alt={alt}): ui_acted={ui_acted}, reaches={reaches_flight_key}"
                );
                if code == KeyCode::KeyW && !alt {
                    assert!(!ui_acted && reaches_flight_key, "bare W must reach ThrottleUp");
                }
                if code == KeyCode::KeyW && alt {
                    assert_eq!(ui_action, Some(InFlightAction::OpenWeatherAndTime));
                    assert!(!reaches_flight_key, "Alt+W must not also throttle up");
                }
                if code == KeyCode::KeyM {
                    assert_eq!(ui_action, Some(InFlightAction::OpenSectionalMap));
                    assert!(!reaches_flight_key, "M under --ui must not also reach Key::Panel");
                }
            }
        }

        // On every modal screen (Step 1 + Step 2 + First-Run), none of FLIGHT_KEYS reaches flight_key.
        for modal_screen in [
            UiScreen::PauseMenu,
            UiScreen::HangarHome,
            UiScreen::WorldMapPlanner,
            UiScreen::ControlsCalibration,
            UiScreen::WeatherTime,
            UiScreen::GraphicsAudio,
            UiScreen::Preflight,
            UiScreen::FirstRun,
        ] {
            let handle = UiOverlayHandle::detached(1280, 720, LiveFlightSummary::default());
            handle.set_screen(modal_screen);
            assert!(handle.is_modal(), "{modal_screen:?} must be modal");
            for &(code, _) in &FLIGHT_KEYS {
                let reaches_flight_key = !handle.is_modal() && flight_key(code).is_some();
                assert!(!reaches_flight_key, "{code:?} must not reach flight_key on {modal_screen:?}");
            }
        }
    }

    #[test]
    fn gate_8_3_modal_hold_lifecycle_mute_and_controls_calibration_sync() {
        let handle = UiOverlayHandle::detached(1280, 720, LiveFlightSummary::default());
        let mut ui = UiController::new(handle.clone(), false);
        assert_eq!(handle.screen(), UiScreen::InFlight);
        assert!(!handle.is_modal());
        assert!(!handle.wants_pointer());
        assert!(ui.audio_active(false, false, false));

        // 1. Click Mute on the InFlight toolbar -> gates audio_active cleanly.
        let hud_layout = vfs_ui::InFlightLayout::compute(1280, 720);
        let mute_idx = vfs_ui::InFlightToolbarItem::ALL
            .iter()
            .position(|&i| i == vfs_ui::InFlightToolbarItem::Mute)
            .unwrap();
        let mute_r = hud_layout.toolbar_button_rects[mute_idx];
        let _ = ui.route_event(
            &move_cursor((mute_r.x0 + mute_r.x1) * 0.5, (mute_r.y0 + mute_r.y1) * 0.5),
            false,
            false,
        );
        assert!(handle.wants_pointer(), "hovering visible toolbar must claim pointer");
        let r_mute = ui.route_event(&click_left(), false, false);
        assert_eq!(r_mute.action, Some(UiEventAction::InFlight(InFlightAction::ToggleMute(true))));
        assert!(r_mute.consumed);
        assert!(!ui.audio_active(false, false, false));
        let r_unmute = ui.route_event(&click_left(), false, false);
        assert_eq!(r_unmute.action, Some(UiEventAction::InFlight(InFlightAction::ToggleMute(false))));
        assert!(ui.audio_active(false, false, false));

        // 2. Click Pause on the InFlight toolbar -> enters PauseMenu, emits modal_hold = Some(true).
        let pause_idx = vfs_ui::InFlightToolbarItem::ALL
            .iter()
            .position(|&i| i == vfs_ui::InFlightToolbarItem::Pause)
            .unwrap();
        let pause_r = hud_layout.toolbar_button_rects[pause_idx];
        let _ = ui.route_event(
            &move_cursor((pause_r.x0 + pause_r.x1) * 0.5, (pause_r.y0 + pause_r.y1) * 0.5),
            false,
            false,
        );
        let r_enter = ui.route_event(&click_left(), false, false);
        assert_eq!(r_enter.action, Some(UiEventAction::InFlight(InFlightAction::PauseSimulation)));
        assert_eq!(r_enter.modal_hold, Some(true));
        assert!(r_enter.consumed);
        assert_eq!(handle.screen(), UiScreen::PauseMenu);
        assert!(handle.is_modal());

        // 3. Click ResumeFlight -> restores prior_held = false (when not waiting_for_terrain).
        let pause_layout = vfs_ui::PauseMenuLayout::compute(1280, 720);
        let resume_r = pause_layout.button_rects[0];
        let _ = ui.route_event(
            &move_cursor((resume_r.x0 + resume_r.x1) * 0.5, (resume_r.y0 + resume_r.y1) * 0.5),
            true,
            false,
        );
        let r_leave = ui.route_event(&click_left(), true, false);
        assert_eq!(r_leave.action, Some(UiEventAction::Pause(vfs_ui::PauseAction::ResumeFlight)));
        assert_eq!(r_leave.modal_hold, Some(false));
        assert_eq!(handle.screen(), UiScreen::InFlight);

        // 4. Re-enter PauseMenu while user had manually paused via Space (currently_held = true)
        //    -> ResumeFlight restores prior_held = Some(true).
        let _ = ui.route_event(
            &move_cursor((pause_r.x0 + pause_r.x1) * 0.5, (pause_r.y0 + pause_r.y1) * 0.5),
            true,
            false,
        );
        let r_enter_paused = ui.route_event(&click_left(), true, false);
        assert_eq!(r_enter_paused.modal_hold, Some(true));
        let _ = ui.route_event(
            &move_cursor((resume_r.x0 + resume_r.x1) * 0.5, (resume_r.y0 + resume_r.y1) * 0.5),
            true,
            false,
        );
        let r_leave_paused = ui.route_event(&click_left(), true, false);
        assert_eq!(r_leave_paused.modal_hold, Some(true), "must preserve user Space pause");

        // 5. Re-enter PauseMenu and resume while waiting_for_terrain = true -> modal_hold = None.
        let _ = ui.route_event(
            &move_cursor((pause_r.x0 + pause_r.x1) * 0.5, (pause_r.y0 + pause_r.y1) * 0.5),
            false,
            true,
        );
        let _ = ui.route_event(&click_left(), false, true);
        let _ = ui.route_event(
            &move_cursor((resume_r.x0 + resume_r.x1) * 0.5, (resume_r.y0 + resume_r.y1) * 0.5),
            true,
            true,
        );
        let r_waiting = ui.route_event(&click_left(), true, true);
        assert_eq!(r_waiting.modal_hold, None, "must never clobber waiting_for_terrain");

        // 5b. Terrain arrives while the modal is open: enter modal while waiting_for_terrain = true
        //     and currently_held = true -> terrain_released_under_modal() returns true (caller keeps
        //     flight held while modal stays open) and records prior_held = Some(false) so leaving the
        //     modal resumes the flight instead of staying frozen.
        let _ = ui.route_event(
            &move_cursor((pause_r.x0 + pause_r.x1) * 0.5, (pause_r.y0 + pause_r.y1) * 0.5),
            true,
            true,
        );
        let r_enter_wait = ui.route_event(&click_left(), true, true);
        assert_eq!(r_enter_wait.modal_hold, Some(true));
        assert!(ui.terrain_released_under_modal(), "flight must stay held while modal is open");
        let _ = ui.route_event(
            &move_cursor((resume_r.x0 + resume_r.x1) * 0.5, (resume_r.y0 + resume_r.y1) * 0.5),
            true,
            false,
        );
        let r_leave_after_terrain = ui.route_event(&click_left(), true, false);
        assert_eq!(
            r_leave_after_terrain.modal_hold,
            Some(false),
            "leaving modal after terrain arrived must resume flight"
        );
        assert!(!ui.terrain_released_under_modal(), "not modal once back in flight");

        // 6. ControlsCalibration sync goes through AxisMapping::checked() and reloads shaped rows
        //    while keeping ToeBrakes (and Throttle in absolute mode) linear and read-only.
        let mut mapping = AxisMapping::default();
        ui.load_mapping_into_controls(&mapping);
        handle.with_controls_mut(|ctrl| {
            ctrl.axes[0].deadzone = 0.45;
            ctrl.axes[0].exponent = 3.50;
        });
        ui.apply_controls_action(ControlsAction::UpdateAxis(FlightAxis::Pitch), &mut mapping);
        assert!((mapping.deadzone - 0.40).abs() < 1e-6);
        assert!((mapping.curve - 3.00).abs() < 1e-6);
        handle.with_controls_mut(|ctrl| {
            for (idx, axis) in FlightAxis::ALL.iter().copied().enumerate() {
                if ctrl.is_axis_shaped(axis) {
                    assert!((ctrl.axes[idx].deadzone - 0.40).abs() < 1e-6, "{axis:?} shaped deadzone");
                    assert!((ctrl.axes[idx].exponent - 3.00).abs() < 1e-6, "{axis:?} shaped curve");
                } else {
                    assert_eq!(ctrl.axes[idx].deadzone, 0.0, "{axis:?} must stay unshaped");
                    assert_eq!(ctrl.axes[idx].exponent, 1.0, "{axis:?} must stay linear");
                }
            }
        });

        // UpdateAxis(ToeBrakes) must leave mapping unchanged even if the row's values are mutated.
        let before_brakes = mapping;
        handle.with_controls_mut(|ctrl| {
            ctrl.axes[4].deadzone = 0.25;
            ctrl.axes[4].exponent = 2.00;
        });
        ui.apply_controls_action(ControlsAction::UpdateAxis(FlightAxis::ToeBrakes), &mut mapping);
        assert_eq!(mapping, before_brakes, "UpdateAxis(ToeBrakes) must not rewrite AxisMapping");

        // In absolute throttle mode, UpdateAxis(Throttle) must also leave mapping unchanged.
        mapping.absolute_throttle = true;
        ui.load_mapping_into_controls(&mapping);
        let before_abs_throttle = mapping;
        handle.with_controls_mut(|ctrl| {
            assert!(!ctrl.is_axis_shaped(FlightAxis::Throttle));
            ctrl.axes[3].deadzone = 0.12;
            ctrl.axes[3].exponent = 1.80;
        });
        ui.apply_controls_action(ControlsAction::UpdateAxis(FlightAxis::Throttle), &mut mapping);
        assert_eq!(
            mapping, before_abs_throttle,
            "UpdateAxis(Throttle) in absolute mode must not rewrite AxisMapping"
        );
        mapping.absolute_throttle = false;

        ui.apply_controls_action(ControlsAction::ResetDefaults, &mut mapping);
        assert_eq!(mapping.deadzone, AxisMapping::default().deadzone);
        assert_eq!(mapping.curve, AxisMapping::default().curve);
        handle.with_controls_mut(|ctrl| {
            for (idx, axis) in FlightAxis::ALL.iter().copied().enumerate() {
                if ctrl.is_axis_shaped(axis) {
                    assert!((ctrl.axes[idx].deadzone - AxisMapping::default().deadzone as f32).abs() < 1e-6);
                    assert!((ctrl.axes[idx].exponent - AxisMapping::default().curve as f32).abs() < 1e-6);
                } else {
                    assert_eq!(ctrl.axes[idx].deadzone, 0.0);
                    assert_eq!(ctrl.axes[idx].exponent, 1.0);
                }
            }
        });

        // Moving pointer away from toolbar & letting it idle clears wants_pointer.
        let _ = ui.route_event(&move_cursor(10.0, 500.0), false, false);
        assert!(!handle.wants_pointer());
        handle.tick(vfs_ui::POINTER_AUTO_HIDE_SECONDS + 1.0);
        assert!(!handle.wants_pointer());
    }

    #[test]
    fn gate_8_3_restart_and_launch_preserve_model_and_active_airport() {
        let kbos = world::airport("KBOS").expect("KBOS");
        let rwy = kbos.runways[0].id.clone();
        let surface = Arc::new(test_surface(&kbos));
        let env = EnvironmentSnapshot {
            terrain: surface.clone(),
            weather: Weather::default(),
            utc: flight::afternoon_utc(),
            turbulence_seed: 1,
        };

        for model in [flight::Model::Systems, flight::Model::M7Ground, flight::Model::M7GroundWind] {
            let expected_label = flight::model_label(&model.aircraft());
            let expected_id = model.aircraft().flight_model.as_ref().map(|fm| fm.model_id.clone());

            let approach = flight::approach_start(&kbos, &rwy, &surface).expect("approach");
            let (_eng, ac) = flight::engine(env.clone(), &approach, SystemsInitialCondition::Running, model)
                .expect("engine approach");
            assert_eq!(flight::model_label(&ac), expected_label);
            assert_eq!(ac.flight_model.as_ref().map(|fm| fm.model_id.clone()), expected_id);

            let (cold, on_runway) = launch_start_mode(InitialAircraftState::RampColdAndDark);
            assert!(cold && on_runway);
            let parked = flight::runway_start(&kbos, &rwy, &surface, &model.aircraft()).expect("parked");
            let (eng2, ac2) =
                flight::engine(env.clone(), &parked, SystemsInitialCondition::ColdAndDark, model)
                    .expect("engine cold");
            assert_eq!(flight::model_label(&ac2), expected_label);
            assert_eq!(ac2.flight_model.as_ref().map(|fm| fm.model_id.clone()), expected_id);
            let sum = LiveFlightSummary::from_live(
                &eng2.snapshot().expect("snapshot"),
                &kbos,
                &rwy,
                &Weather::default(),
                &ac2,
                true,
                on_runway,
            );
            assert!(sum.destination_icao_and_name().starts_with("KBOS"));
            assert!(sum.scenario_subtitle().ends_with(expected_label));
        }
    }

    #[test]
    fn gate_8_2_2_weather_sheet_change_replays_bit_for_bit() {
        let kjac = world::airport("KJAC").expect("KJAC");
        let surface = Arc::new(test_surface(&kjac));
        let start = flight::approach_start(&kjac, "19", &surface).expect("approach");
        let terrain = Arc::new(vfs_sim::terrain::AnalyticTerrain::new(kjac.lat, kjac.lon, kjac.elevation));
        let env = EnvironmentSnapshot {
            terrain,
            weather: Weather::default(),
            utc: flight::afternoon_utc(),
            turbulence_seed: 1,
        };
        let (mut eng, ac) =
            flight::engine(env.clone(), &start, SystemsInitialCondition::Running, flight::Model::Systems)
                .expect("engine");
        for _ in 0..30 {
            eng.step().expect("step before weather edit");
        }

        // Apply a WeatherTimeSheet edit via weather_draft_to_requests (exact same Command path as dev.rs).
        let draft = WeatherDraft {
            wind_dir_deg: 245.0,
            wind_speed_kt: 14.0,
            wind_gust_kt: 20.0,
            qnh_hpa: 1004.0,
            cumulus_cover: 0.65,
            cloud_base_ft: 2_800.0,
            cirrus_cover: 0.30,
            rain: 0.25,
            snow: 0.0,
            wetness: 0.40,
            snow_cover: 0.0,
        };
        let reqs = weather_draft_to_requests(eng.environment.weather, &draft);
        let mut applied_weather = None;
        for req in reqs {
            if let dev::Request::Sim(flight::Command::Weather(w)) = req {
                let checked = vfs_sim::validation::checked_weather(&w).expect("valid weather");
                eng.environment.weather = checked;
                applied_weather = Some(checked);
            }
        }
        assert!(applied_weather.is_some(), "weather_draft_to_requests must emit Sim(Command::Weather)");
        for _ in 0..30 {
            eng.step().expect("step after weather edit");
        }
        let recorded_final = eng.snapshot().expect("final snapshot");
        let recording = eng.recording().expect("recording");
        let bytes = recording.to_bytes().expect("serialize recording");
        let restored = vfs_sim::recording::Recording::from_bytes(&bytes, &ac).expect("deserialize recording");

        let (mut replay_eng, _) =
            flight::engine(env, &start, SystemsInitialCondition::Running, flight::Model::Systems)
                .expect("replay engine");
        let mut session = replay_eng.begin_replay(restored).expect("begin replay");
        let progress = session.advance(&mut replay_eng, 100).expect("advance replay");
        assert!(matches!(progress, vfs_sim::engine::ReplayProgress::Complete(_)));
        let replayed_final = replay_eng.snapshot().expect("replayed snapshot");

        // Exact bit-for-bit equality across the entire packed simulation state + applied weather.
        assert_eq!(
            vfs_sim::dynamics::pack(&recorded_final.state).map(f64::to_bits),
            vfs_sim::dynamics::pack(&replayed_final.state).map(f64::to_bits)
        );
        assert_eq!(replay_eng.environment.weather.qnh.to_bits(), applied_weather.unwrap().qnh.to_bits());
        assert_eq!(
            replay_eng.environment.weather.wind_speed.to_bits(),
            applied_weather.unwrap().wind_speed.to_bits()
        );
    }

    #[test]
    fn gate_8_2_2_preflight_airport_picker_attribution_mute_sync_and_dev_quarantine() {
        // 1. PreflightSheet reads real AircraftDefinition + single-source start fuel (zero literals).
        let mut custom_ac = flight::Model::Systems.aircraft();
        custom_ac.name = "Custom Bush 220".to_owned();
        custom_ac.empty_mass = 812.0;
        custom_ac.payload_mass = 195.0;
        custom_ac.fuel_capacity = 180.0;
        custom_ac.v_speeds.never_exceed = 145.0 * KNOT;
        let specs = preflight_specs_from(&custom_ac, flight::default_start_fuel_kg(&custom_ac));
        assert_eq!(specs.name, "Custom Bush 220");
        assert!((specs.empty_mass_kg - 812.0).abs() < 1e-6);
        assert!((specs.payload_mass_kg - 195.0).abs() < 1e-6);
        assert!((specs.fuel_capacity_kg - 180.0).abs() < 1e-6);
        assert!((specs.fuel_capacity_us_gal() - 180.0 / KG_PER_US_GAL_100LL).abs() < 1e-6);
        assert!((specs.start_fuel_kg - 180.0).abs() < 1e-6);
        assert!((specs.v_ne_kt - 145.0).abs() < 1e-6);

        // 2. WorldMapPlanner lists every airport in vfs_world::airports::airports() with true headings.
        let table = vfs_world::airports::airports();
        let choices = airport_choices();
        assert_eq!(choices.len(), table.len());
        for ap in table {
            let found = choices.iter().find(|c| c.icao == ap.icao).expect("airport in choices");
            assert_eq!(found.runways.len(), ap.runways.len());
            for r in &found.runways {
                assert!(
                    r.display_label().contains("°T"),
                    "true heading label T missing: {}",
                    r.display_label()
                );
            }
        }
        assert!(choices.iter().any(|c| c.icao == "KJAC"));
        assert!(choices.iter().any(|c| c.icao == "KBOS"));

        // 3. Single-source attribution matches main.rs::credits(buildings, snow) verbatim + Terrarium + fonts.
        for (buildings, snow) in [(true, false), (false, true), (true, true)] {
            let base = crate::credits(buildings, snow);
            let combined = ui_attribution_lines(base.clone());
            assert_eq!(&combined[..base.len()], base.as_slice());
            let joined = combined.join("\n");
            for line in vfs_world::stream::ATTRIBUTION {
                assert!(joined.contains(line), "missing Terrarium attribution line: {line}");
            }
            assert!(combined.iter().any(|l| l == UI_FONTS_ATTRIBUTION));
        }

        // 4. First-Run gating & quarantine notice propagation.
        assert_eq!(initial_ui_screen(false, false), UiScreen::FirstRun);
        assert_eq!(initial_ui_screen(true, false), UiScreen::InFlight);
        assert_eq!(initial_ui_screen(true, true), UiScreen::FirstRun);
        let handle = UiOverlayHandle::detached(1280, 720, LiveFlightSummary::default());
        let notice = "Previous settings file was unreadable and saved as settings.toml.bad-20261213";
        handle.set_quarantine_notice(Some(notice.to_owned()));
        let mut ctrl = UiController::new(handle.clone(), false);

        // 5. Bidirectional mute sync between GraphicsAudioSheet and InFlightHud.
        handle.set_screen(UiScreen::GraphicsAudio);
        let g_layout = vfs_ui::GraphicsAudioSheet::new().ensure_layout(1280, 720).clone();
        let mute_r = g_layout.mute_rect;
        let _ = ctrl.route_event(
            &move_cursor((mute_r.x0 + mute_r.x1) * 0.5, (mute_r.y0 + mute_r.y1) * 0.5),
            true,
            false,
        );
        let r = ctrl.route_event(&click_left(), true, false);
        assert_eq!(r.action, Some(UiEventAction::Graphics(GraphicsAction::ToggleMute(true))));
        assert!(ctrl.muted);
        assert!(!ctrl.audio_active(false, false, false));
        handle.with_in_flight_mut(|hud| assert!(hud.audio_muted, "InFlightHud must reflect Graphics mute"));

        // 6. DevOverlay quarantine (--dev required under --ui; without --ui unchanged).
        assert!(!should_allocate_dev_overlay(true, false), "--ui without --dev must quarantine DevOverlay");
        assert!(should_allocate_dev_overlay(true, true), "--ui --dev must allow DevOverlay");
        assert!(should_allocate_dev_overlay(false, false), "without --ui must stay unchanged");
    }

    #[test]
    fn gate_8_4_headless_vello_renders_all_five_screens_at_1x_and_2x() -> anyhow::Result<()> {
        let kbos = world::airport("KBOS").expect("KBOS");
        let rwy = kbos.runways[0].id.clone();
        let aircraft = flight::Model::M7GroundWind.aircraft();
        let weather = Weather {
            wind_direction: 270.0,
            wind_speed: 12.0 * KNOT,
            gust: 18.0 * KNOT,
            qnh: 1015.0,
            ..Weather::default()
        };
        // Physically consistent 3 nm final for KBOS Runway 04L (field elev 20 ft MSL, rwy true hdg 20°).
        let mut snap = sample_snapshot(42.3130, -71.0358);
        snap.sensors.altitude_indicated = 1_000.0 * FOOT;
        snap.sensors.agl = 980.0 * FOOT;
        snap.sensors.ias = 68.0 * KNOT;
        snap.controls.flaps = 0.5;
        snap.sensors.heading = 20.0;
        snap.sensors.track = 22.0;
        snap.sensors.location.altitude = 1_000.0 * FOOT;
        let summary = LiveFlightSummary::from_live(&snap, &kbos, &rwy, &weather, &aircraft, false, false);

        let (lat, lon) = (42.3656 * DEG, -71.0096 * DEG);
        let [north, east, down] = vfs_core::geodesy::ned_basis(lat, lon);
        let direction = |heading_deg: f64, pitch_deg: f64| {
            let h = heading_deg * DEG;
            let p = pitch_deg * DEG;
            let horiz = vfs_core::math::add(
                vfs_core::math::scale(north, h.cos()),
                vfs_core::math::scale(east, h.sin()),
            );
            let v = vfs_core::math::add(
                vfs_core::math::scale(horiz, p.cos()),
                vfs_core::math::scale(down, -p.sin()),
            );
            vfs_render::glam::Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32)
        };
        let inputs = vfs_render::FrameInputs {
            eye_ecef: vfs_render::glam::DVec3::from(vfs_core::geodesy::to_ecef(lat, lon, 300.0)),
            forward: direction(270.0, -3.0),
            up: vfs_render::glam::Vec3::new(-down[0] as f32, -down[1] as f32, -down[2] as f32),
            fov_y: 55_f32.to_radians(),
            sun: direction(225.0, 26.0),
            exposure: vfs_render::Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };

        let out_dir = std::env::var_os("VFS_M8_UI_CAPTURES").map(std::path::PathBuf::from);
        if let Some(dir) = &out_dir {
            std::fs::create_dir_all(dir)?;
        }

        let screens = [
            ("01-in-flight", UiScreen::InFlight),
            ("02-pause-menu-kbos", UiScreen::PauseMenu),
            ("03-hangar-home", UiScreen::HangarHome),
            ("04-world-map", UiScreen::WorldMapPlanner),
            ("05-controls-calibration", UiScreen::ControlsCalibration),
        ];

        for (scale_name, scale, width, height) in
            [("1x", 1.0_f64, 1280_u32, 720_u32), ("2x", 2.0_f64, 2560_u32, 1440_u32)]
        {
            let Some(mut capture) = Capture::for_test(width, height) else {
                return Ok(());
            };
            let baseline = capture.frame(&inputs)?;
            let (pass, handle) =
                UiOverlayPass::new(capture.gpu(), CAPTURE_FORMAT, width, height, summary.clone())?;
            handle.set_scale_factor(scale);
            let ctrl = UiController::new(handle.clone(), false);
            ctrl.load_mapping_into_controls(&AxisMapping::default());
            ctrl.sync_live_screens(summary.clone(), &kbos, &rwy, false, false, &aircraft);
            capture.renderer_mut().add_overlay(Box::new(pass));

            for (name, screen) in screens {
                handle.set_screen(screen);
                if screen == UiScreen::InFlight {
                    handle.with_in_flight_mut(|hud| {
                        hud.set_pointer_idle(false);
                        hud.kneeboard_open = true;
                    });
                }
                let pixels = capture.frame(&inputs)?;
                let changed = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(baseline.as_chunks::<4>().0.iter())
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(changed > 500, "{name}@{scale_name}: overlay drew only {changed} pixels");
                if let Some(dir) = &out_dir {
                    write_rgba_png(&dir.join(format!("{name}-{scale_name}.png")), width, height, &pixels)?;
                }
            }
        }
        Ok(())
    }

    #[test]
    fn gate_8_2_4_headless_vello_renders_step2_screens_at_1x_and_2x() -> anyhow::Result<()> {
        let kbos = world::airport("KBOS").expect("KBOS");
        let rwy = kbos.runways[0].id.clone();
        let aircraft = flight::Model::M7GroundWind.aircraft();
        let weather = Weather {
            wind_direction: 270.0,
            wind_speed: 12.0 * KNOT,
            gust: 18.0 * KNOT,
            qnh: 1015.0,
            cloud_coverage: 0.45,
            cloud_base: 3_800.0 * FOOT,
            ..Weather::default()
        };
        let mut snap = sample_snapshot(42.3130, -71.0358);
        snap.sensors.altitude_indicated = 1_000.0 * FOOT;
        snap.sensors.agl = 980.0 * FOOT;
        snap.sensors.ias = 68.0 * KNOT;
        snap.controls.flaps = 0.5;
        snap.sensors.heading = 20.0;
        snap.sensors.track = 22.0;
        snap.sensors.location.altitude = 1_000.0 * FOOT;
        let summary = LiveFlightSummary::from_live(&snap, &kbos, &rwy, &weather, &aircraft, false, false);

        let (lat, lon) = (42.3656 * DEG, -71.0096 * DEG);
        let [north, east, down] = vfs_core::geodesy::ned_basis(lat, lon);
        let direction = |heading_deg: f64, pitch_deg: f64| {
            let h = heading_deg * DEG;
            let p = pitch_deg * DEG;
            let horiz = vfs_core::math::add(
                vfs_core::math::scale(north, h.cos()),
                vfs_core::math::scale(east, h.sin()),
            );
            let v = vfs_core::math::add(
                vfs_core::math::scale(horiz, p.cos()),
                vfs_core::math::scale(down, -p.sin()),
            );
            vfs_render::glam::Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32)
        };
        let inputs = vfs_render::FrameInputs {
            eye_ecef: vfs_render::glam::DVec3::from(vfs_core::geodesy::to_ecef(lat, lon, 300.0)),
            forward: direction(270.0, -3.0),
            up: vfs_render::glam::Vec3::new(-down[0] as f32, -down[1] as f32, -down[2] as f32),
            fov_y: 55_f32.to_radians(),
            sun: direction(225.0, 26.0),
            exposure: vfs_render::Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };

        let out_dir = std::env::var_os("VFS_M8_STEP2_CAPTURES").map(std::path::PathBuf::from);
        if let Some(dir) = &out_dir {
            std::fs::create_dir_all(dir)?;
        }

        let attr = ui_attribution_lines(crate::credits(true, false));
        let screens = [
            ("06-weather-time", UiScreen::WeatherTime),
            ("07-graphics-audio", UiScreen::GraphicsAudio),
            ("08-preflight", UiScreen::Preflight),
            ("09-first-run", UiScreen::FirstRun),
            ("10-world-map-kbos", UiScreen::WorldMapPlanner),
        ];

        for (scale_name, scale, width, height) in
            [("1x", 1.0_f64, 1280_u32, 720_u32), ("2x", 2.0_f64, 2560_u32, 1440_u32)]
        {
            let Some(mut capture) = Capture::for_test(width, height) else {
                return Ok(());
            };
            let baseline = capture.frame(&inputs)?;
            let (pass, handle) =
                UiOverlayPass::new(capture.gpu(), CAPTURE_FORMAT, width, height, summary.clone())?;
            handle.set_scale_factor(scale);
            let ctrl = UiController::new(handle.clone(), false);
            ctrl.load_mapping_into_controls(&AxisMapping::default());
            handle.set_world_map_airports(airport_choices());
            ctrl.sync_live_screens(summary.clone(), &kbos, &rwy, false, false, &aircraft);
            handle.set_weather_sheet_state(
                false,
                weather_draft_from_live(&weather, dev::Cirrus::default(), 0.0, 0.0, 0.2, 0.0),
                19 * 60 + 30,
                SeasonChoice::Summer,
            );
            handle.set_weather_metar_status(
                Some("KBOS 111954Z 27012G18KT 10SM SCT038 22/11 A2997".to_owned()),
                Some("19:54Z".to_owned()),
                None,
            );
            handle.set_graphics_state(vfs_ui::GraphicsState {
                preset: vfs_ui::GraphicsPreset::Balanced,
                preset_values: preset_table_values(height),
                render_scale: 1.0,
                sharpen: true,
                reflections: true,
                audio_muted: false,
                in_flight: false,
                cache_path_label: "~/.cache/vectorfs".to_owned(),
                cache_size_mb: Some(148.4),
                cache_clear_scheduled: false,
                attribution_lines: attr.clone(),
            });
            handle.set_preflight_specs(preflight_specs_from(
                &aircraft,
                flight::default_start_fuel_kg(&aircraft),
            ));
            handle.set_preflight_start_state(InitialAircraftState::FinalApproach);
            handle.set_first_run_info(
                "~/.cache/vectorfs",
                Some("Standard Flight Stick (USB)".to_owned()),
                attr.clone(),
            );
            capture.renderer_mut().add_overlay(Box::new(pass));

            for (name, screen) in screens {
                let parent = match screen {
                    UiScreen::WeatherTime => UiScreen::InFlight,
                    _ => UiScreen::HangarHome,
                };
                handle.set_screen(parent);
                handle.set_screen(screen);
                let pixels = capture.frame(&inputs)?;
                let changed = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(baseline.as_chunks::<4>().0.iter())
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(changed > 500, "{name}@{scale_name}: overlay drew only {changed} pixels");
                if let Some(dir) = &out_dir {
                    write_rgba_png(&dir.join(format!("{name}-{scale_name}.png")), width, height, &pixels)?;
                }
            }
        }
        Ok(())
    }

    /// The GPS's search over the flight finds the VOR beside Jackson Hole as well as the airport, takes
    /// the click on it, and leaves the keys to the flight again. `VFS_M8_UI_CAPTURES` keeps its picture.
    #[test]
    fn the_direct_to_search_opens_over_the_flight() -> anyhow::Result<()> {
        let (width, height) = (1920_u32, 1080_u32);
        let Some(mut capture) = Capture::for_test(width, height) else {
            return Ok(());
        };
        let summary = LiveFlightSummary::default();
        let (pass, handle) = UiOverlayPass::new(capture.gpu(), CAPTURE_FORMAT, width, height, summary)?;
        capture.renderer_mut().add_overlay(Box::new(pass));
        let up = vfs_render::glam::Vec3::X;
        let inputs = vfs_render::FrameInputs {
            eye_ecef: vfs_render::glam::DVec3::from(vfs_core::geodesy::to_ecef(0.0, 0.0, 300.0)),
            forward: vfs_render::glam::Vec3::Z,
            up,
            fov_y: 55_f32.to_radians(),
            sun: up,
            exposure: vfs_render::Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let before = capture.frame(&inputs)?;
        assert!(!handle.is_typing());
        let here = vfs_core::geodesy::Geodetic { lat: 0.761, lon: -1.932, altitude: 2_500.0 };
        handle.with_in_flight_mut(|hud| {
            hud.open_direct_to(std::sync::Arc::new(crate::places::Places { here }));
            assert!(hud.type_direct_to("jac"));
        });
        assert!(handle.is_typing() && !handle.is_modal());
        let pixels = capture.frame(&inputs)?;
        assert!(pixels != before, "the search draws nothing");
        if let Some(dir) = std::env::var_os("VFS_M8_UI_CAPTURES").map(std::path::PathBuf::from) {
            std::fs::create_dir_all(&dir)?;
            write_rgba_png(&dir.join("direct-to.png"), width, height, &pixels)?;
        }
        // The second result, under the box.
        let device_id = winit::event::DeviceId::dummy();
        let position = winit::dpi::PhysicalPosition::new(900.0, 160.0 + 4.0 + 44.0 * 1.5);
        handle.handle_screen_event(&WindowEvent::CursorMoved { device_id, position });
        assert!(handle.wants_pointer());
        let press = WindowEvent::MouseInput {
            device_id,
            state: ElementState::Pressed,
            button: winit::event::MouseButton::Left,
        };
        let action = handle.handle_screen_event(&press);
        assert_eq!(action, Some(UiEventAction::InFlight(InFlightAction::DirectTo)));
        let chosen = handle.with_in_flight_mut(|hud| hud.take_direct_to()).unwrap();
        assert_eq!((chosen.icao.as_str(), chosen.station.is_some()), ("JAC", true));
        assert!(!handle.is_typing());
        Ok(())
    }

    /// The map with every airport to find: the six airports' chart, a search, and the real chart from
    /// close by to the whole world, at two sizes. `VFS_M8_UI_CAPTURES` keeps the pictures.
    #[test]
    fn the_world_map_draws_every_airport() -> anyhow::Result<()> {
        let out_dir = std::env::var_os("VFS_M8_UI_CAPTURES").map(std::path::PathBuf::from);
        if let Some(dir) = &out_dir {
            std::fs::create_dir_all(dir)?;
        }
        for (width, height) in [(1920_u32, 1080_u32), (1280, 720)] {
            let Some(mut capture) = Capture::for_test(width, height) else {
                return Ok(());
            };
            let (pass, handle) = UiOverlayPass::new(
                capture.gpu(),
                CAPTURE_FORMAT,
                width,
                height,
                LiveFlightSummary::default(),
            )?;
            handle.set_world_map_source(std::sync::Arc::new(crate::map_airports::Database));
            handle.set_world_map_launch("KJAC", "19");
            capture.renderer_mut().add_overlay(Box::new(pass));
            handle.set_screen(UiScreen::HangarHome);
            handle.set_screen(UiScreen::WorldMapPlanner);
            let [north, _, down] = vfs_core::geodesy::ned_basis(0.0, 0.0);
            let vector = |v: [f64; 3]| vfs_render::glam::Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
            let inputs = vfs_render::FrameInputs {
                eye_ecef: vfs_render::glam::DVec3::from(vfs_core::geodesy::to_ecef(0.0, 0.0, 300.0)),
                forward: vector(north),
                up: -vector(down),
                fov_y: 55_f32.to_radians(),
                sun: -vector(down),
                exposure: vfs_render::Exposure::Manual(10.0),
                dt: 1.0 / 60.0,
            };
            let mut last = Vec::new();
            for (name, fly, find, zoom) in [
                ("1-kjac", None, "", 0.0),
                ("2-search", None, "sao paulo", 0.0),
                ("3-vagar", Some(("EKVG", "12")), "", 0.0),
                ("4-paro-region", Some(("VQPR", "15")), "", -7.0),
                ("5-europe", Some(("EDDF", "07C")), "", -16.0),
                ("6-world", None, "", -30.0),
                ("7-denver", Some(("KDEN", "16R")), "", 0.0),
            ] {
                if let Some((airport, runway)) = fly {
                    handle.set_world_map_launch(airport, runway);
                    capture.frame(&inputs)?;
                }
                handle.with_world_map_mut(|map| {
                    if zoom != 0.0 {
                        map.zoom_chart(zoom / 4.0);
                        (0..3).for_each(|_| map.zoom_chart(zoom / 4.0));
                    }
                    map.type_text(find);
                });
                let pixels = capture.frame(&inputs)?;
                assert!(pixels != last, "{name} at {width} by {height} draws nothing new");
                if let Some(dir) = &out_dir {
                    write_rgba_png(&dir.join(format!("map-{name}-{height}.png")), width, height, &pixels)?;
                }
                last = pixels;
            }
        }
        Ok(())
    }

    #[test]
    fn gate_8_2_2_graphics_sheet_presets_match_presets_table() {
        let table_values = preset_table_values(900);
        let mut sheet = vfs_ui::GraphicsAudioSheet::new();
        sheet.set_state(vfs_ui::GraphicsState { preset_values: table_values, ..Default::default() });
        let layout = sheet.ensure_layout(1280, 720).clone();

        for (i, preset) in vfs_ui::GraphicsPreset::SELECTABLE.into_iter().enumerate() {
            let rect = layout.preset_rects[i];
            let _ =
                sheet.handle_event(&move_cursor((rect.x0 + rect.x1) * 0.5, (rect.y0 + rect.y1) * 0.5), 1.0);
            let act = sheet.handle_event(&click_left(), 1.0);
            assert_eq!(act, Some(vfs_ui::GraphicsAction::SelectPreset(preset)));

            let mapped = graphics_preset_to_table(preset).expect("named preset");
            let expected = crate::presets::values(mapped);
            let crate::presets::RenderSize::Scale(expected_scale) = expected.render else {
                panic!("expected RenderSize::Scale for {preset:?}");
            };
            assert!(
                (sheet.state().render_scale - expected_scale).abs() < 1e-6,
                "{preset:?}: sheet scale {} != presets::values scale {expected_scale}",
                sheet.state().render_scale
            );
            assert_eq!(sheet.state().sharpen, expected.sharpen, "{preset:?}: sharpen");
            assert_eq!(sheet.state().reflections, expected.reflections, "{preset:?}: reflections");
            assert_eq!(
                vfs_ui::GraphicsPreset::classify_with(
                    preset,
                    table_values,
                    expected_scale,
                    expected.sharpen,
                    expected.reflections,
                ),
                preset,
                "{preset:?} must classify back to itself cleanly"
            );
            assert!(
                vfs_ui::RENDER_SCALES.iter().any(|&step| (step - expected_scale).abs() < 1e-6),
                "{preset:?} scale {expected_scale} must sit on RENDER_SCALES"
            );
        }

        assert_eq!(graphics_preset_to_table(vfs_ui::GraphicsPreset::Custom), None);
        let defaults = crate::settings::UiSettings::default();
        let balanced = crate::presets::values(crate::presets::Preset::Balanced);
        assert_eq!(crate::presets::RenderSize::Scale(defaults.render_scale), balanced.render);
        assert_eq!(defaults.sharpen, balanced.sharpen);
        assert_eq!(defaults.reflections, balanced.reflections);
    }

    #[test]
    fn runway_ready_labels_pause_and_hangar_screens() {
        let aircraft = flight::Model::Systems.aircraft();
        let kjac = world::airport("KJAC").expect("KJAC");
        let weather = Weather::default();
        let snap = sample_snapshot(43.6073, -110.7377);

        let ready = LiveFlightSummary::from_live_at_utc(
            &snap,
            snap.sensors.utc,
            &kjac,
            "19",
            &weather,
            &aircraft,
            false,
            true,
        );
        let approach = LiveFlightSummary::from_live_at_utc(
            &snap,
            snap.sensors.utc,
            &kjac,
            "19",
            &weather,
            &aircraft,
            false,
            false,
        );
        let cold = LiveFlightSummary::from_live_at_utc(
            &snap,
            snap.sensors.utc,
            &kjac,
            "19",
            &weather,
            &aircraft,
            true,
            true,
        );

        assert!(ready.scenario_subtitle().contains("Runway ready"), "{}", ready.scenario_subtitle());
        assert!(approach.scenario_subtitle().contains("Approach"), "{}", approach.scenario_subtitle());
        assert!(cold.scenario_subtitle().contains("Cold & dark"), "{}", cold.scenario_subtitle());

        assert_eq!(hangar_start_kind(false, true), "Runway ready");
        assert_eq!(hangar_start_kind(false, false), "3 nm final");
        assert_eq!(hangar_start_kind(true, true), "Cold & dark");
        assert_eq!(hangar_start_kind(true, false), "Cold & dark");

        assert_eq!(pause_start_kind(false, true), "Runway ready");
        assert_eq!(pause_start_kind(false, false), "Approach");
        assert_eq!(pause_start_kind(true, true), "Cold & dark");
        assert_eq!(pause_start_kind(true, false), "Cold & dark");
    }
}
