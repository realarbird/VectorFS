//! Developer overlay: the web build's controls and engineering readouts in plain egui, kept until
//! the product UI replaces them. Backquote shows and hides it. It never ships in the product UI.

use std::collections::VecDeque;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::Datelike;
use egui::{ClippedPrimitive, TexturesDelta};
use egui_wgpu::{RendererOptions, ScreenDescriptor};
use vfs_core::math::{DEG, FOOT, KNOT};
use vfs_core::types::{AircraftDefinition, AutopilotCommand, SimulationSnapshot, VerticalMode, Weather};
use vfs_input::{AxisMapping, Pad};
use vfs_model::ModelStatus;
use vfs_render::{Gpu, OverlayPass};
use vfs_sim::recording::Recording;
use vfs_world::airports::Airport;
use vfs_world::metar::{CloudLayer, MetarCache, MetarObservation, observed};
use winit::event::WindowEvent;
use winit::window::Window;

use crate::course::Mode;
use crate::flight::{Command, GroundRecord, model_label};
use crate::stations;

/// Telemetry rows kept for the CSV export: a minute at 60 frames a second, as the web build kept.
const HISTORY: usize = 3600;
const PANEL_WIDTH: f32 = 360.0;
/// Ticks after a sent autopilot command before the overlay trusts the simulation's copy again.
pub const AUTOPILOT_SETTLE_TICKS: u64 = 2;
const CSV_HEADER: &str = "time_s,utc,latitude_deg,longitude_deg,altitude_msl_m,altitude_agl_m,cas_mps,\
    tas_mps,ground_speed_mps,vertical_speed_mps,roll_rad,pitch_rad,heading_true_deg,aoa_rad,rpm,fuel_kg,fuel_flow_kg_s";

/// What the overlay asks of the window this frame.
pub enum Request {
    Sim(Command),
    /// The autopilot's command edited: the overlay's copy before and after.
    Autopilot(AutopilotCommand, AutopilotCommand),
    /// Presses NAV or APR, for which the cockpit has no buttons yet.
    Course(Mode),
    /// Starts a new flight three miles out on final to `runway` at `airport`, moving the world
    /// there if it is elsewhere.
    Restart {
        airport: String,
        runway: String,
        weather: Weather,
    },
    /// Loads a glTF aircraft model in place of the one drawn.
    LoadModel(PathBuf),
    /// Renders the scene at this fraction of the window's size and upscales it.
    RenderScale(f32),
    /// Turns the GPU time of each pass on or off.
    GpuTiming(bool),
    /// Turns sharpening of an upscaled frame on or off.
    Sharpen(bool),
    /// Turns screen-space reflections on or off.
    Reflections(bool),
    /// How wet paved surfaces look, 0 to 1.
    Wetness(f32),
    /// How hard rain falls around the eye, 0 to 1.
    Rain(f32),
    /// How hard snow falls around the eye, 0 to 1.
    Snow(f32),
    /// How much snow lies on the ground, 0 to 1.
    SnowCover(f32),
    /// Cirrus: its cover, 0 to 1, and its base over the station, metres.
    Cirrus(Cirrus),
    /// Seasonal foliage override (`auto`, a named season, or a specific day of the year).
    Season(Season),
}

/// Maps a calendar `(month, day)` onto the 1-based non-leap 365-day year (`1..=365`), folding
/// February 29 onto February 28 (`59`) so dates after February never shift by a day in leap years.
fn non_leap_day(month: u32, day: u32) -> Option<u16> {
    const MONTH_STARTS: [u16; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    const MONTH_LEN: [u32; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let idx = usize::try_from(month.checked_sub(1)?).ok()?;
    let max = *MONTH_LEN.get(idx)?;
    if day == 0 || day > max {
        return None;
    }
    let clamped = if month == 2 && day == 29 { 28 } else { day };
    Some(MONTH_STARTS[idx] + clamped as u16)
}

/// What calendar date drives the seasons: the trees' foliage and the ground's tint (`--season` and
/// the developer overlay), and, for `Auto` and a `Date`, the day's snow map (`snow_date`).
/// In the interactive window this defaults to [`Season::Auto`] (the simulation's UTC date,
/// `snapshot.sensors.utc`); captures pass an explicit override (defaulting to [`Season::Summer`])
/// so their frames stay deterministic regardless of the day they are run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Season {
    /// Follow the simulation's UTC date (`snapshot.sensors.utc`).
    #[default]
    Auto,
    /// Mid-spring (May 1, day 121).
    Spring,
    /// Mid-summer (July 15, day 196).
    Summer,
    /// Mid-autumn (October 12, day 285).
    Autumn,
    /// Mid-winter (January 15, day 15).
    Winter,
    /// A specific 1-based day of the year (`1..=365`, January 1 = 1).
    Day(u16),
    /// A date with its year (`YYYY-MM-DD`): its day of the year, and the day's snow map.
    Date(chrono::NaiveDate),
}

impl Season {
    /// Parses `auto`, `spring`, `summer`, `autumn`/`fall`, `winter`, a date (`MM-DD`, or
    /// `YYYY-MM-DD`, which keeps its year for the day's snow map; mapped onto the non-leap 365-day
    /// calendar with Feb 29 -> Feb 28), or a 1-based day number (`1..=365`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        match lower.as_str() {
            "auto" => return Ok(Self::Auto),
            "spring" => return Ok(Self::Spring),
            "summer" => return Ok(Self::Summer),
            "autumn" | "fall" => return Ok(Self::Autumn),
            "winter" => return Ok(Self::Winter),
            _ => {}
        }
        if let Ok(day) = trimmed.parse::<u16>()
            && (1..=365).contains(&day)
        {
            return Ok(Self::Day(day));
        }
        if let Ok(date) = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
            return Ok(Self::Date(date));
        }
        if let Ok(date) = chrono::NaiveDate::parse_from_str(&format!("2024-{trimmed}"), "%Y-%m-%d")
            && let Some(day) = non_leap_day(date.month(), date.day())
        {
            return Ok(Self::Day(day));
        }
        Err(format!(
            "invalid season '{raw}': use auto, spring, summer, autumn, winter, MM-DD, YYYY-MM-DD, or 1..365"
        ))
    }

    /// Resolves to a 0-based day of the year (`0.0..365.0`, January 1 = 0). `Season::Auto`
    /// follows `utc_ms` (milliseconds since the Unix epoch, typically `snapshot.sensors.utc`).
    pub fn day_of_year(self, utc_ms: f64) -> f32 {
        match self {
            Self::Auto => {
                let ms = if utc_ms.is_finite() { utc_ms.round() as i64 } else { now_ms() };
                chrono::DateTime::from_timestamp_millis(ms)
                    .and_then(|dt| non_leap_day(dt.month(), dt.day()))
                    .map_or(vfs_scenery::SUMMER_DAY_OF_YEAR, |day| f32::from(day - 1))
            }
            Self::Spring => 120.0,
            Self::Summer => vfs_scenery::SUMMER_DAY_OF_YEAR,
            Self::Autumn => 284.0,
            Self::Winter => 14.0,
            Self::Day(day) => f32::from(day.clamp(1, 365) - 1),
            Self::Date(date) => non_leap_day(date.month(), date.day()).map_or(0.0, |day| f32::from(day - 1)),
        }
    }

    /// The date whose snow map lies on the ground (docs/design/snow.md): the simulation's UTC
    /// date for `Auto` (`utc_ms`, milliseconds since the Unix epoch, or now when it isn't
    /// finite), a `Date`'s own, and none for a season or a day without a year, whose snow comes
    /// from the weather alone.
    pub fn snow_date(self, utc_ms: f64) -> Option<chrono::NaiveDate> {
        match self {
            Self::Auto => {
                let ms = if utc_ms.is_finite() { utc_ms.round() as i64 } else { now_ms() };
                chrono::DateTime::from_timestamp_millis(ms).map(|dt| dt.date_naive())
            }
            Self::Date(date) => Some(date),
            _ => None,
        }
    }

    /// Resolves against the current wall-clock UTC time (used only when no simulation timestamp
    /// exists, such as `--capture-airport` or before the first flight snapshot arrives).
    pub fn day_of_year_now(self) -> f32 {
        self.day_of_year(now_ms() as f64)
    }

    /// Formats a 1-based day of the year (`1..=365`) as `"Mon DD"` (non-leap calendar).
    pub fn format_day(day: u16) -> String {
        let clamped = u32::from(day.clamp(1, 365));
        chrono::NaiveDate::from_yo_opt(2026, clamped)
            .map_or_else(|| format!("day {clamped}"), |d| d.format("%b %d").to_string())
    }

    pub fn label(self) -> String {
        match self {
            Self::Auto => "Auto (sim date)".to_owned(),
            Self::Spring => "Spring (May 01)".to_owned(),
            Self::Summer => "Summer (Jul 15)".to_owned(),
            Self::Autumn => "Autumn (Oct 12)".to_owned(),
            Self::Winter => "Winter (Jan 15)".to_owned(),
            Self::Day(d) => format!("Date ({})", Self::format_day(d)),
            Self::Date(date) => format!("Date ({})", date.format("%b %d %Y")),
        }
    }
}

/// High thin cloud the renderer draws as a sheet above the cumulus: its cover, 0 (none) to 1,
/// and its base over the station, metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cirrus {
    pub cover: f32,
    pub base_agl: f32,
}

/// How the renderer is drawing, for the performance readouts.
pub struct Render<'a> {
    pub scale: f32,
    /// What the scene renders at, and what it is shown at.
    pub size: (u32, u32),
    pub output: (u32, u32),
    /// Whether an upscaled frame is sharpened.
    pub sharpen: bool,
    /// Whether mirrors show what their reflected rays meet on screen.
    pub reflections: bool,
    /// Whether pass times are being taken, and their running averages, milliseconds, once any
    /// frame has come back.
    pub timing: bool,
    pub times: &'a [(&'static str, f64)],
}

/// Everything the overlay shows, gathered by the window each frame.
pub struct View<'a> {
    pub snapshot: &'a SimulationSnapshot,
    pub aircraft: &'a AircraftDefinition,
    pub airport: &'a Airport,
    pub status: &'a str,
    pub notice: Option<String>,
    /// Which streamed data is missing (m8-data-status.md), until the UI's notice shows it.
    pub data: Option<String>,
    pub device: &'a str,
    pub pad: Option<&'a Pad>,
    pub elevation_pending: usize,
    pub terrain_pending: usize,
    pub frame_seconds: f64,
    /// How loading a replacement aircraft model is going.
    pub model: ModelStatus,
    /// Why the built exterior is not drawn. An imported model replaces the empty one in its place.
    pub model_missing: Option<&'a str>,
    /// How the buildings are loading, with their attribution, or `None` when none are drawn.
    pub buildings: Option<String>,
    pub render: Render<'a>,
    /// The flight's failed ground solves, for the Ground section.
    pub ground: GroundRecord,
    /// What NAV and APR are doing, if there's a cockpit with radios to go by.
    pub courses: Option<[(Mode, String, Option<&'static str>); 2]>,
}

#[derive(Default)]
struct Painted {
    primitives: Vec<ClippedPrimitive>,
    textures: TexturesDelta,
    pixels_per_point: f32,
}

impl Drop for Painted {
    fn drop(&mut self) {
        // Texture changes laid out but never drawn are moot once the overlay is gone.
        self.textures.clear();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Draws whatever the overlay last laid out, after tone mapping.
pub struct DevPass {
    renderer: egui_wgpu::Renderer,
    painted: Arc<Mutex<Painted>>,
}

impl OverlayPass for DevPass {
    fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        (width, height): (u32, u32),
    ) {
        let (primitives, mut textures, pixels_per_point) = {
            let mut painted = lock(&self.painted);
            (
                std::mem::take(&mut painted.primitives),
                std::mem::take(&mut painted.textures),
                painted.pixels_per_point,
            )
        };
        for (id, deltas) in textures.set.drain() {
            for delta in &deltas {
                self.renderer.update_texture(&gpu.device, &gpu.queue, id, delta);
            }
        }
        if !primitives.is_empty() {
            let screen = ScreenDescriptor { size_in_pixels: [width, height], pixels_per_point };
            // Only paint callbacks return command buffers, and the overlay has none.
            let _ = self.renderer.update_buffers(&gpu.device, &gpu.queue, encoder, &primitives, &screen);
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("developer overlay"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime();
            self.renderer.render(&mut pass, &primitives, &screen);
        }
        for id in textures.free.drain() {
            self.renderer.free_texture(&id);
        }
    }
}

pub struct DevOverlay {
    pub open: bool,
    /// Sections forced open, all others closed, for captures. `None` leaves them to the user.
    pub sections: Option<&'static [&'static str]>,
    ctx: egui::Context,
    /// Window input, or `None` offscreen, where the overlay fills `screen` points.
    state: Option<egui_winit::State>,
    screen: egui::Vec2,
    painted: Arc<Mutex<Painted>>,
    weather: Weather,
    autopilot: AutopilotCommand,
    /// Simulation sequence when the overlay last sent an autopilot command.
    autopilot_sent: u64,
    /// Every airport in the table, and the one and runway chosen for the next restart.
    airports: Vec<Airport>,
    airport: String,
    runway: String,
    folder: String,
    replay_path: String,
    model_path: String,
    metar: Metar,
    recording: Option<(Receiver<Result<Recording, String>>, PathBuf)>,
    /// One CSV row per simulated frame, oldest first.
    history: VecDeque<String>,
    last_sequence: Option<u64>,
    message: String,
    /// How wet paved surfaces look: from the last METAR's rain, or set by hand.
    wetness: f32,
    /// How hard rain falls: from the last METAR, or set by hand.
    rain: f32,
    /// Live weather: the METAR fetched again on a timer and eased into.
    live: Live,
    /// How hard snow falls: from the last METAR, or set by hand.
    snow: f32,
    /// How much snow lies on the ground: from the last METAR, or set by hand.
    snow_cover: f32,
    /// Cirrus: from the last METAR's high layers, or set by hand.
    cirrus: Cirrus,
    /// Seasonal foliage override (`Auto` follows the simulation's UTC date).
    season: Season,
}

impl DevOverlay {
    /// The overlay for `window` and the pass that draws it, which goes to `Renderer::add_overlay`.
    pub fn new(
        window: &Window,
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        weather: Weather,
        start: (&str, &str),
    ) -> (Self, DevPass) {
        let ctx = egui::Context::default();
        let max_texture = gpu.device.limits().max_texture_dimension_2d as usize;
        let state = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            window,
            Some(window.scale_factor() as f32),
            None,
            Some(max_texture),
        );
        Self::with(ctx, Some(state), egui::Vec2::ZERO, gpu, format, weather, start)
    }

    /// An overlay with no window, filling a `width` by `height` capture.
    pub fn offscreen(
        (width, height): (u32, u32),
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        weather: Weather,
        start: (&str, &str),
    ) -> (Self, DevPass) {
        let screen = egui::vec2(width as f32, height as f32);
        let ctx = egui::Context::default();
        // A capture has no clock, so sections open and close at once.
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        Self::with(ctx, None, screen, gpu, format, weather, start)
    }

    fn with(
        ctx: egui::Context,
        state: Option<egui_winit::State>,
        screen: egui::Vec2,
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        weather: Weather,
        start: (&str, &str),
    ) -> (Self, DevPass) {
        let painted = Arc::new(Mutex::new(Painted::default()));
        let renderer = egui_wgpu::Renderer::new(&gpu.device, format, RendererOptions::default());
        let folder = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|home| PathBuf::from(home).join("Documents").join("VectorFS"))
            .unwrap_or_else(|| PathBuf::from("VectorFS"));
        let overlay = Self {
            open: false,
            sections: None,
            ctx,
            state,
            screen,
            painted: painted.clone(),
            weather,
            autopilot: AutopilotCommand::default(),
            autopilot_sent: 0,
            airports: vfs_world::airports::airports(),
            airport: start.0.to_owned(),
            runway: start.1.to_owned(),
            folder: folder.display().to_string(),
            replay_path: String::new(),
            model_path: String::new(),
            metar: Metar::default(),
            recording: None,
            history: VecDeque::with_capacity(HISTORY),
            last_sequence: None,
            message: String::new(),
            wetness: 0.0,
            rain: 0.0,
            snow: 0.0,
            snow_cover: 0.0,
            cirrus: Cirrus::default(),
            season: Season::Auto,
            live: Live::default(),
        };
        (overlay, DevPass { renderer, painted })
    }

    /// Passes a window event to the overlay while it is open. True if the overlay used it.
    pub fn on_window_event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        self.open && self.state.as_mut().is_some_and(|state| state.on_window_event(window, event).consumed)
    }

    /// Whether the pointer is over the overlay, so the camera should leave it alone.
    pub fn wants_pointer(&self) -> bool {
        self.open && self.ctx.egui_wants_pointer_input()
    }

    /// Shows `wetness` on the wet ground slider, as set from outside.
    pub fn set_wetness(&mut self, wetness: f32) {
        self.wetness = wetness;
    }

    /// Shows `rain` on the falling rain slider, as set from outside.
    pub fn set_rain(&mut self, rain: f32) {
        self.rain = rain;
    }

    /// Shows `snow` on the falling snow slider, as set from outside.
    pub fn set_snow(&mut self, snow: f32) {
        self.snow = snow;
    }

    /// Shows `cover` on the snow on the ground slider, as set from outside.
    pub fn set_snow_cover(&mut self, cover: f32) {
        self.snow_cover = cover;
    }

    /// Shows `season` on the season selector, as set from outside.
    pub fn set_season(&mut self, season: Season) {
        self.season = season;
    }

    /// Shows a message from the window, such as why a request failed.
    pub fn report(&mut self, message: String) {
        self.message = message;
    }

    /// Starts afresh after a new flight: its autopilot is off and its history is new. Live weather
    /// stops easing and fetches the new airport's report at once, and it replaces the weather at
    /// once, even at the same airport.
    pub fn restarted(&mut self) {
        self.autopilot = AutopilotCommand::default();
        self.autopilot_sent = 0;
        self.history.clear();
        self.last_sequence = None;
        self.live.ease = None;
        self.live.next_fetch = None;
        self.live.jump = true;
    }

    /// Keeps one telemetry row for every simulated frame, whether or not the overlay is open.
    pub fn record(&mut self, snapshot: &SimulationSnapshot) {
        if self.last_sequence == Some(snapshot.sequence) {
            return;
        }
        self.last_sequence = Some(snapshot.sequence);
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(csv_row(snapshot));
    }

    /// Lays the overlay out for this frame and returns what it asks for. Nothing is drawn while
    /// it is closed, but replies to earlier requests are still collected. `window` is `None`
    /// offscreen.
    pub fn run(&mut self, window: Option<&Window>, view: &View, mapping: &mut AxisMapping) -> Vec<Request> {
        let mut requests = Vec::new();
        self.collect(&view.airport.icao, &mut requests);
        self.keep_live(view.airport, Instant::now(), &mut requests);
        if view.snapshot.sequence > self.autopilot_sent + AUTOPILOT_SETTLE_TICKS {
            self.autopilot = view.snapshot.autopilot;
        }
        if !self.open {
            return requests;
        }
        let input = match (&mut self.state, window) {
            (Some(state), Some(window)) => state.take_egui_input(window),
            _ => egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.screen)),
                ..egui::RawInput::default()
            },
        };
        let ctx = self.ctx.clone();
        let output = ctx.run_ui(input, |ui| {
            egui::Panel::right("developer").default_size(PANEL_WIDTH).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.flight(ui, view);
                    self.ground(ui, view);
                    self.wind(ui, view);
                    self.start(ui, view, &mut requests);
                    self.weather(ui, view, &mut requests);
                    self.autopilot(ui, view, &mut requests);
                    controls(ui, self.section("Controls"), view, mapping);
                    self.recordings(ui, view, &mut requests);
                    self.aircraft_model(ui, view, &mut requests);
                    performance(ui, self.section("Performance"), &view.render, &mut requests);
                    engineering(ui, self.section("State vector"), view.snapshot);
                });
            });
        });
        if let (Some(state), Some(window)) = (&mut self.state, window) {
            state.handle_platform_output(window, output.platform_output);
        }
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let mut painted = lock(&self.painted);
        let mut textures = std::mem::take(&mut painted.textures);
        textures.append(output.textures_delta);
        *painted = Painted { primitives, textures, pixels_per_point: output.pixels_per_point };
        requests
    }

    /// The weather and its look as they stand.
    fn shown(&self) -> Shown {
        Shown {
            weather: self.weather,
            wetness: self.wetness,
            rain: self.rain,
            snow: self.snow,
            snow_cover: self.snow_cover,
            cirrus: self.cirrus,
        }
    }

    /// Sets the weather and its look, and asks the simulation and renderer for them.
    fn show(&mut self, shown: Shown, requests: &mut Vec<Request>) {
        self.weather = shown.weather;
        requests.push(Request::Sim(Command::Weather(self.weather)));
        self.wetness = shown.wetness;
        requests.push(Request::Wetness(self.wetness));
        self.rain = shown.rain;
        requests.push(Request::Rain(self.rain));
        self.snow = shown.snow;
        requests.push(Request::Snow(self.snow));
        self.snow_cover = shown.snow_cover;
        requests.push(Request::SnowCover(self.snow_cover));
        self.cirrus = shown.cirrus;
        requests.push(Request::Cirrus(self.cirrus));
    }

    /// Live weather: fetches the airport's METAR again when it is due, and steps any easing
    /// towards the newest report, once a second.
    fn keep_live(&mut self, airport: &Airport, now: Instant, requests: &mut Vec<Request>) {
        if self.live.fetch_due(now, self.metar.fetching()) {
            self.metar.fetch(airport, self.weather);
        }
        if let Some(shown) = self.live.step(now) {
            self.show(shown, requests);
        }
    }

    /// A collapsible section, open at first only for the flight readouts.
    fn section(&self, name: &'static str) -> egui::CollapsingHeader {
        let header = egui::CollapsingHeader::new(name).default_open(name == "Flight");
        match self.sections {
            Some(open) => header.open(Some(open.contains(&name))),
            None => header,
        }
    }

    /// Picks up the METAR fetched for `station`, the airport flown from, which replaces the
    /// weather at once, or a finished recording.
    fn collect(&mut self, station: &str, requests: &mut Vec<Request>) {
        let had_report = self.metar.raw(station).is_some();
        match self.metar.poll(station) {
            Some(Ok(observation)) => {
                let stale = if observation.stale { ", stale" } else { "" };
                let to = Shown {
                    weather: weather_from_metar(&observation),
                    wetness: wetness_from_metar(&observation.raw),
                    rain: rain_from_metar(&observation.raw),
                    snow: snow_from_metar(&observation.raw),
                    snow_cover: snow_cover_from_metar(&observation.raw),
                    cirrus: cirrus_from_metar(&observation),
                };
                if self.live.eases(had_report) {
                    // A newer report while live: ease into it, rather than jump.
                    self.message =
                        format!("Easing into the METAR observed {}{stale}", observation.observed_at);
                    self.live.ease = Some(Ease { from: self.shown(), to, start: Instant::now() });
                    self.live.last_step = None;
                } else {
                    self.message =
                        format!("Weather from the METAR observed {}{stale}", observation.observed_at);
                    self.show(to, requests);
                }
            }
            Some(Err(error)) => self.message = format!("METAR: {error}"),
            None => {}
        }
        if let Some((received, path)) = &self.recording {
            let saved = match received.try_recv() {
                Ok(result) => Some(result.and_then(|recording| {
                    let bytes = recording.to_bytes().map_err(|error| error.to_string())?;
                    write(path, &bytes)
                })),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("the simulation stopped".to_owned())),
            };
            if let Some(saved) = saved {
                self.message = match saved {
                    Ok(()) => format!("Saved {}", path.display()),
                    Err(error) => format!("Recording not saved: {error}"),
                };
                self.recording = None;
            }
        }
    }

    /// The Ground section, shown only while M7's ground installation flies.
    fn ground(&self, ui: &mut egui::Ui, view: &View) {
        let Some(lines) = ground_lines(view.snapshot, view.aircraft, &view.ground) else { return };
        self.section("Ground").show(ui, |ui| {
            for line in lines {
                ui.monospace(line);
            }
        });
    }

    /// The Wind section (m7-wind-admission.md, Section 3.4), shown only when `FlightModelFrame.wind`
    /// is `Some`.
    fn wind(&self, ui: &mut egui::Ui, view: &View) {
        let Some(lines) = wind_lines(view.snapshot) else { return };
        self.section("Wind").show(ui, |ui| {
            for line in lines {
                ui.monospace(line);
            }
        });
    }

    fn flight(&self, ui: &mut egui::Ui, view: &View) {
        let s = &view.snapshot.sensors;
        let c = &view.snapshot.controls;
        self.section("Flight").show(ui, |ui| {
            if !view.status.is_empty() {
                ui.label(view.status);
            }
            if let Some(notice) = &view.notice {
                ui.label(notice);
            }
            if let Some(data) = &view.data {
                ui.label(data);
            }
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
            if let Some(buildings) = &view.buildings {
                ui.label(buildings);
            }
            egui::Grid::new("flight").num_columns(2).striped(true).show(ui, |ui| {
                let mut row = |label: &str, value: String| {
                    ui.label(label);
                    ui.monospace(value);
                    ui.end_row();
                };
                row("Indicated airspeed", format!("{:.1} kt", s.ias / KNOT));
                row("True airspeed", format!("{:.1} kt", s.tas / KNOT));
                row("Ground speed", format!("{:.1} kt", s.ground_speed / KNOT));
                row("Indicated altitude", format!("{:.0} ft", s.altitude_indicated / FOOT));
                row("Height above terrain", format!("{:.0} ft", s.agl / FOOT));
                row("Vertical speed", format!("{:+.0} fpm", s.vertical_speed / FOOT * 60.0));
                row("Pitch, roll", format!("{:+.1}°, {:+.1}°", s.pitch / DEG, s.roll / DEG));
                row("Heading, track", format!("{:05.1}°, {:05.1}°", s.heading, s.track));
                row("Angle of attack, sideslip", format!("{:+.1}°, {:+.1}°", s.alpha / DEG, s.beta / DEG));
                row("Load factor", format!("{:.2} g", s.load_factor));
                row("Engine", format!("{:.0} rpm", s.rpm));
                if let Some(systems) = &view.snapshot.systems {
                    let (e, power) = (&systems.engine, &systems.electrical);
                    let state = if e.starter_engaged {
                        "cranking"
                    } else if e.combusting {
                        "running"
                    } else {
                        "stopped"
                    };
                    row(
                        "Engine state",
                        format!(
                            "{state}, {:?}, mixture {:.0}%",
                            systems.controls.engine.magnetos,
                            systems.controls.engine.mixture * 100.0
                        ),
                    );
                    row(
                        "Oil, EGT",
                        format!(
                            "{:.0} kPa {:.0} °C, {:.0} °C",
                            e.oil_pressure_pa / 1000.0,
                            e.oil_temperature_k - 273.15,
                            e.egt_k - 273.15
                        ),
                    );
                    row(
                        "Main bus",
                        format!(
                            "{:.1} V, battery {:+.1} A, alternator {}",
                            power.main_bus_v,
                            power.battery_current_a,
                            if power.alternator_online { "online" } else { "offline" }
                        ),
                    );
                    let tanks: Vec<String> = systems
                        .fuel
                        .tanks
                        .iter()
                        .map(|t| format!("{} {:.1} kg", t.id, t.quantity_kg))
                        .collect();
                    let starved = if systems.fuel.starved { ", starved" } else { "" };
                    row("Tanks", format!("{}{starved}", tanks.join(", ")));
                }
                row("Fuel", format!("{:.1} kg, {:.1} kg/h", s.fuel, s.fuel_flow * 3600.0));
                row("Throttle, flaps", format!("{:.0}%, {:.0}°", c.throttle * 100.0, c.flaps * 30.0));
                row(
                    "Trim, brakes",
                    format!("{:+.2}, {:.0}% {:.0}%", c.trim, c.brake_left * 100.0, c.brake_right * 100.0),
                );
                row("Stall warning", format!("{:.2}", s.stall));
                row("On the ground", if s.weight_on_wheels { "yes" } else { "no" }.to_owned());
                row("Position", format!("{:.5}°, {:.5}°", s.location.lat / DEG, s.location.lon / DEG));
                row("Terrain", format!("{:?}", s.terrain_quality));
                row(
                    "Tiles pending",
                    format!("{} elevation, {} terrain", view.elevation_pending, view.terrain_pending),
                );
                row("Simulation", format!("{:.1} s, step {}", s.time, view.snapshot.sequence));
                row("Frame", format!("{:.1} ms", view.frame_seconds * 1000.0));
            });
        });
    }

    fn start(&mut self, ui: &mut egui::Ui, view: &View, requests: &mut Vec<Request>) {
        self.section("Start").show(ui, |ui| {
            let before = self.airport.clone();
            ui.horizontal_wrapped(|ui| {
                ui.label("Airport");
                for airport in &self.airports {
                    ui.selectable_value(&mut self.airport, airport.icao.clone(), airport.icao.as_str());
                }
            });
            let Some(chosen) = self.airports.iter().find(|a| a.icao == self.airport) else { return };
            if self.airport != before {
                self.runway = chosen.runways.first().map(|r| r.id.clone()).unwrap_or_default();
            }
            ui.label(&chosen.name);
            ui.horizontal_wrapped(|ui| {
                ui.label("Runway");
                for runway in &chosen.runways {
                    ui.selectable_value(&mut self.runway, runway.id.clone(), runway.id.as_str());
                }
            });
            let label = if chosen.icao == view.airport.icao {
                "Restart three miles out"
            } else {
                "Fly there, three miles out"
            };
            if ui.button(label).clicked() {
                requests.push(Request::Restart {
                    airport: self.airport.clone(),
                    runway: self.runway.clone(),
                    weather: self.weather,
                });
            }
        });
    }

    fn weather(&mut self, ui: &mut egui::Ui, view: &View, requests: &mut Vec<Request>) {
        self.section("Weather").show(ui, |ui| {
            ui.horizontal(|ui| {
                let fetching = self.metar.fetching();
                if ui
                    .add_enabled(!fetching, egui::Button::new(format!("Fetch {} METAR", view.airport.icao)))
                    .clicked()
                {
                    self.metar.fetch(view.airport, self.weather);
                }
                if fetching {
                    ui.spinner();
                }
            });
            let live =
                egui::Checkbox::new(&mut self.live.on, "Keep live: fetch again every 10 min and ease in");
            if ui.add(live).changed() {
                self.live.next_fetch = None;
                self.live.ease = None;
            }
            if let Some(raw) = self.metar.raw(&view.airport.icao) {
                ui.monospace(raw);
            }
            let before = self.weather;
            let w = &mut self.weather;
            egui::Grid::new("weather").num_columns(2).show(ui, |ui| {
                value(ui, "Wind from", &mut w.wind_direction, 1.0, 0.0..=360.0, "°", 0);
                value(ui, "Wind speed", &mut w.wind_speed, KNOT, 0.0..=100.0, " kt", 0);
                value(ui, "Gusts", &mut w.gust, KNOT, 0.0..=150.0, " kt", 0);
                value(ui, "Turbulence", &mut w.turbulence, 0.01, 0.0..=1.0, "%", 0);
                value(ui, "Temperature offset", &mut w.temperature_delta, 1.0, -60.0..=60.0, " °C", 0);
                value(ui, "QNH", &mut w.qnh, 1.0, 800.0..=1100.0, " hPa", 0);
                value(ui, "Visibility", &mut w.visibility, 1000.0, 0.0..=200_000.0, " km", 1);
                value(ui, "Cloud base", &mut w.cloud_base, FOOT, 0.0..=20_000.0, " ft", 0);
                value(ui, "Cloud cover", &mut w.cloud_coverage, 0.01, 0.0..=1.0, "%", 0);
            });
            // A hand edit stops any easing into a newer report, which would overwrite it.
            if self.weather != before {
                self.live.ease = None;
                requests.push(Request::Sim(Command::Weather(self.weather)));
            }
            let slider = egui::Slider::new(&mut self.wetness, 0.0..=1.0).text("wet ground (look only)");
            if ui.add(slider).changed() {
                self.live.ease = None;
                requests.push(Request::Wetness(self.wetness));
            }
            let slider = egui::Slider::new(&mut self.rain, 0.0..=1.0).text("falling rain (look only)");
            if ui.add(slider).changed() {
                self.live.ease = None;
                requests.push(Request::Rain(self.rain));
            }
            let slider = egui::Slider::new(&mut self.snow, 0.0..=1.0).text("falling snow (look only)");
            if ui.add(slider).changed() {
                self.live.ease = None;
                requests.push(Request::Snow(self.snow));
            }
            let slider =
                egui::Slider::new(&mut self.snow_cover, 0.0..=1.0).text("snow on the ground (look only)");
            if ui.add(slider).changed() {
                self.live.ease = None;
                requests.push(Request::SnowCover(self.snow_cover));
            }
            let slider = egui::Slider::new(&mut self.cirrus.cover, 0.0..=1.0).text("cirrus (look only)");
            if ui.add(slider).changed() {
                self.live.ease = None;
                if self.cirrus.base_agl <= 0.0 {
                    self.cirrus.base_agl = 8_000.0;
                }
                requests.push(Request::Cirrus(self.cirrus));
            }
            let before_season = self.season;
            egui::ComboBox::from_label("season (look only)").selected_text(self.season.label()).show_ui(
                ui,
                |ui| {
                    ui.selectable_value(&mut self.season, Season::Auto, Season::Auto.label());
                    ui.selectable_value(&mut self.season, Season::Spring, Season::Spring.label());
                    ui.selectable_value(&mut self.season, Season::Summer, Season::Summer.label());
                    ui.selectable_value(&mut self.season, Season::Autumn, Season::Autumn.label());
                    ui.selectable_value(&mut self.season, Season::Winter, Season::Winter.label());
                    let date_day = match self.season {
                        Season::Day(d) => d,
                        Season::Date(date) => non_leap_day(date.month(), date.day()).unwrap_or(1),
                        other => {
                            (other.day_of_year(view.snapshot.sensors.utc).round() as u16 + 1).clamp(1, 365)
                        }
                    };
                    let custom = matches!(self.season, Season::Day(_) | Season::Date(_));
                    if ui.selectable_label(custom, "Custom date…").clicked() {
                        self.season = Season::Day(date_day);
                    }
                },
            );
            if let Season::Day(mut day) = self.season {
                let label = format!("day of year ({})", Season::format_day(day));
                let slider = egui::Slider::new(&mut day, 1..=365).text(label);
                if ui.add(slider).changed() {
                    self.season = Season::Day(day);
                }
            }
            if self.season != before_season {
                requests.push(Request::Season(self.season));
            }
        });
    }

    fn autopilot(&mut self, ui: &mut egui::Ui, view: &View, requests: &mut Vec<Request>) {
        self.section("Autopilot").show(ui, |ui| {
            let before = self.autopilot;
            let ap = &mut self.autopilot;
            ui.horizontal(|ui| {
                ui.checkbox(&mut ap.enabled, "Engaged");
                if ui.button("Hold what it is doing").clicked() {
                    let s = &view.snapshot.sensors;
                    ap.heading = s.heading.round().rem_euclid(360.0);
                    ap.altitude = s.altitude_indicated.clamp(-1000.0, 20_000.0);
                    ap.vertical_speed = 0.0;
                    ap.airspeed = s.ias.clamp(0.0, 200.0);
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut ap.heading_hold, "Heading");
                ui.checkbox(&mut ap.throttle_hold, "Airspeed");
            });
            ui.horizontal(|ui| {
                ui.selectable_value(&mut ap.vertical_mode, VerticalMode::Off, "Pitch off");
                ui.selectable_value(&mut ap.vertical_mode, VerticalMode::Altitude, "Altitude");
                ui.selectable_value(&mut ap.vertical_mode, VerticalMode::VerticalSpeed, "Vertical speed");
            });
            egui::Grid::new("autopilot").num_columns(2).show(ui, |ui| {
                value(ui, "Heading", &mut ap.heading, 1.0, 0.0..=359.0, "°", 0);
                value(ui, "Altitude", &mut ap.altitude, FOOT, -1000.0..=20_000.0, " ft", 0);
                value(ui, "Vertical speed", &mut ap.vertical_speed, FOOT / 60.0, -30.0..=30.0, " fpm", 0);
                value(ui, "Airspeed", &mut ap.airspeed, KNOT, 0.0..=200.0, " kt", 0);
            });
            for (mode, says, help) in view.courses.iter().flatten() {
                ui.horizontal(|ui| {
                    let mut button = ui.button(if *mode == Mode::Nav { "NAV" } else { "APR" });
                    if let Some(help) = help {
                        button = button.on_hover_text(*help);
                    }
                    if button.clicked() {
                        requests.push(Request::Course(*mode));
                    }
                    ui.label(says);
                });
            }
            if self.autopilot != before {
                self.autopilot_sent = view.snapshot.sequence;
                requests.push(Request::Autopilot(before, self.autopilot));
            }
        });
    }

    fn recordings(&mut self, ui: &mut egui::Ui, view: &View, requests: &mut Vec<Request>) {
        self.section("Recording").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Folder");
                ui.text_edit_singleline(&mut self.folder);
            });
            ui.horizontal(|ui| {
                let saving = self.recording.is_some();
                if ui.add_enabled(!saving, egui::Button::new("Save recording")).clicked() {
                    let (reply, received) = channel();
                    let path =
                        PathBuf::from(&self.folder).join(format!("vectorfs-{}.recording.json", now_ms()));
                    self.recording = Some((received, path));
                    requests.push(Request::Sim(Command::Record(reply)));
                }
                if ui.button(format!("Export CSV ({} rows)", self.history.len())).clicked() {
                    let path =
                        PathBuf::from(&self.folder).join(format!("vectorfs-telemetry-{}.csv", now_ms()));
                    let mut csv = String::from(CSV_HEADER);
                    for row in &self.history {
                        csv.push('\n');
                        csv.push_str(row);
                    }
                    self.message = match write(&path, csv.as_bytes()) {
                        Ok(()) => format!("Saved {}", path.display()),
                        Err(error) => format!("CSV not saved: {error}"),
                    };
                }
            });
            ui.horizontal(|ui| {
                ui.label("Replay");
                ui.text_edit_singleline(&mut self.replay_path);
                if ui.button("Play").clicked() {
                    match std::fs::read(self.replay_path.trim()).map_err(|error| error.to_string()).and_then(
                        |bytes| Recording::from_bytes(&bytes, view.aircraft).map_err(|e| e.to_string()),
                    ) {
                        Ok(recording) => requests.push(Request::Sim(Command::Replay(Box::new(recording)))),
                        Err(error) => self.message = format!("Replay not loaded: {error}"),
                    }
                }
            });
        });
    }

    fn aircraft_model(&mut self, ui: &mut egui::Ui, view: &View, requests: &mut Vec<Request>) {
        self.section("Aircraft model").show(ui, |ui| {
            let status = &view.model;
            let loading = matches!(status, ModelStatus::Loading(_));
            ui.horizontal(|ui| {
                ui.label("GLB file");
                ui.text_edit_singleline(&mut self.model_path);
                let path = self.model_path.trim();
                if ui.add_enabled(!loading && !path.is_empty(), egui::Button::new("Load")).clicked() {
                    requests.push(Request::LoadModel(PathBuf::from(path)));
                }
                if loading {
                    ui.spinner();
                }
            });
            match status {
                ModelStatus::Idle => {
                    if let Some(reason) = view.model_missing {
                        ui.label(format!("No model is drawn: {reason}."));
                    }
                }
                ModelStatus::Loading(_) => {}
                ModelStatus::Ready { name, triangles, missing_joints } => {
                    ui.label(format!("{name}, {triangles} triangles"));
                    if !missing_joints.is_empty() {
                        let names: Vec<_> = missing_joints.iter().map(|joint| format!("{joint:?}")).collect();
                        ui.label(format!("Not animated: {}", names.join(", ")));
                    }
                }
                ModelStatus::Failed(error) => {
                    ui.label(format!("Not loaded: {error}"));
                }
            }
        });
    }
}

/// The render scale, and the GPU time of each pass when it is being taken.
fn performance(
    ui: &mut egui::Ui,
    header: egui::CollapsingHeader,
    render: &Render,
    requests: &mut Vec<Request>,
) {
    header.show(ui, |ui| {
        let mut scale = render.scale;
        let slider = egui::Slider::new(&mut scale, vfs_render::MIN_RENDER_SCALE..=1.0)
            .step_by(0.05)
            .text("render scale");
        if ui.add(slider).changed() {
            requests.push(Request::RenderScale(scale));
        }
        let ((width, height), (out_width, out_height)) = (render.size, render.output);
        if render.size == render.output {
            ui.label(format!("Rendering at {width} by {height}"));
        } else {
            ui.label(format!("Rendering at {width} by {height}, upscaled to {out_width} by {out_height}"));
        }
        let mut sharpen = render.sharpen;
        if ui.checkbox(&mut sharpen, "Sharpen the upscaled frame").changed() {
            requests.push(Request::Sharpen(sharpen));
        }
        let mut reflections = render.reflections;
        if ui.checkbox(&mut reflections, "Reflections of what is on screen").changed() {
            requests.push(Request::Reflections(reflections));
        }
        let mut timing = render.timing;
        if ui.checkbox(&mut timing, "GPU time per pass").changed() {
            requests.push(Request::GpuTiming(timing));
        }
        if !render.timing {
            return;
        }
        if render.times.is_empty() {
            ui.label("Waiting for the first timed frame");
            return;
        }
        egui::Grid::new("pass times").num_columns(2).striped(true).show(ui, |ui| {
            for (name, ms) in render.times {
                ui.label(*name);
                ui.label(format!("{ms:.2} ms"));
                ui.end_row();
            }
            ui.label("All passes");
            ui.label(format!("{:.2} ms", render.times.iter().map(|(_, ms)| ms).sum::<f64>()));
            ui.end_row();
        });
    });
}

/// A row of the grid showing a stored value in display units: `scale` stored units per display
/// unit. `stored` keeps to `limits`, in stored units, whatever is typed.
fn value(
    ui: &mut egui::Ui,
    label: &str,
    stored: &mut f64,
    scale: f64,
    limits: RangeInclusive<f64>,
    unit: &str,
    decimals: usize,
) {
    ui.label(label);
    let mut shown = *stored / scale;
    let range = limits.start() / scale..=limits.end() / scale;
    let edited = ui.add(egui::DragValue::new(&mut shown).range(range).suffix(unit).fixed_decimals(decimals));
    if edited.changed() {
        *stored = (shown * scale).clamp(*limits.start(), *limits.end());
    }
    ui.end_row();
}

fn controls(ui: &mut egui::Ui, header: egui::CollapsingHeader, view: &View, mapping: &mut AxisMapping) {
    header.show(ui, |ui| {
        ui.label(format!("Using {}", view.device));
        egui::Grid::new("axes").num_columns(2).show(ui, |ui| {
            for (label, axis) in [
                ("Roll axis", &mut mapping.roll),
                ("Pitch axis", &mut mapping.pitch),
                ("Yaw axis", &mut mapping.yaw),
                ("Throttle axis", &mut mapping.throttle),
            ] {
                ui.label(label);
                ui.add(egui::DragValue::new(axis).range(0..=5));
                ui.end_row();
            }
            value(ui, "Dead zone", &mut mapping.deadzone, 0.01, 0.0..=0.5, "%", 0);
            value(ui, "Response curve", &mut mapping.curve, 1.0, 1.0..=3.0, "", 2);
        });
        ui.checkbox(&mut mapping.absolute_throttle, "Throttle axis sets the throttle directly");
        if let Some(pad) = view.pad {
            ui.label(&pad.name);
            for (index, axis) in pad.axes.iter().enumerate() {
                ui.add(
                    egui::ProgressBar::new((*axis as f32 + 1.0) / 2.0)
                        .text(format!("Axis {index}: {axis:+.2}")),
                );
            }
        }
    });
}

/// The Ground section's lines (m7-adapter-step6.md, E), or `None` when `aircraft` isn't M7's
/// ground installation and the section isn't shown. Each wheel's contact from the snapshot's
/// frame, then the ground memory the tick accepted, then `record`'s last failed solve and the
/// failed ticks. Everything is read, nothing computed.
pub fn ground_lines(
    snapshot: &SimulationSnapshot,
    aircraft: &AircraftDefinition,
    record: &GroundRecord,
) -> Option<Vec<String>> {
    if model_label(aircraft).is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    match snapshot.flight_model.as_ref().and_then(|frame| frame.ground.as_ref()) {
        Some(frame) => {
            for wheel in &frame.wheels {
                let contact = if wheel.contact { "contact" } else { "clear" };
                let material = match wheel.material {
                    Some(material) if wheel.material_inferred => format!("{material:?} (inferred)"),
                    Some(material) => format!("{material:?} (explicit)"),
                    None => "no material".to_owned(),
                };
                lines.push(format!(
                    "{}: {contact}, {material}, load {:.0} N, slip ratio {:+.3}, lateral slip {:+.2} m/s, \
                     brake {:?}, steering {:+.1}°",
                    wheel.gear_id,
                    wheel.normal_load_n,
                    wheel.longitudinal_slip_ratio,
                    wheel.lateral_slip_speed_mps,
                    wheel.brake_mode,
                    wheel.steering_angle_rad / DEG,
                ));
            }
        }
        None => lines.push("No ground frame".to_owned()),
    }
    match snapshot.state.flight_model.as_ref().and_then(|memory| memory.ground.as_ref()) {
        Some(memory) => {
            for wheel in &memory.wheels {
                let tire = if wheel.tire_sticking { "stuck" } else { "slipping" };
                let brake = if wheel.brake_holding { "holding" } else { "not holding" };
                lines.push(format!("{}: tire {tire}, brake {brake}", wheel.gear_id));
            }
            if let Some(steering) = &memory.steering {
                lines.push(format!(
                    "{}: linkage {:+.2}°, caster {:+.2}°, caster rate {:+.1}°/s",
                    steering.gear_id,
                    steering.linkage_angle_rad / DEG,
                    steering.caster_angle_rad / DEG,
                    steering.caster_rate_rad_s / DEG,
                ));
            }
            lines.push(match memory.roughness_chart {
                Some([lat, lon]) => format!("Roughness chart at {:.6}°, {:.6}°", lat / DEG, lon / DEG),
                None => "No roughness chart".to_owned(),
            });
        }
        None => lines.push("No ground memory".to_owned()),
    }
    lines.push(match record.last {
        Some((tick, substep, reason)) => {
            format!("Last failed ground solve: tick {tick}, substep {substep}: {reason}")
        }
        None => "No failed ground solve".to_owned(),
    });
    lines.push(format!("Failed ticks: {}", record.failed_ticks));
    Some(lines)
}

/// The Wind section's lines (m7-wind-admission.md, Section 3.4), or `None` when
/// `FlightModelFrame.wind` is absent. Strictly formats the five fields `WindDisturbanceFrame`
/// carries — nothing computed in `vfs-app`.
pub fn wind_lines(snapshot: &SimulationSnapshot) -> Option<Vec<String>> {
    let wind = snapshot.flight_model.as_ref()?.wind?;
    let [ug, vg, wg] = wind.linear_gust_body_mps;
    let [pg, qg, rg] = wind.rotary_gust_body_rad_s;
    Some(vec![
        format!("Linear gust (body): u {ug:+.2}, v {vg:+.2}, w {wg:+.2} m/s"),
        format!("Rotary gust (body): p {pg:+.4}, q {qg:+.4}, r {rg:+.4} rad/s"),
        format!("Ridge updraft: {:+.2} m/s", wind.ridge_updraft_mps),
        format!("Thermal updraft: {:+.2} m/s", wind.thermal_updraft_mps),
        format!("Noise counter: {}", wind.noise_counter),
    ])
}

fn engineering(ui: &mut egui::Ui, header: egui::CollapsingHeader, snapshot: &SimulationSnapshot) {
    header.show(ui, |ui| {
        ui.monospace(format!("{:#?}", snapshot.state));
    });
}

/// How hard a METAR reports rain or drizzle.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Intensity {
    Light,
    Moderate,
    Heavy,
}

/// One report of precipitation in a METAR's present weather.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Report {
    intensity: Intensity,
    /// It has just stopped (`RE`).
    recent: bool,
    /// Rain (`RA`).
    rain: bool,
    /// Drizzle (`DZ`).
    drizzle: bool,
    /// Snow (`SN`).
    snow: bool,
    /// Snow grains (`SG`).
    grains: bool,
}

/// The precipitation a METAR reports at the station, falling or just stopped (`RE`).
/// Precipitation in the vicinity (`VC`) doesn't count, nor anything after the observation itself:
/// remarks (`RMK`) or a trend (`TEMPO`, `BECMG`, `NOSIG`), which forecasts rather than reports.
fn reports(raw: &str) -> Vec<Report> {
    const DESCRIPTORS: [&str; 8] = ["MI", "PR", "BC", "DR", "BL", "SH", "TS", "FZ"];
    const PHENOMENA: [&str; 22] = [
        "DZ", "RA", "SN", "SG", "IC", "PL", "GR", "GS", "UP", "BR", "FG", "FU", "VA", "DU", "SA", "HZ", "PY",
        "PO", "SQ", "FC", "SS", "DS",
    ];
    let mut reports = Vec::new();
    for token in observed(raw).split_whitespace() {
        let (recent, rest) = token.strip_prefix("RE").map_or((false, token), |rest| (true, rest));
        let (intensity, rest) = match rest.as_bytes().first() {
            Some(b'+') => (Intensity::Heavy, &rest[1..]),
            Some(b'-') => (Intensity::Light, &rest[1..]),
            _ => (Intensity::Moderate, rest),
        };
        if rest.starts_with("VC") {
            continue;
        }
        let rest = DESCRIPTORS.iter().find_map(|d| rest.strip_prefix(d)).unwrap_or(rest);
        if rest.is_empty() || rest.len() % 2 != 0 || !rest.is_ascii() {
            continue;
        }
        let codes: Vec<&str> = (0..rest.len()).step_by(2).map(|i| &rest[i..i + 2]).collect();
        if !codes.iter().all(|code| PHENOMENA.contains(code)) {
            continue;
        }
        let report = Report {
            intensity,
            recent,
            rain: codes.contains(&"RA"),
            drizzle: codes.contains(&"DZ"),
            snow: codes.contains(&"SN"),
            grains: codes.contains(&"SG"),
        };
        if report.rain || report.drizzle || report.snow || report.grains {
            reports.push(report);
        }
    }
    reports
}

/// How hard a report's precipitation falls, by its intensity: 0.35 light, 0.7 moderate, 1 heavy.
fn falling(report: &Report) -> f32 {
    match report.intensity {
        Intensity::Light => 0.35,
        Intensity::Moderate => 0.7,
        Intensity::Heavy => 1.0,
    }
}

/// The weather a METAR shows: its simulation weather, with the cloud layer the renderer draws, one
/// of the report's layers ([`shown_cloud`]). The simulation's own mapping takes the most cover of
/// any layer at the lowest base of any, capped at 3 000 m, so `FEW005 OVC100` drew as an overcast
/// at 500 ft. The flight only checks the cloud fields' ranges, so this changes only what is seen;
/// a base past the range's 20 000 m (a three-digit height, `FEW700`) stands at its top.
pub fn weather_from_metar(observation: &MetarObservation) -> Weather {
    const HIGHEST_BASE_M: f64 = 20_000.0;
    let mut weather = observation.weather;
    match shown_cloud(&observation.cloud_layers) {
        Some((coverage, base_agl)) => {
            weather.cloud_coverage = coverage;
            weather.cloud_base = base_agl.min(HIGHEST_BASE_M);
        }
        // Only high cloud: no cumulus. The simulation's mapping would put it at its 3 000 m cap.
        None if !observation.cloud_layers.is_empty() => weather.cloud_coverage = 0.0,
        None => (),
    }
    weather
}

/// Cloud based this high over the station or higher is high cloud, drawn as cirrus
/// ([`cirrus_from_metar`]) rather than as the cumulus layer: 6 000 m, about 20 000 ft, where
/// the high clouds' range begins at mid-latitudes.
pub const HIGH_CLOUD_AGL_M: f64 = 6_000.0;

/// A report's cirrus: its most covered high layer, the lowest of those; none without one.
pub fn cirrus_from_metar(observation: &MetarObservation) -> Cirrus {
    observation
        .cloud_layers
        .iter()
        .filter(|l| l.base_agl >= HIGH_CLOUD_AGL_M)
        .max_by(|a, b| a.coverage.total_cmp(&b.coverage).then(b.base_agl.total_cmp(&a.base_agl)))
        .map_or(Cirrus::default(), |l| Cirrus { cover: l.coverage as f32, base_agl: l.base_agl as f32 })
}

/// The one cloud layer drawn for a report's `layers`, as its cover and its base over the station:
/// the ceiling, the lowest broken or overcast layer (or vertical visibility), covered as fully as
/// any layer from it up, since cover adds up with height; with no ceiling, the most covered layer,
/// the lowest of those. `None` with no layers. Layers under a ceiling, and any between, are left
/// out: the renderer draws one.
pub fn shown_cloud(layers: &[CloudLayer]) -> Option<(f64, f64)> {
    const BROKEN: f64 = 0.75;
    // High cloud is cirrus, drawn apart.
    let layers: Vec<&CloudLayer> = layers.iter().filter(|l| l.base_agl < HIGH_CLOUD_AGL_M).collect();
    if let Some(ceiling) =
        layers.iter().filter(|l| l.coverage >= BROKEN).min_by(|a, b| a.base_agl.total_cmp(&b.base_agl))
    {
        let cover = layers
            .iter()
            .filter(|l| l.base_agl >= ceiling.base_agl)
            .map(|l| l.coverage)
            .fold(ceiling.coverage, f64::max);
        return Some((cover, ceiling.base_agl));
    }
    layers
        .iter()
        .max_by(|a, b| a.coverage.total_cmp(&b.coverage).then(b.base_agl.total_cmp(&a.base_agl)))
        .map(|l| (l.coverage, l.base_agl))
}

/// How wet a METAR says surfaces out in the weather are, 0 to 1: rain or drizzle falling at the station, wetter
/// the heavier (0.6 light, 0.85 moderate, 1 heavy), or 0.5 for rain that has just stopped (`RE`).
/// Snow, ice pellets and hail count as dry, since their look isn't drawn.
pub fn wetness_from_metar(raw: &str) -> f32 {
    reports(raw).iter().filter(|report| report.rain || report.drizzle).fold(0.0, |wet: f32, report| {
        let this = match (report.recent, report.intensity) {
            (true, _) => 0.5,
            (false, Intensity::Light) => 0.6,
            (false, Intensity::Moderate) => 0.85,
            (false, Intensity::Heavy) => 1.0,
        };
        wet.max(this)
    })
}

/// How hard rain falls at the station by its METAR, 0 to 1 (`Renderer::set_rain`): 0.35 light,
/// 0.7 moderate, 1 heavy, half that for drizzle alone, whose drops are finer. Rain that has just
/// stopped (`RE`) has stopped falling. Snow, ice pellets and hail don't fall as rain.
pub fn rain_from_metar(raw: &str) -> f32 {
    let falling_now = reports(raw).into_iter().filter(|report| !report.recent);
    falling_now.filter(|report| report.rain || report.drizzle).fold(0.0, |rain: f32, report| {
        let this = falling(&report);
        rain.max(if report.rain { this } else { 0.5 * this })
    })
}

/// How hard snow falls at the station by its METAR, 0 to 1 (`Renderer::set_snow`): 0.35 light,
/// 0.7 moderate, 1 heavy, half that for snow grains alone, which are fine. Rain and snow mixed
/// (`RASN`) fall as both. Snow that has just stopped (`RE`) has stopped falling; ice pellets and
/// hail aren't drawn.
pub fn snow_from_metar(raw: &str) -> f32 {
    let falling_now = reports(raw).into_iter().filter(|report| !report.recent);
    falling_now.filter(|report| report.snow || report.grains).fold(0.0, |snow: f32, report| {
        let this = falling(&report);
        snow.max(if report.snow { this } else { 0.5 * this })
    })
}

/// How much snow a METAR says lies on the ground, 0 to 1 (`Renderer::set_snow_cover`): all the
/// open ground under snow falling (`SN`, `+SN`), 0.7 under light snow, 0.5 under snow grains
/// alone and 0.8 just after snow (`RESN`); all of it with a snow depth of an inch or more (the
/// US remark `4/sss`, in inches), falling or not. At 1 or 2 degrees it is half that, wet snow
/// lying thin, and over 2 degrees none lies. A report says nothing of snow lying from days
/// before: without any, none is shown. Estimates.
pub fn snow_cover_from_metar(raw: &str) -> f32 {
    let falling =
        reports(raw).iter().filter(|report| report.snow || report.grains).fold(0.0, |cover: f32, report| {
            let this = match (report.recent, report.snow, report.intensity) {
                (true, _, _) => 0.8,
                (false, false, _) => 0.5,
                (false, true, Intensity::Light) => 0.7,
                (false, true, Intensity::Moderate | Intensity::Heavy) => 1.0,
            };
            cover.max(this)
        });
    let deep = raw
        .split_whitespace()
        .skip_while(|token| *token != "RMK")
        .filter_map(|token| token.strip_prefix("4/"))
        .any(|inches| inches.len() == 3 && inches.parse::<u32>().is_ok_and(|inches| inches >= 1));
    let cover = if deep { 1.0 } else { falling };
    match reported_temperature(raw) {
        Some(celsius) if celsius > 2 => 0.0,
        Some(celsius) if celsius > 0 => 0.5 * cover,
        _ => cover,
    }
}

/// The temperature a METAR reports, whole degrees Celsius (`M05/M07` is -5): the first
/// temperature and dewpoint group before any remarks or trend.
fn reported_temperature(raw: &str) -> Option<i32> {
    observed(raw).split_whitespace().find_map(|token| {
        let (temperature, dewpoint) = token.split_once('/')?;
        let degrees = |text: &str| -> Option<i32> {
            let (sign, digits) = text.strip_prefix('M').map_or((1, text), |rest| (-1, rest));
            (digits.len() == 2 && digits.bytes().all(|b| b.is_ascii_digit()))
                .then(|| sign * digits.parse::<i32>().unwrap_or(0))
        };
        (dewpoint == "//" || degrees(dewpoint).is_some()).then_some(())?;
        degrees(temperature)
    })
}

fn csv_row(snapshot: &SimulationSnapshot) -> String {
    let s = &snapshot.sensors;
    let utc = chrono::DateTime::from_timestamp_millis(s.utc as i64)
        .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_default();
    format!(
        "{},{utc},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        s.time,
        s.location.lat / DEG,
        s.location.lon / DEG,
        s.msl,
        s.agl,
        s.ias,
        s.tas,
        s.ground_speed,
        s.vertical_speed,
        s.roll,
        s.pitch,
        s.heading,
        s.alpha,
        s.rpm,
        s.fuel,
        s.fuel_flow,
    )
}

fn write(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    std::fs::write(path, bytes).map_err(|error| error.to_string())
}

type MetarReply = Result<MetarObservation, String>;

/// How often live weather fetches the METAR again: the client caches a report five minutes, and
/// stations report hourly, more often when the weather changes fast.
const LIVE_REFRESH: Duration = Duration::from_secs(600);
/// How long the weather takes to ease into a newer report, and how often the easing weather is
/// sent on its way.
const LIVE_EASE: Duration = Duration::from_secs(120);
const LIVE_STEP: Duration = Duration::from_secs(1);

/// The weather and how it looks: what a METAR sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shown {
    pub(crate) weather: Weather,
    pub(crate) wetness: f32,
    pub(crate) rain: f32,
    pub(crate) snow: f32,
    pub(crate) snow_cover: f32,
    pub(crate) cirrus: Cirrus,
}

/// Easing from one report's weather to a newer one's, from `start`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ease {
    pub(crate) from: Shown,
    pub(crate) to: Shown,
    pub(crate) start: Instant,
}

/// Live weather's state: whether it is on, when the METAR is fetched next, and the easing under
/// way; and whether the next report replaces the weather at once, as the first after a restart
/// does.
#[derive(Default)]
pub(crate) struct Live {
    pub(crate) on: bool,
    pub(crate) next_fetch: Option<Instant>,
    pub(crate) ease: Option<Ease>,
    pub(crate) last_step: Option<Instant>,
    pub(crate) jump: bool,
}

impl Live {
    /// Whether a report just in eases in, rather than replacing the weather at once: it does when
    /// live and replacing an earlier report, unless it is the first since a restart.
    pub(crate) fn eases(&mut self, had_report: bool) -> bool {
        let jump = std::mem::take(&mut self.jump);
        self.on && had_report && !jump
    }

    /// Whether the METAR should be fetched again now, with none already on its way; if so, the
    /// next fetch is due a refresh from now.
    pub(crate) fn fetch_due(&mut self, now: Instant, fetching: bool) -> bool {
        let due = self.on && !fetching && self.next_fetch.is_none_or(|due| now >= due);
        if due {
            self.next_fetch = Some(now + LIVE_REFRESH);
        }
        due
    }

    /// The easing weather to send now, at most once a step and always at its end, which ends it.
    pub(crate) fn step(&mut self, now: Instant) -> Option<Shown> {
        let ease = self.ease?;
        let t = now.saturating_duration_since(ease.start).as_secs_f64() / LIVE_EASE.as_secs_f64();
        let due = self.last_step.is_none_or(|last| now.saturating_duration_since(last) >= LIVE_STEP);
        if t < 1.0 && !due {
            return None;
        }
        self.last_step = Some(now);
        if t >= 1.0 {
            self.ease = None;
        }
        Some(ease_shown(&ease.from, &ease.to, t))
    }
}

/// The weather `t` of the way from `from` to `to`, 0 to 1, eased in and out. The wind turns the
/// shorter way round.
fn ease_shown(from: &Shown, to: &Shown, t: f64) -> Shown {
    let t = t.clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let mix = |a: f64, b: f64| a + (b - a) * t;
    let blend = |a: f32, b: f32| a + (b - a) * t as f32;
    let (a, b) = (&from.weather, &to.weather);
    let turn = (b.wind_direction - a.wind_direction + 540.0).rem_euclid(360.0) - 180.0;
    Shown {
        weather: Weather {
            wind_direction: (a.wind_direction + turn * t).rem_euclid(360.0),
            wind_speed: mix(a.wind_speed, b.wind_speed),
            gust: mix(a.gust, b.gust),
            turbulence: mix(a.turbulence, b.turbulence),
            temperature_delta: mix(a.temperature_delta, b.temperature_delta),
            qnh: mix(a.qnh, b.qnh),
            visibility: mix(a.visibility, b.visibility),
            cloud_base: mix(a.cloud_base, b.cloud_base),
            cloud_coverage: mix(a.cloud_coverage, b.cloud_coverage),
        },
        wetness: blend(from.wetness, to.wetness),
        rain: blend(from.rain, to.rain),
        snow: blend(from.snow, to.snow),
        snow_cover: blend(from.snow_cover, to.snow_cover),
        // Cirrus coming or going fades at the height it has; the ends are the reports' own.
        cirrus: Cirrus {
            cover: blend(from.cirrus.cover, to.cirrus.cover),
            base_agl: match (from.cirrus.cover > 0.0, to.cirrus.cover > 0.0) {
                _ if t <= 0.0 => from.cirrus.base_agl,
                _ if t >= 1.0 => to.cirrus.base_agl,
                (true, true) => blend(from.cirrus.base_agl, to.cirrus.base_agl),
                (false, _) => to.cirrus.base_agl,
                (true, false) => from.cirrus.base_agl,
            },
        },
    }
}

/// A METAR on its way and the last one received, each with the station it was fetched for.
#[derive(Default)]
pub(crate) struct Metar {
    pending: Option<(String, Receiver<MetarReply>)>,
    raw: Option<(String, String)>,
}

impl Metar {
    pub(crate) fn fetching(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn fetch(&mut self, airport: &Airport, base: Weather) {
        self.pending = Some((airport.icao.clone(), fetch_metar(airport, base)));
    }

    /// The reply for `station` once it arrives. A fetch for any other station is dropped, so a
    /// report asked for before the flight moved never sets the weather at the new airport.
    pub(crate) fn poll(&mut self, station: &str) -> Option<MetarReply> {
        let (asked, received) = self.pending.as_ref()?;
        if asked != station {
            self.pending = None;
            return None;
        }
        let reply = match received.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                return None;
            }
        };
        self.pending = None;
        if let Ok(observation) = &reply {
            self.raw = Some((station.to_owned(), observation.raw.clone()));
        }
        Some(reply)
    }

    /// The last report received for `station`.
    pub(crate) fn raw(&self, station: &str) -> Option<&str> {
        self.raw.as_ref().filter(|(asked, _)| asked == station).map(|(_, raw)| raw.as_str())
    }
}

/// Fetches the airport's METAR, or the nearest there is, on its own thread, so the window never waits on the network.
fn fetch_metar(airport: &Airport, base: Weather) -> Receiver<MetarReply> {
    let (reply, received) = channel();
    let airport = airport.clone();
    let folder = crate::locations::get()
        .cache
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join("vectorfs"))
        .join(vfs_world::metar::CACHE_DIR);
    std::thread::spawn(move || {
        let now = now_ms();
        let stations = stations::stations(&airport);
        let result = MetarCache::new(folder).map_err(|error| error.to_string()).and_then(|mut cache| {
            stations::observe(&stations, airport.elevation, base, now, |station| cache.lookup(station, now))
        });
        let _ = reply.send(result);
    });
    received
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_core::types::EnvironmentSnapshot;
    use vfs_sim::engine::SimulationEngine;
    use vfs_sim::terrain::AnalyticTerrain;
    use vfs_sim::trim::InitialCondition;

    #[test]
    fn a_report_shows_its_ceiling_not_its_lowest_scud() {
        let ft = |hundreds: f64| hundreds * 100.0 * 0.3048;
        let shown = |clouds: &str| {
            let raw = format!("KJAC 211853Z 19010KT 10SM {clouds} 05/03 A2992");
            let observation =
                vfs_world::metar::parse_metar(&raw, Weather::default(), 1_795_283_600_000, 1964.0).unwrap();
            (shown_cloud(&observation.cloud_layers), weather_from_metar(&observation), observation.weather)
        };
        // A few low scraps under an overcast at 10 000 ft: the overcast, where the simulation's
        // mapping put an overcast at 500 ft.
        let (cloud, look, sim) = shown("FEW005 OVC100");
        assert_eq!(cloud, Some((1.0, ft(100.0))));
        assert_eq!((sim.cloud_coverage, sim.cloud_base), (1.0, ft(5.0)));
        assert_eq!((look.cloud_coverage, look.cloud_base), (1.0, ft(100.0)));
        // Everything else is the simulation's weather.
        assert_eq!(Weather { cloud_coverage: sim.cloud_coverage, cloud_base: sim.cloud_base, ..look }, sim);
        // A broken ceiling with an overcast over it: the ceiling, covered as the sky above it is.
        assert_eq!(shown("BKN008 OVC015").0, Some((1.0, ft(8.0))));
        // Scattered under a broken ceiling: the ceiling.
        assert_eq!(shown("SCT020 BKN050").0, Some((0.75, ft(50.0))));
        // No ceiling: the most covered, the lowest of those.
        assert_eq!(shown("FEW030 SCT050").0, Some((0.45, ft(50.0))));
        assert_eq!(shown("SCT030 SCT050").0, Some((0.45, ft(30.0))));
        // High cloud stands where it is reported, not at the simulation's 3 000 m cap.
        assert_eq!(shown("BKN120").0, Some((0.75, ft(120.0))));
        // Vertical visibility is a ceiling.
        assert_eq!(shown("VV002").0, Some((1.0, ft(2.0))));
        // A clear report shows clear.
        let (cloud, look, _) = shown("SKC");
        assert_eq!((cloud, look.cloud_coverage), (None, 0.0));
        // High cloud, based 6 000 m over the station or higher, is cirrus, not cumulus: the
        // most covered high layer, the lowest of those. The flight takes the weather.
        let cirrus = |clouds: &str| {
            let raw = format!("KJAC 211853Z 19010KT 10SM {clouds} 05/03 A2992");
            let observation =
                vfs_world::metar::parse_metar(&raw, Weather::default(), 1_795_283_600_000, 1964.0).unwrap();
            cirrus_from_metar(&observation)
        };
        let (cloud, look, _) = shown("BKN700");
        assert_eq!((cloud, look.cloud_coverage), (None, 0.0));
        assert!(vfs_sim::validation::checked_weather(&look).is_ok());
        assert_eq!(cirrus("BKN700").cover, 0.75);
        assert_eq!(shown("SCT040 FEW250").0, Some((0.45, ft(40.0))));
        assert_eq!(cirrus("SCT040 FEW250"), Cirrus { cover: 0.2, base_agl: ft(250.0) as f32 });
        assert_eq!(cirrus("SCT040 BKN120"), Cirrus::default());
    }

    #[test]
    fn rain_and_drizzle_at_the_station_wet_the_pavement() {
        let wet = |weather: &str| {
            wetness_from_metar(&format!("KJAC 101853Z 19010KT 10SM {weather} OVC012 05/03 A2992"))
        };
        assert_eq!(wet("-RA"), 0.6);
        assert_eq!(wet("RA"), 0.85);
        assert_eq!(wet("+TSRA"), 1.0);
        assert_eq!(wet("SHRA BR"), 0.85);
        assert_eq!(wet("FZDZ"), 0.85);
        assert_eq!(wet("-RADZ"), 0.6);
        assert_eq!(wet("RERA"), 0.5);
        assert_eq!(wet("-SN"), 0.0);
        assert_eq!(wet("VCSH"), 0.0);
        assert_eq!(wet("TS"), 0.0);
        assert_eq!(wet("BR"), 0.0);
        assert_eq!(wet("FEW030"), 0.0);
        // Remarks say when rain began and ended, not that it falls.
        assert_eq!(wetness_from_metar("KJAC 101853Z 19010KT 10SM OVC012 05/03 A2992 RMK AO2 RAB15E30"), 0.0);
        assert_eq!(wetness_from_metar("KJAC 101853Z 19010KT 10SM -RA OVC012 RMK AO2 RAB15 +RA"), 0.6);
        // A trend forecasts; it doesn't say rain is falling now.
        assert_eq!(wetness_from_metar("EGLL 101850Z 24012KT 9999 FEW030 12/08 Q1012 TEMPO 4000 RA"), 0.0);
        assert_eq!(wetness_from_metar("EGLL 101850Z 24012KT 9999 -DZ BKN008 12/11 Q1012 BECMG +RA"), 0.6);
    }

    #[test]
    fn rain_and_drizzle_falling_at_the_station_fall_around_the_eye() {
        let rain = |weather: &str| {
            rain_from_metar(&format!("KJAC 101853Z 19010KT 10SM {weather} OVC012 05/03 A2992"))
        };
        assert_eq!(rain("-RA"), 0.35);
        assert_eq!(rain("RA"), 0.7);
        assert_eq!(rain("+TSRA"), 1.0);
        assert_eq!(rain("SHRA BR"), 0.7);
        assert_eq!(rain("-DZ"), 0.175);
        assert_eq!(rain("+DZ"), 0.5);
        assert_eq!(rain("-RADZ"), 0.35);
        assert_eq!(rain("-DZ +RA"), 1.0);
        assert_eq!(rain("RERA"), 0.0);
        assert_eq!(rain("-SN"), 0.0);
        assert_eq!(rain("VCSH"), 0.0);
        assert_eq!(rain("BR"), 0.0);
        assert_eq!(rain_from_metar("KJAC 101853Z 19010KT 10SM OVC012 05/03 A2992 RMK AO2 RAB15E30"), 0.0);
        assert_eq!(rain_from_metar("EGLL 101850Z 24012KT 9999 FEW030 12/08 Q1012 TEMPO 4000 RA"), 0.0);
    }

    #[test]
    fn snow_falling_at_the_station_falls_around_the_eye() {
        let snow = |weather: &str| {
            snow_from_metar(&format!("KJAC 101853Z 19010KT 1SM {weather} OVC012 M05/M07 A2992"))
        };
        assert_eq!(snow("-SN"), 0.35);
        assert_eq!(snow("SN"), 0.7);
        assert_eq!(snow("+SN BLSN"), 1.0);
        assert_eq!(snow("SHSN"), 0.7);
        assert_eq!(snow("SG"), 0.35);
        assert_eq!(snow("-RASN"), 0.35);
        assert_eq!(snow("RESN"), 0.0);
        assert_eq!(snow("VCSH"), 0.0);
        assert_eq!(snow("PL"), 0.0);
        assert_eq!(snow("-RA"), 0.0);
        // Mixed, both fall; snow alone neither wets the pavement nor rains.
        let mixed = "KJAC 101853Z 19010KT 2SM RASN OVC012 01/M01 A2992";
        assert_eq!((rain_from_metar(mixed), snow_from_metar(mixed)), (0.7, 0.7));
        let snowing = "KJAC 101853Z 19010KT 1SM SN OVC012 M05/M07 A2992";
        assert_eq!((rain_from_metar(snowing), wetness_from_metar(snowing)), (0.0, 0.0));
    }

    /// Snow lies under snow falling at the station, or with a snow depth reported, unless it is too
    /// warm for it to lie; rain, and snow only nearby or forecast, lay none.
    #[test]
    fn snow_lies_where_the_station_reports_it_falling_or_deep() {
        let cover = |weather: &str, temperature: &str| {
            snow_cover_from_metar(&format!("KJAC 101853Z 19010KT 1SM {weather} OVC012 {temperature} A2992"))
        };
        assert_eq!(cover("SN", "M05/M07"), 1.0);
        assert_eq!(cover("+SN BLSN", "M10/M12"), 1.0);
        assert_eq!(cover("-SN", "M02/M04"), 0.7);
        assert_eq!(cover("SG", "M02/M04"), 0.5);
        assert_eq!(cover("RESN", "M02/M04"), 0.8);
        assert_eq!(cover("-SN", "01/M01"), 0.35, "wet snow at 1 degree lies thin");
        assert_eq!(cover("SN", "03/01"), 0.0, "too warm to lie");
        assert_eq!(cover("RA", "M01/M03"), 0.0);
        assert_eq!(cover("VCSH", "M05/M07"), 0.0);
        assert_eq!(cover("-SN", "//"), 0.7, "no temperature: as reported");
        let deep = "KJAC 101856Z 19010KT 10SM FEW040 M08/M12 A3001 RMK AO2 4/012";
        assert_eq!(snow_cover_from_metar(deep), 1.0, "a foot on the ground, none falling");
        let none = "KJAC 101856Z 19010KT 10SM FEW040 M08/M12 A3001 RMK AO2 4/000";
        assert_eq!(snow_cover_from_metar(none), 0.0);
        let forecast = "EGLL 101850Z 24012KT 9999 FEW030 M01/M03 Q1012 TEMPO 4000 SN";
        assert_eq!(snow_cover_from_metar(forecast), 0.0);
        assert_eq!(reported_temperature("KJAC 101853Z 19010KT 1 1/2SM -SN OVC012 M05/M07 A2992"), Some(-5));
        assert_eq!(reported_temperature("KJAC 101853Z 19010KT 10SM CLR 12/// A2992"), Some(12));
    }

    /// Live weather eases between reports: the ends are the reports themselves, the wind turns the
    /// shorter way (from 350 to 010 through north), and the middle is halfway for everything else.
    #[test]
    fn live_weather_eases_the_shorter_way_round() {
        let mut a = Shown {
            weather: Weather::default(),
            wetness: 0.0,
            rain: 0.0,
            snow: 0.0,
            snow_cover: 0.0,
            cirrus: Cirrus::default(),
        };
        a.weather.wind_direction = 350.0;
        a.weather.qnh = 1000.0;
        let mut b = Shown {
            weather: Weather::default(),
            wetness: 0.8,
            rain: 0.7,
            snow: 0.0,
            snow_cover: 0.6,
            cirrus: Cirrus { cover: 0.4, base_agl: 8_000.0 },
        };
        b.weather.wind_direction = 10.0;
        b.weather.qnh = 1020.0;
        assert_eq!(ease_shown(&a, &b, 0.0), a);
        assert_eq!(ease_shown(&a, &b, 1.0).weather.qnh, 1020.0);
        assert!((ease_shown(&a, &b, 1.0).weather.wind_direction - 10.0).abs() < 1e-9);
        let half = ease_shown(&a, &b, 0.5);
        assert!(half.weather.wind_direction.min(360.0 - half.weather.wind_direction) < 1e-9, "{half:?}");
        assert_eq!(half.weather.qnh, 1010.0);
        assert_eq!((half.wetness, half.rain, half.snow_cover), (0.4, 0.35, 0.3));
        // Eased in: a tenth of the way in time is under a tenth of the way.
        assert!(ease_shown(&a, &b, 0.1).weather.qnh < 1002.0);
        assert_eq!(ease_shown(&a, &b, 7.0), ease_shown(&a, &b, 1.0));
    }

    /// Live weather fetches at once when switched on, then every ten minutes and never while a
    /// fetch is on its way; an easing steps once a second and ends on the newer report.
    #[test]
    fn live_weather_fetches_on_time_and_steps_once_a_second() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut live = Live::default();
        assert!(!live.fetch_due(start, false), "off, it never fetches");
        live.on = true;
        assert!(live.fetch_due(start, false));
        assert!(!live.fetch_due(at(599), false));
        assert!(!live.fetch_due(at(600), true), "not while a fetch is on its way");
        assert!(live.fetch_due(at(600), false));

        let mut a = Shown {
            weather: Weather::default(),
            wetness: 0.0,
            rain: 0.0,
            snow: 0.0,
            snow_cover: 0.0,
            cirrus: Cirrus::default(),
        };
        a.weather.qnh = 1000.0;
        let mut b = a;
        b.weather.qnh = 1020.0;
        live.ease = Some(Ease { from: a, to: b, start });
        assert_eq!(live.step(start), Some(a));
        assert_eq!(live.step(start + Duration::from_millis(500)), None, "a step a second at most");
        let midway = live.step(at(60)).expect("a step at a minute");
        assert_eq!(midway.weather.qnh, 1010.0);
        assert_eq!(live.step(at(130)), Some(b));
        assert!(live.ease.is_none() && live.step(at(131)).is_none(), "it ends on the newer report");
    }

    #[test]
    fn csv_rows_match_the_header() {
        let environment = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(43.6 * DEG, -110.7 * DEG, 1964.0)),
            weather: Weather::default(),
            utc: 1_793_545_200_000.0,
            turbulence_seed: 172,
        };
        let initial = InitialCondition {
            lat: 43.6 * DEG,
            lon: -110.7 * DEG,
            altitude_msl: 2500.0,
            airspeed: 85.0 * KNOT,
            ..InitialCondition::default()
        };
        let engine =
            SimulationEngine::new(environment, &initial, vfs_sim::aircraft::trainer()).expect("trim");
        let row = csv_row(&engine.snapshot().expect("snapshot"));
        assert_eq!(row.split(',').count(), CSV_HEADER.split(',').count());
        assert!(row.split(',').nth(1).is_some_and(|utc| utc.ends_with('Z')), "{row}");
    }

    fn observation(station: &str) -> MetarReply {
        Ok(MetarObservation {
            station: station.to_owned(),
            raw: format!("{station} 032153Z 20012KT 10SM CLR 08/M04 A3001"),
            observed_at: "2026-11-03T21:53:00Z".to_owned(),
            fetched_at: "2026-11-03T22:00:00Z".to_owned(),
            stale: false,
            weather: Weather::default(),
            dewpoint: None,
            cloud_layers: Vec::new(),
        })
    }

    #[test]
    fn a_metar_for_the_airport_left_behind_is_dropped() {
        let (reply, received) = channel();
        let mut metar = Metar { pending: Some(("KJAC".to_owned(), received)), raw: None };
        assert!(metar.poll("KJAC").is_none(), "nothing has arrived yet");
        assert!(metar.fetching());
        // The flight moves to Boston before Jackson Hole's report arrives.
        assert!(metar.poll("KBOS").is_none());
        assert!(!metar.fetching());
        assert!(reply.send(observation("KJAC")).is_err(), "the late report has nowhere to go");
        assert!(metar.poll("KBOS").is_none());
        assert!(metar.raw("KBOS").is_none());
    }

    /// Live, a newer report eases in; the first after a restart, even at the same airport, and
    /// the first of all replace the weather at once.
    #[test]
    fn live_weather_jumps_to_the_first_report_after_a_restart() {
        let mut live = Live { on: true, ..Live::default() };
        assert!(!live.eases(false), "the first report");
        assert!(live.eases(true));
        live.jump = true;
        assert!(!live.eases(true), "the first report after a restart");
        assert!(live.eases(true), "and the next eases in again");
        live.on = false;
        assert!(!live.eases(true));
    }

    #[test]
    fn a_metar_for_the_airport_flown_from_is_kept_for_it() {
        let (reply, received) = channel();
        let mut metar = Metar { pending: Some(("KBOS".to_owned(), received)), raw: None };
        reply.send(observation("KBOS")).expect("fetch is waiting");
        assert!(matches!(metar.poll("KBOS"), Some(Ok(o)) if o.station == "KBOS"));
        assert!(!metar.fetching());
        assert!(metar.raw("KBOS").is_some_and(|raw| raw.starts_with("KBOS ")));
        assert!(metar.raw("KJAC").is_none());
    }

    #[test]
    fn season_parses_presets_dates_and_day_numbers() {
        assert_eq!(Season::parse("auto").unwrap(), Season::Auto);
        assert_eq!(Season::parse("Spring").unwrap(), Season::Spring);
        assert_eq!(Season::parse("summer").unwrap(), Season::Summer);
        assert_eq!(Season::parse("autumn").unwrap(), Season::Autumn);
        assert_eq!(Season::parse("fall").unwrap(), Season::Autumn);
        assert_eq!(Season::parse("WINTER").unwrap(), Season::Winter);
        assert_eq!(Season::parse("09-25").unwrap(), Season::Day(268));
        let date = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(Season::parse("2026-11-26").unwrap(), Season::Date(date(2026, 11, 26)));
        assert_eq!(Season::parse("2026-11-26").unwrap().day_of_year(0.0), 329.0);
        assert_eq!(Season::parse("196").unwrap(), Season::Day(196));
        assert_eq!(Season::Day(268).day_of_year(0.0), 267.0);
        assert_eq!(Season::Summer.day_of_year(0.0), vfs_scenery::SUMMER_DAY_OF_YEAR);
        assert_eq!(Season::format_day(268), "Sep 25");

        // Leap-year handling: 02-29 and leap-year YYYY-02-29 fold onto Feb 28 (day 59), and dates
        // after February in leap years stay on the same non-leap day as in common years.
        assert_eq!(Season::parse("02-29").unwrap(), Season::Day(59));
        assert_eq!(Season::parse("2028-02-29").unwrap().day_of_year(0.0), 58.0);
        assert_eq!(Season::parse("2028-03-01").unwrap().day_of_year(0.0), 59.0);
        assert_eq!(Season::format_day(60), "Mar 01");
        assert_eq!(Season::parse("2028-12-31").unwrap().day_of_year(0.0), 364.0);
        assert!(Season::parse("2026-02-29").is_err(), "2026 is not a leap year");

        // Season::Auto follows the simulation's UTC timestamp (snapshot.sensors.utc), including
        // non-leap calendar mapping on leap-year timestamps.
        let utc_ms = |y, m, d| {
            chrono::NaiveDate::from_ymd_opt(y, m, d)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp_millis() as f64
        };
        assert_eq!(Season::Auto.day_of_year(utc_ms(2026, 11, 26)), 329.0);
        // The snow map's date: the simulation's for Auto, a dated season's own, none otherwise.
        assert_eq!(Season::Auto.snow_date(utc_ms(2026, 12, 4)), Some(date(2026, 12, 4)));
        assert_eq!(Season::Date(date(2025, 1, 9)).snow_date(utc_ms(2026, 12, 4)), Some(date(2025, 1, 9)));
        assert_eq!(Season::Winter.snow_date(utc_ms(2026, 12, 4)), None);
        assert_eq!(Season::Day(338).snow_date(utc_ms(2026, 12, 4)), None);
        assert_eq!(Season::Date(date(2026, 12, 4)).label(), "Date (Dec 04 2026)");
        assert_eq!(Season::Auto.day_of_year(utc_ms(2028, 2, 29)), 58.0);
        assert_eq!(Season::Auto.day_of_year(utc_ms(2028, 3, 1)), 59.0);

        assert!(Season::parse("0").is_err());
        assert!(Season::parse("366").is_err());
        assert!(Season::parse("13-40").is_err());
        assert!(Season::parse("monsoon").is_err());
    }
}
