//! VectorFS desktop shell: owns the window, the event loop and the render device.
//! `--smoke` renders offscreen and exits, for CI machines without a display. `--smoke-window`
//! opens the window with the product UI, quits once it's drawn, and exits 0, or non-zero if a
//! stage runs over its time (`smoke.rs`, docs/design/m8-windowed-smoke.md).
//!
//! The window flies the trainer from a three mile final over streamed terrain: Jackson Hole's
//! runway 19, or wherever `--airport ICAO` and `--runway ID` say. `--cold-and-dark` parks it on
//! that runway instead, engine stopped and switches off, to start from the cockpit. `--m7-ground`
//! flies M7's ground-only installation instead of the systems trainer, a development switch whose
//! title ends " - M7 ground" (docs/design/m7-adapter-step6.md). Arrow keys fly the yoke, A and D
//! the rudder, W and S the throttle, Q and E the trim, F steps the flaps and B holds the brakes.
//! Space pauses, C steps the chase camera back and dragging orbits it. F1 puts you in the left seat,
//! where dragging with the right button looks around, and F2 goes back outside. A controller works
//! the same way as in the web build. Backquote shows the developer overlay, which has every control the web
//! build had. The engine, wind and cockpit are heard through the default output device unless
//! `--mute` is given. `--capture-flight <dir>` adds `--bench` to time frames, `--evening` to fly
//! the same final with the sun low, `--dusk` at the airport's dusk today (the sun 4 degrees under
//! its horizon), and `--night` to fly it after dark with the lights on. `--bench-suite <dir>` takes
//! the plan's twelve fixed shots and times each (see `bench.rs`); `--frames 60` times that many
//! frames a shot rather than 240, and `--size 2560x1440` renders them that size rather than 1600 by
//! 900 (with `--render-height 1080`, the plan's Balanced preset upscaled to that display).
//! `--wet 0.8` shows pavement, ground and roofs that wet (0 to 1; a METAR with rain sets it too),
//! and `--rain 0.7` and `--snow 0.7` show rain or snow falling that hard around the eye (likewise),
//! and `--snow-cover 1` snow lying on the ground (0 to 1; a METAR with snow sets it too).
//! `--season <auto|spring|summer|autumn|winter|MM-DD|YYYY-MM-DD|1..365>` sets the calendar date
//! used for the seasons, the trees' foliage and the ground's tint (the window defaults to `auto`,
//! following the simulation's UTC date; captures default to `summer` so frames stay
//! deterministic). With `auto` or a `YYYY-MM-DD` date, snow lies where NOAA's daily snow map for
//! that date has it (docs/design/snow.md; fetched, and cached under `VFS_CACHE`).
//! `--metar "KJAC 101853Z 19012KT 3SM RA BR OVC008 04/03 A2992"` shows a capture flight in that
//! report's cloud, visibility, wind, rain, snow and wet pavement, read as the window reads a
//! fetched one; the flags above override it. `--cloud-layers` draws all of its cloud layers, up to
//! three, rather than one, and adds two shots with them to the bench suite. `--wind 15`
//! ripples the capture flight's water as a 15 knot wind from the west would (the window's water
//! follows its weather's wind). `--visibility 3000` hazes a capture flight's view to 3 km (the
//! window follows its weather's visibility); look only.
//! `--render-scale 0.67` renders the scene at that fraction of the window's or capture's size and
//! upscales it in the temporal pass (0.5 to 1; 1 by default). `--render-height 1080` keeps the
//! scene's height at about that many pixels instead, whatever the window's size, within the same
//! range (the plan's Balanced preset is about 1080p internal). `--stand-in 6` adds a stand-in
//! load costing that many GPU milliseconds for passes not written yet, calibrated from pass times
//! (the window takes them for it; the bench calibrates before timing). `--hot-shaders` rebuilds shaders
//! edited in the source tree while the window runs. A panic on any thread writes a crash report
//! (see `crash.rs`), and one on the simulation thread stops the flight with its message rather
//! than freezing it.

mod autopilot;
mod bench;
mod clearing;
mod cloud_stack;
mod cockpit;
mod course;
mod crash;
mod data_status;
mod dev;
#[cfg(test)]
mod every_airport;
mod flight;
mod keys;
mod kit;
mod lights;
mod locations;
mod log_file;
mod low_speed;
mod map_airports;
mod model;
mod panel;
mod pavement;
mod places;
mod presets;
mod scenery;
mod settings;
mod settings_store;
mod smoke;
mod snow;
mod stage;
mod start_check;
mod stations;
mod sun;
mod ui;
mod world;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use vfs_core::systems::SystemsInitialCondition::{ColdAndDark, Running};

use anyhow::{Context, Result, ensure};
use cockpit::Grip;
use panel::Pressed;
use vfs_audio::{Cue, Listener};
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::{DEG, FOOT, KNOT};
use vfs_core::types::{SimulationSnapshot, TerrainSampler, Weather};
use vfs_input::{Action, Controllers, Input};
use vfs_model::{BodyTransform, JointValues, ModelController, ModelStatus};
use vfs_render::glam::DVec3;
use vfs_render::{CAPTURE_FORMAT, Exposure, FrameInputs, Gpu, OverlayPass, Presenter, Renderer};
use vfs_scenery::Buildings;
use vfs_world::pavement::PavementLayout;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

/// Jackson Hole, Wyoming (KJAC), degrees.
const VIEW_LAT: f64 = 43.6073;
const VIEW_LON: f64 = -110.7377;
const LOOK_RADIANS_PER_PIXEL: f64 = 0.003;
/// Trackpad scrolling, in pixels, that counts as one mouse wheel notch.
const WHEEL_NOTCH_PIXELS: f64 = 40.0;
/// Airport the window's flight starts at unless `--airport` names another.
const START_AIRPORT: &str = "KJAC";
/// Distances behind the aircraft the chase camera steps through, metres.
const CHASE_DISTANCES: [f64; 3] = [14.0, 40.0, 120.0];
const CHASE_FOV_DEG: f32 = 48.0;
/// How often `--hot-shaders` looks for changed shader files.
const SHADER_POLL: Duration = Duration::from_millis(250);

/// The flight starts once the view has streamed in, or after this long with contact terrain.
const LOADING_LIMIT: Duration = Duration::from_secs(15);
/// The longest the bench waits for terrain under the held view to stop streaming. Meshes build
/// within a few milliseconds a frame, so a software adapter at a frame a second needs minutes.
const BENCH_SETTLE_LIMIT: Duration = Duration::from_secs(180);
/// How long each frame may spend building terrain while a capture waits for a view to settle: on
/// a software renderer its frames come about a second apart, and the default (6 ms a frame) built
/// some 15 nodes a second where a view from the ground wants hundreds.
const SETTLE_BUILD_TIME: Duration = Duration::from_millis(250);
/// A capture takes a view once nothing has been pending for this long and this many frames in a
/// row: some twenty frames on a hardware adapter, as it was, where twenty of a software
/// renderer's frames of seconds would take longer than a view may wait.
const QUIET_FOR: Duration = Duration::from_millis(800);
const QUIET_FRAMES: usize = 3;

/// What is pending in the world and the scenery, for a capture's log.
fn pending_line(world: &world::World, scenery: Option<&scenery::Scenery>) -> String {
    let [unbuilt, imagery, uploading, cover] = world.link.pending_parts();
    let scenery = scenery.map_or(String::new(), |s| format!(", {}", s.pending()));
    format!(
        "{} elevation; terrain: {unbuilt} nodes unbuilt, {imagery} imagery tiles asked for, {uploading} uploading, \
         {cover} land cover{scenery}",
        world.elevation_pending
    )
}

/// The frames, and the time since the first of them, that nothing has been pending.
#[derive(Debug, Default)]
struct Quiet {
    frames: usize,
    since: Option<Instant>,
}

impl Quiet {
    /// Counts a frame at `now`, `settled` whether nothing was pending in it; whether the view has
    /// been quiet long enough to take.
    fn frame(&mut self, settled: bool, now: Instant) -> bool {
        if settled {
            self.frames += 1;
            self.since.get_or_insert(now);
        } else {
            *self = Self::default();
        }
        self.done(now)
    }

    fn done(&self, now: Instant) -> bool {
        self.frames >= QUIET_FRAMES && self.since.is_some_and(|since| now - since >= QUIET_FOR)
    }
}

/// Whether a held flight may start: terrain under the aircraft is resident, and the view and a
/// generated layout have settled (`pavement::may_start`), or loading has taken long enough.
fn may_start(world: &world::World, snapshot: &SimulationSnapshot, loading: Duration, pavement: bool) -> bool {
    let at = snapshot.sensors.location;
    pavement::may_start(
        world.terrain().snapshot().ready(at.lat, at.lon),
        world.settled(),
        pavement,
        loading.as_secs_f64(),
        LOADING_LIMIT.as_secs_f64(),
    )
}

/// Why a `--capture-airport` view isn't shot, or None when it may be: `terrain` is how many of
/// the contact tiles around the view are resident, of how many (`world::contact_resident`), and
/// `kit` a loaded kit's placed structures, of its layout's. Every failed check is named, with its
/// counts (docs/design/m8-capture-fail-closed.md).
fn not_shot(terrain: (usize, usize), kit: Option<(usize, usize)>) -> Option<String> {
    let mut reasons = Vec::new();
    let (resident, asked) = terrain;
    if asked == 0 || resident < asked {
        reasons.push(format!(
            "{resident} of {asked} zoom {} elevation tiles around the view arrived",
            vfs_world::tiles::CONTACT_ZOOM
        ));
    }
    if let Some((placed, expected)) = kit
        && (expected == 0 || placed < expected)
    {
        reasons.push(format!("the airport's kit placed {placed} of {expected} structures"));
    }
    (!reasons.is_empty()).then(|| reasons.join("; "))
}

/// Why `--capture-flight` never released its aircraft: the terrain under the start, whether
/// `ready`, and a loaded kit's placed structures, of its layout's
/// (docs/design/m8-capture-fail-closed.md).
fn never_released(terrain_ready: bool, kit: Option<(usize, usize)>) -> String {
    let mut reasons = Vec::new();
    if !terrain_ready {
        reasons.push("terrain under the start never arrived".to_owned());
    }
    if let Some((placed, expected)) = kit
        && (expected == 0 || placed < expected)
    {
        reasons.push(format!("KJAC's kit was never placed ({placed} of {expected} structures)"));
    }
    if reasons.is_empty() {
        reasons.push("terrain under the start never arrived".to_owned());
    }
    reasons.join("; ")
}

/// Always credits imagery and bundled OSM pavement, including without a tile cache; and the
/// snow map when the season's date may show one (`Season::snow_date`).
fn credits(buildings: bool, snow: bool) -> Vec<String> {
    let mut lines = vec![vfs_terrain::ATTRIBUTION.to_owned()];
    if buildings {
        lines.push(format!("{}; openstreetmap.org/copyright", vfs_world::vector::ATTRIBUTION));
    } else {
        lines.push(vfs_world::pavement::ATTRIBUTION.to_owned());
    }
    // WorldCover's credit, CC BY 4.0, on two lines: it is long.
    lines.extend(vfs_world::landcover::ATTRIBUTION.split(" / ").map(str::to_owned));
    lines.push("Stars adapted from AT-HYG v3.2 · David Nash · CC BY-SA 4.0".to_owned());
    if snow {
        lines.push(vfs_world::snow::ATTRIBUTION.to_owned());
    }
    lines
}

/// Leaves the scenery's buildings out of the footprints of `kit`'s at `airport`.
fn exclude_kit(
    scenery: Option<&scenery::Scenery>,
    kit: &kit::WindowKit,
    airport: &vfs_world::airports::Airport,
) {
    if let Some(scenery) = scenery
        && let Err(error) = scenery.set_exclusions(clearing::exclusions(kit.kit(), airport))
    {
        log::warn!("{} airport kit: the scenery keeps its buildings there: {error:#}", airport.icao);
    }
}

/// The window's credits: `credits`, and the pavement's own line while a layout generated from the
/// streamed tiles is installed (`docs/design/m8-pavement.md`, "Credit"). Without buildings,
/// `credits` carries that line already.
fn window_credits(buildings: bool, snow: bool, generated: bool) -> Vec<String> {
    let mut lines = credits(buildings, snow);
    if generated && buildings {
        lines.insert(2, vfs_world::pavement::ATTRIBUTION.to_owned());
    }
    lines
}

/// The window's credits overlay, shared so its lines can change once it's drawn
/// (`window_credits`). Captures keep their own `Credits`.
struct SharedCredits(Arc<Mutex<vfs_ui::Credits>>);

impl OverlayPass for SharedCredits {
    fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
    ) {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).draw(gpu, encoder, target, size);
    }
}

/// The day's snow map round `lat`, `lon` (radians) for a capture, fetched and cut there and then:
/// none for a season without a year (`Season::snow_date`, the captures' default), south of the
/// equator, with no map posted for the date or the three before it, or when the fetch fails.
fn capture_snow(season: dev::Season, utc_ms: f64, lat: f64, lon: f64) -> Option<vfs_render::SnowGrid> {
    let date = season.snow_date(utc_ms)?;
    let source = vfs_world::snow::SnowSource::new(locations::get().cache.clone());
    match snow::window(&source, &mut None, date, lat, lon) {
        Ok(Some(window)) => {
            println!(
                "snow map for {date} (the map of {}): {:.0}% of the window under snow",
                window.date,
                100.0 * window.snowy_share()
            );
            Some(snow::grid(window))
        }
        Ok(None) => {
            println!("no snow map for {date} here: snow from the weather alone");
            None
        }
        Err(error) => {
            println!("snow map for {date}: {error}; snow from the weather alone");
            None
        }
    }
}

/// Where a flight starts: `--airport`, `--runway`, `--cold-and-dark`, `--m7-ground`, and
/// `--m7-wind` from the command line.
#[derive(Clone)]
struct Start {
    airport: String,
    /// `None` takes the world's default runway.
    runway: Option<String>,
    /// Parked on the runway with the engine stopped and every switch off, rather than on final.
    cold: bool,
    /// The window's first flight starts on the runway rather than on final: cold and dark, or
    /// ready to go with the engine running (a saved last flight, m8-settings.md).
    on_runway: bool,
    /// The start is a saved last flight's rather than the flags'.
    resumed: bool,
    /// The window's flights fly M7's ground-only installation rather than the systems trainer.
    m7_ground: bool,
    /// The window's flights fly M7's ground+wind installation (with or without `--m7-ground`).
    m7_wind: bool,
    /// No sound device is opened.
    mute: bool,
    /// Draws the product UI (`vfs-ui`): on by default in a bundle or portable folder, and with
    /// `--ui` anywhere ([`ui_decision`], `docs/design/m8-ui-default.md`).
    ui: bool,
    /// Enables `DevOverlay` (`egui`, Backquote) alongside `--ui` (`docs/design/m8-ui-step2.md` §3.7).
    dev: bool,
    /// Forces the First-Run welcome sheet on startup for testing and captures.
    first_run: bool,
}

impl Default for Start {
    fn default() -> Self {
        Self {
            airport: START_AIRPORT.to_owned(),
            runway: None,
            cold: false,
            on_runway: false,
            resumed: false,
            m7_ground: false,
            m7_wind: false,
            mute: false,
            ui: false,
            dev: false,
            first_run: false,
        }
    }
}

impl Start {
    fn from_args(args: &[String], install: &locations::Install) -> Self {
        let value =
            |name: &str| args.iter().position(|arg| arg == name).and_then(|i| args.get(i + 1)).cloned();
        let cold = args.iter().any(|arg| arg == "--cold-and-dark");
        Self {
            airport: value("--airport").unwrap_or_else(|| START_AIRPORT.to_owned()),
            runway: value("--runway"),
            cold,
            on_runway: cold,
            resumed: false,
            m7_ground: args.iter().any(|arg| arg == "--m7-ground"),
            m7_wind: args.iter().any(|arg| arg == "--m7-wind"),
            mute: args.iter().any(|arg| arg == "--mute"),
            ui: ui_decision(install, args).0,
            dev: args.iter().any(|arg| arg == "--dev"),
            first_run: args.iter().any(|arg| arg == "--first-run"),
        }
    }

    /// The aircraft the window's flights fly.
    fn model(&self) -> flight::Model {
        if self.m7_wind {
            flight::Model::M7GroundWind
        } else if self.m7_ground {
            flight::Model::M7Ground
        } else {
            flight::Model::Systems
        }
    }

    /// Under `--ui`, the window's first flight is the saved last flight when no flag names the
    /// start (m8-settings.md, "Step 2's reading of the last flight"). A flag keeps the start
    /// the flags give, as without `--ui`.
    fn resume(&mut self, args: &[String], saved: &settings::UiSettings) {
        if ["--airport", "--runway", "--cold-and-dark"].iter().any(|flag| args.iter().any(|arg| arg == flag))
        {
            return;
        }
        let Ok(airport) = world::airport(&saved.last_airport) else {
            log::info!(
                "settings: the last flight's airport {} isn't in the table; starting at {START_AIRPORT}",
                saved.last_airport
            );
            return;
        };
        if airport.runways.iter().any(|runway| runway.id == saved.last_runway) {
            self.runway = Some(saved.last_runway.clone());
        } else {
            log::info!(
                "settings: {} has no runway {}; starting on its default",
                airport.icao,
                saved.last_runway
            );
            self.runway = None;
        }
        self.airport = airport.icao;
        (self.cold, self.on_runway) = ui::launch_start_mode(saved.last_start_state.into());
        self.resumed = true;
    }

    /// Whether the window starts muted: `--mute` for this run, or the saved mute.
    fn muted(&self, saved: &settings::UiSettings) -> bool {
        self.mute || saved.audio_muted
    }

    /// Whether a start that failed is flown again on final: only a resumed last flight that
    /// wasn't on final. A flag's start, and a failed final, fail the launch as today.
    fn falls_back_to_final(&self) -> bool {
        self.resumed && (self.cold, self.on_runway) != (false, false)
    }

    /// The world around the start airport, and the runway to fly to.
    fn world(&self) -> Result<(world::World, String)> {
        let world = world::World::new(world::airport(&self.airport)?)?;
        let runway = self.runway.clone().unwrap_or_else(|| world.default_runway());
        Ok((world, runway))
    }
}

/// The runs that return before the window opens. They never draw the UI or keep settings.
const HEADLESS: [&str; 6] = [
    "--smoke",
    "--capture-sky",
    "--capture-terrain",
    "--capture-airport",
    "--bench-suite",
    "--capture-flight",
];

/// Whether this launch draws the product UI, and why, for the launch's log line
/// (`docs/design/m8-ui-default.md`, the user's choice A):
/// - a headless run never does;
/// - `--ui`, or `--smoke-window`, which reaches the UI's screen, turns it on anywhere, and wins
///   over `--no-ui`;
/// - `--no-ui` turns the packaged default off;
/// - otherwise it's on in a bundle or portable folder, and off in a checkout.
fn ui_decision(install: &locations::Install, args: &[String]) -> (bool, &'static str) {
    let given = |flag: &str| args.iter().any(|arg| arg == flag);
    if HEADLESS.iter().any(|flag| given(flag)) {
        (false, "a headless run")
    } else if given("--ui") {
        (true, "--ui")
    } else if given("--smoke-window") {
        (true, "--smoke-window")
    } else if given("--no-ui") {
        (false, "--no-ui")
    } else if matches!(install, locations::Install::Checkout) {
        (false, "a checkout")
    } else {
        (true, "the packaged default")
    }
}

/// Whether a launch keeps its settings: exactly when it draws the product UI, so never a headless
/// run, which returns before the window opens (m8-settings.md, gate 9; m8-ui-default.md).
fn keeps_settings(install: &locations::Install, args: &[String]) -> bool {
    ui_decision(install, args).0
}

/// The render scale that draws the scene about `height` pixels high in an output `output` pixels
/// high; the renderer keeps it to its range.
fn scale_for_height(height: f32, output: u32) -> f32 {
    height / output.max(1) as f32
}

/// Where a preset's render size goes in the window: a scale is set once, and a height becomes the
/// render height the window follows as it resizes, as `--render-height`'s does.
fn render_target(render: presets::RenderSize) -> (Option<f32>, Option<f32>) {
    match render {
        presets::RenderSize::Scale(scale) => (Some(scale), None),
        presets::RenderSize::Height(height) => (None, Some(height)),
    }
}

/// `--size 2560x1440`: the bench suite's output, width by height in pixels, if given.
fn output_size(args: &[String]) -> Result<Option<(u32, u32)>> {
    let Some(i) = args.iter().position(|arg| arg == "--size") else {
        return Ok(None);
    };
    let parsed = args.get(i + 1).and_then(|value| {
        let (width, height) = value.split_once('x')?;
        Some((width.parse::<u32>().ok()?, height.parse::<u32>().ok()?))
    });
    match parsed {
        Some((width, height)) if [width, height].iter().all(|side| (64..=8192).contains(side)) => {
            Ok(Some((width, height)))
        }
        _ => anyhow::bail!("--size takes a width and a height from 64 to 8192 pixels, such as 2560x1440"),
    }
}

/// The bench suite's render scale for an output `output` pixels high: `--render-scale`'s, or
/// `--render-height`'s as a fraction of the output's. Unlike the window, the suite refuses one the
/// renderer would clamp, so it never times another size than it was asked for.
fn suite_scale(render_scale: Option<f32>, render_height: Option<f32>, output: u32) -> Result<Option<f32>> {
    let range = vfs_render::MIN_RENDER_SCALE..=1.0;
    if let Some(scale) = render_scale {
        ensure!(range.contains(&scale), "--render-scale takes a number from 0.5 to 1");
    }
    if let Some(height) = render_height {
        ensure!(
            range.contains(&scale_for_height(height, output)),
            "--render-height {height} is outside what a {output}-pixel-high output renders ({} to {output}); \
             --size sets the output",
            (output as f32 * vfs_render::MIN_RENDER_SCALE).ceil()
        );
    }
    Ok(render_scale.or(render_height.map(|height| scale_for_height(height, output))))
}

/// The number after `flag`, if the flag is given; an error names what it should be.
fn number(args: &[String], flag: &str, what: &str) -> Result<Option<f32>> {
    args.iter()
        .position(|arg| arg == flag)
        .map(|i| args.get(i + 1).and_then(|value| value.parse::<f32>().ok()))
        .map(|value| value.with_context(|| format!("{flag} takes {what}")))
        .transpose()
}

/// The logger: standard error, as always, and in a packaged install this launch's own file too
/// (docs/design/m8-app-log.md). A checkout builds it as before. It never fails the launch.
fn start_logging() {
    let mut builder = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    let Some(dir) = log_file::dir_for(locations::install(), crash::dir()) else {
        builder.init();
        return;
    };
    match log_file::open(&dir, std::time::SystemTime::now().into(), std::process::id()) {
        Ok((file, path)) => {
            let tee = log_file::Tee::new(std::io::stderr(), file, log_file::LIMIT);
            builder.target(env_logger::Target::Pipe(Box::new(tee)));
            builder.init();
            log::info!("log: writing to {}", path.display());
        }
        Err(error) => {
            builder.init();
            log::warn!("log: no log file in {} ({error}); logging to standard error only", dir.display());
        }
    }
}

fn main() -> Result<()> {
    let launched = Instant::now();
    start_logging();
    crash::install();
    let args: Vec<String> = std::env::args().collect();
    let install = locations::install();
    let start = Start::from_args(&args, install);
    let render_scale = number(&args, "--render-scale", "a number from 0.5 to 1")?;
    let render_height = number(&args, "--render-height", "a height in pixels")?;
    ensure!(
        render_scale.is_none() || render_height.is_none(),
        "give --render-scale or --render-height, not both"
    );
    let stand_in = number(&args, "--stand-in", "GPU milliseconds")?;
    let wet = number(&args, "--wet", "a wetness from 0 to 1")?;
    let rain = number(&args, "--rain", "a rain intensity from 0 to 1")?;
    let snow = number(&args, "--snow", "a snow intensity from 0 to 1")?;
    let snow_cover = number(&args, "--snow-cover", "a snow cover from 0 to 1")?;
    let wind = number(&args, "--wind", "a wind speed in knots")?;
    let visibility = number(&args, "--visibility", "a visibility in metres")?;
    let metar = args.iter().position(|arg| arg == "--metar").and_then(|i| args.get(i + 1)).cloned();
    let cloud_layers = args.iter().any(|arg| arg == "--cloud-layers");
    let season = args
        .iter()
        .position(|arg| arg == "--season")
        .map(|i| {
            args.get(i + 1)
                .context("--season takes auto, spring, summer, autumn, winter, MM-DD, YYYY-MM-DD, or 1..365")
                .and_then(|v| dev::Season::parse(v).map_err(anyhow::Error::msg))
        })
        .transpose()?;
    if args.iter().any(|arg| arg == "--smoke") {
        println!("Smoke frames rendered on {}", vfs_render::smoke_test()?);
        sky_smoke()?;
        return Ok(());
    }
    if let Some(dir) = args.iter().position(|arg| arg == "--capture-sky").and_then(|i| args.get(i + 1)) {
        return capture_sky(std::path::Path::new(dir));
    }
    if let Some(dir) = args.iter().position(|arg| arg == "--capture-terrain").and_then(|i| args.get(i + 1)) {
        return capture_terrain(std::path::Path::new(dir));
    }
    if let Some(dir) = args.iter().position(|arg| arg == "--capture-airport").and_then(|i| args.get(i + 1)) {
        let airport = args
            .iter()
            .position(|arg| arg == "--airport")
            .and_then(|i| args.get(i + 1))
            .map_or(START_AIRPORT, |a| a);
        let views = args
            .iter()
            .enumerate()
            .filter(|(_, arg)| *arg == "--view")
            .map(|(i, _)| View::parse(args.get(i + 1).map_or("", |v| v)))
            .collect::<Result<Vec<_>>>()?;
        let reflections = !args.iter().any(|arg| arg == "--no-reflections");
        let generated = args
            .iter()
            .position(|arg| arg == "--generated-pavement")
            .map(|i| match args.get(i + 1).map(String::as_str) {
                Some("painted") => Ok(true),
                Some("asphalt") => Ok(false),
                _ => Err(anyhow::anyhow!("--generated-pavement takes painted or asphalt")),
            })
            .transpose()?;
        return capture_airport(
            std::path::Path::new(dir),
            airport,
            views,
            reflections,
            snow_cover,
            wet,
            season.unwrap_or(dev::Season::Summer),
            generated,
        );
    }
    if let Some(dir) = args.iter().position(|arg| arg == "--bench-suite").and_then(|i| args.get(i + 1)) {
        let frames = number(&args, "--frames", "a number of frames")?.map_or(Ok(bench::FRAMES), |n| {
            ensure!(n >= 1.0 && n.fract() == 0.0, "--frames takes a whole number of frames");
            Ok(n as usize)
        })?;
        let size = output_size(&args)?.unwrap_or(stage::SIZE);
        let render_scale = suite_scale(render_scale, render_height, size.1)?;
        return bench::run(
            std::path::Path::new(dir),
            bench::Options {
                frames,
                size,
                render_scale,
                stand_in,
                season: season.unwrap_or(dev::Season::Summer),
                cloud_layers,
            },
        );
    }
    if let Some(dir) = args.iter().position(|arg| arg == "--capture-flight").and_then(|i| args.get(i + 1)) {
        let bench = args.iter().any(|arg| arg == "--bench");
        let time = if args.iter().any(|arg| arg == "--night") {
            CaptureTime::Night
        } else if args.iter().any(|arg| arg == "--dusk") {
            CaptureTime::Dusk
        } else if args.iter().any(|arg| arg == "--evening") {
            CaptureTime::Evening
        } else {
            CaptureTime::Afternoon
        };
        let render_scale =
            render_scale.or(render_height.map(|height| scale_for_height(height, stage::SIZE.1)));
        return capture_flight(
            std::path::Path::new(dir),
            &start,
            bench,
            time,
            render_scale,
            stand_in,
            ShownWeather {
                wet,
                rain,
                snow,
                snow_cover,
                wind,
                visibility,
                metar,
                cloud_layers,
                season: season.unwrap_or(dev::Season::Summer),
            },
        );
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let hot_shaders = args.iter().any(|arg| arg == "--hot-shaders").then(Instant::now);
    let smoke = if args.iter().any(|arg| arg == "--smoke-window") {
        Some(smoke::Window::start(launched).context("starting the smoke's watchdog")?)
    } else {
        None
    };
    let (ui_on, why) = ui_decision(install, &args);
    log::info!("ui: {} ({why})", if ui_on { "on" } else { "off" });
    // The settings, with the product UI only (m8-settings.md). Reading never fails the launch.
    let mut start = start;
    let (store, opened) = if keeps_settings(install, &args) {
        let (store, opened) = settings_store::Store::<settings::UiSettings>::open(
            locations::get().config.as_deref(),
            std::time::SystemTime::now(),
        );
        start.resume(&args, &opened.settings);
        (Some(store), opened)
    } else {
        (None, settings_store::Opened { settings: settings::UiSettings::default(), notice: None })
    };
    let mut shell = Shell {
        start,
        store,
        settings: opened.settings,
        quarantine_notice: opened.notice,
        smoke,
        hot_shaders,
        render_scale,
        render_height,
        stand_in,
        wet,
        rain,
        snow,
        snow_cover,
        season: season.unwrap_or(dev::Season::Auto),
        ..Shell::default()
    };
    event_loop.run_app(&mut shell)?;
    shell.error.map_or(Ok(()), Err)
}

/// Times the held chase view with everything on, then with each costly pass off, then the GPU time
/// of each pass with everything on, and writes `bench.json`. Frames run back to back, each waited
/// for, so a frame's time is serialized offscreen renderer wall time: CPU encoding, GPU work and
/// the wait, in series. The window overlaps them, and also presents, composites and simulates,
/// which this does not time. The pass times come from timestamp queries, in frames of their own,
/// since reading them back costs wall time. `terrain` is what [`settle`] found beforehand.
fn frame_times(
    capture: &mut vfs_render::Capture,
    inputs: &FrameInputs,
    clouds: Option<vfs_render::CloudLayer>,
    shadow: Option<vfs_render::ShadowFocus>,
    terrain: serde_json::Value,
    dir: &std::path::Path,
) -> Result<()> {
    const WARM_UP: usize = 30;
    const FRAMES: usize = 240;
    let stand_in = calibrate_stand_in(capture, inputs)?;
    let run = |capture: &mut vfs_render::Capture,
               label: &str,
               clouds,
               shadow,
               temporal,
               occlusion|
     -> Result<serde_json::Value> {
        let renderer = capture.renderer_mut();
        renderer.set_clouds(clouds);
        renderer.set_shadow_focus(shadow);
        renderer.set_temporal(temporal);
        renderer.set_occlusion(occlusion);
        for _ in 0..WARM_UP {
            capture.time_frame(inputs)?;
        }
        let ms: Vec<f64> = (0..FRAMES)
            .map(|_| capture.time_frame(inputs).map(|d| d.as_secs_f64() * 1000.0))
            .collect::<Result<_>>()?;
        Ok(summary(&format!("bench {label:<12}"), ms))
    };
    let all = run(capture, "all on", clouds, shadow, true, true)?;
    let no_clouds = run(capture, "no clouds", None, shadow, true, true)?;
    let no_shadow = run(capture, "no shadow", clouds, None, true, true)?;
    let no_temporal = run(capture, "no temporal", clouds, shadow, false, true)?;
    let no_occlusion = run(capture, "no occlusion", clouds, shadow, true, false)?;
    // At full size, the same with the scene rendered at two thirds and upscaled.
    let scale = capture.renderer_mut().render_scale();
    let two_thirds = if scale == 1.0 {
        capture.set_render_scale(2.0 / 3.0);
        let timed = run(capture, "2/3 scale", clouds, shadow, true, true)?;
        capture.set_render_scale(1.0);
        Some(timed)
    } else {
        None
    };
    let renderer = capture.renderer_mut();
    renderer.set_clouds(clouds);
    renderer.set_shadow_focus(shadow);
    renderer.set_temporal(true);
    renderer.set_occlusion(true);
    let passes = pass_times(capture, inputs, WARM_UP, FRAMES)?;
    let (width, height) = capture.size();
    let report = serde_json::json!({
        "adapter": capture.adapter(),
        "width": width,
        "height": height,
        "frames": FRAMES,
        "note": "Held chase view on final at the start airport; CPU encoding and GPU work in series per frame.",
        "terrain": terrain,
        "all_on": all,
        "no_clouds": no_clouds,
        "no_shadow": no_shadow,
        "no_temporal": no_temporal,
        "no_occlusion": no_occlusion,
        "render_scale": scale,
        "two_thirds_scale": two_thirds,
        "stand_in": stand_in,
        "gpu_passes": passes.unwrap_or(serde_json::Value::Null),
        "gpu_passes_note": "GPU milliseconds per pass with everything on, from timestamp queries at each pass's \
            start and end; passes of one name added together. Null when the adapter has no timestamp queries. \
            Overlays are not timed.",
    });
    std::fs::write(dir.join("bench.json"), serde_json::to_string_pretty(&report)?)?;
    Ok(())
}

/// With a stand-in load set, takes pass times over a few frames so it costs what it was asked to
/// in the frames timed after, then leaves it as it is. Returns what it found, for `bench.json`.
fn calibrate_stand_in(capture: &mut vfs_render::Capture, inputs: &FrameInputs) -> Result<serde_json::Value> {
    const FRAMES: usize = 24;
    let (Some(target), ..) = capture.renderer_mut().stand_in_load() else {
        return Ok(serde_json::Value::Null);
    };
    let mut measured = None;
    if capture.set_gpu_timing(true) {
        for _ in 0..FRAMES {
            capture.time_frame(inputs)?;
            let times = capture.gpu_times().unwrap_or_default();
            measured = times.iter().find(|(name, _)| *name == "stand-in").map(|(_, ms)| *ms);
        }
        capture.set_gpu_timing(false);
    }
    let (_, calibrated, rounds) = capture.renderer_mut().stand_in_load();
    match measured {
        Some(ms) => println!("bench: stand-in load {target} ms, last measured {ms:.2} ms at {rounds} rounds"),
        None => println!("bench: stand-in load {target} ms uncalibrated, at {rounds} rounds: no pass times"),
    }
    Ok(serde_json::json!({
        "target_ms": target,
        "calibrated": calibrated,
        "last_measured_ms": measured,
        "rounds": rounds,
    }))
}

/// Renders the held view with the world streaming until nothing is pending for a few frames in a
/// row, so the timed frames neither build terrain nor upload imagery; gives up after `limit`.
/// Returns what it found, for `bench.json`.
fn settle(
    capture: &mut vfs_render::Capture,
    world: &mut world::World,
    inputs: &FrameInputs,
    aircraft: [f64; 4],
    ground: &[(vfs_world::tiles::TileKey, f32)],
    limit: Duration,
) -> Result<serde_json::Value> {
    const QUIET_FRAMES: usize = 3;
    let started = Instant::now();
    let (mut frames, mut quiet) = (0_usize, 0);
    while quiet < QUIET_FRAMES && started.elapsed() < limit {
        world.update(Some(aircraft), ground);
        capture.time_frame(inputs)?;
        frames += 1;
        quiet = if world.settled() { quiet + 1 } else { 0 };
    }
    let settled = quiet >= QUIET_FRAMES;
    let seconds = started.elapsed().as_secs_f64();
    // Elevation tiles still wanted, and terrain nodes unbuilt plus imagery tiles wanted or queued.
    let (elevation, terrain) = (world.elevation_pending, world.link.pending());
    if settled {
        println!("bench: terrain settled after {frames} frames ({seconds:.1} s)");
    } else {
        println!(
            "bench: terrain still streaming after {frames} frames ({seconds:.1} s), {elevation} elevation \
             tiles and {terrain} nodes or imagery tiles pending; their work is in the times"
        );
    }
    Ok(serde_json::json!({
        "settled": settled,
        "settle_frames": frames,
        "settle_s": seconds,
        "elevation_pending": elevation,
        "terrain_pending": terrain,
    }))
}

/// The GPU time of each pass over `frames` frames after `warm_up`, as the renderer is set up now;
/// `None` if the adapter has no timestamp queries.
fn pass_times(
    capture: &mut vfs_render::Capture,
    inputs: &FrameInputs,
    warm_up: usize,
    frames: usize,
) -> Result<Option<serde_json::Value>> {
    if !capture.set_gpu_timing(true) {
        println!("bench: no GPU pass times, the adapter has no timestamp queries");
        return Ok(None);
    }
    let mut samples: Vec<(&'static str, Vec<f64>)> = Vec::new();
    let mut totals = Vec::with_capacity(frames);
    for frame in 0..warm_up + frames {
        capture.time_frame(inputs)?;
        let times = capture.gpu_times().context("GPU timing turned off")?;
        if frame < warm_up {
            continue;
        }
        totals.push(times.iter().map(|(_, ms)| ms).sum());
        for (name, ms) in times {
            match samples.iter_mut().find(|(seen, _)| *seen == name) {
                Some((_, values)) => values.push(ms),
                None => samples.push((name, vec![ms])),
            }
        }
    }
    capture.set_gpu_timing(false);
    let passes: Vec<_> = samples
        .into_iter()
        .map(|(name, ms)| {
            let mut row = summary(&format!("gpu   {name:<18}"), ms);
            row["pass"] = name.into();
            row
        })
        .collect();
    let total = summary(&format!("gpu   {:<18}", "all passes"), totals);
    Ok(Some(serde_json::json!({ "passes": passes, "total": total })))
}

/// Prints and returns the mean, median, 95th and 99th percentile of `ms`.
fn summary(label: &str, mut ms: Vec<f64>) -> serde_json::Value {
    ms.sort_by(f64::total_cmp);
    let at = |p: usize| ms[(ms.len() - 1) * p / 100];
    let mean = ms.iter().sum::<f64>() / ms.len() as f64;
    println!("{label} mean {mean:6.2} ms  p50 {:6.2}  p95 {:6.2}  p99 {:6.2}", at(50), at(95), at(99));
    serde_json::json!({ "mean_ms": mean, "p50_ms": at(50), "p95_ms": at(95), "p99_ms": at(99) })
}

/// How far the propeller has blurred into its disc: blades below a fast idle, all disc by a
/// run-up's speed, where a frame-rate sample of the blades would only strobe.
fn propeller_blur(rpm: f64) -> f32 {
    let t = ((rpm - 250.0) / 550.0).clamp(0.0, 1.0) as f32;
    t * t * (3.0 - 2.0 * t)
}

/// Airflow over the exterior canopy's glass: indicated airspeed across every pane plus propeller
/// slipstream over forward-facing panes (~0 at idle up to ~14 m/s at full power). From inside the
/// cockpit (`drops_only`), dry areas emit nothing so no sky reflection or tint lies over the view.
fn windshield_rain(ias_mps: f64, rpm: f64, drops_only: bool) -> vfs_model::WindshieldRain {
    let slipstream = (((rpm - 600.0) / 2_100.0).clamp(0.0, 1.0) * 14.0) as f32;
    vfs_model::WindshieldRain {
        enabled: true,
        drops_only,
        airspeed_mps: if ias_mps.is_finite() { ias_mps.max(0.0) as f32 } else { 0.0 },
        slipstream_mps: slipstream,
    }
}

#[cfg(test)]
mod propeller_tests {
    #[test]
    fn the_propeller_blurs_between_a_fast_idle_and_a_run_up() {
        assert_eq!(super::propeller_blur(0.0), 0.0);
        assert_eq!(super::propeller_blur(250.0), 0.0);
        assert_eq!(super::propeller_blur(800.0), 1.0);
        assert_eq!(super::propeller_blur(2_700.0), 1.0);
        let steps: Vec<f32> = (0..=40).map(|i| super::propeller_blur(200.0 + 20.0 * f64::from(i))).collect();
        assert!(steps.windows(2).all(|w| w[1] >= w[0]));
    }

    #[test]
    fn windshield_rain_carries_ias_and_prop_slipstream() {
        let idle = super::windshield_rain(0.0, 600.0, false);
        assert!(idle.enabled && !idle.drops_only && idle.airspeed_mps == 0.0 && idle.slipstream_mps == 0.0);
        let cruise = super::windshield_rain(45.0, 2_700.0, true);
        assert!(cruise.enabled && cruise.drops_only);
        assert!((cruise.airspeed_mps - 45.0).abs() < 1e-6);
        assert!((cruise.slipstream_mps - 14.0).abs() < 1e-6);
    }
}

/// `controls` with the nav, beacon, strobe and landing lights on and the panel, radio and
/// glareshield lighting up, for flying at night.
fn lit(
    controls: vfs_core::types::Controls,
    aircraft: &vfs_core::types::AircraftDefinition,
) -> vfs_core::types::Controls {
    let mut controls = flight::canonical(controls, aircraft);
    let (Some(systems), Some(lighting)) =
        (controls.systems.as_mut(), aircraft.systems.as_ref().and_then(|d| d.lighting.as_ref()))
    else {
        return controls;
    };
    for switch in &lighting.switches {
        if ["nav", "beacon", "strobe", "landing"].contains(&switch.id.as_str()) {
            systems.lights.switches_on |= 1 << switch.slot;
        }
    }
    systems.lights.dimmers = [0.8, 0.5, 0.7, 0.4];
    controls
}

/// The aircraft's sun shadow map covers this far around its reference point: the half span, the
/// tail and the shadow on the ground beneath.
const SHADOW_RADIUS_M: f32 = 8.0;

fn shadow_focus(snapshot: &SimulationSnapshot) -> vfs_render::ShadowFocus {
    vfs_render::ShadowFocus {
        center_ecef: BodyTransform::from_snapshot(snapshot).position_ecef,
        radius: SHADOW_RADIUS_M,
    }
}

/// How deep the weather's cloud layer is, metres.
const CLOUD_DEPTH_M: f64 = 1_500.0;

/// The weather's one cloud layer, `CLOUD_DEPTH_M` deep from its base above the airport, drifting with
/// the wind, and `cirrus` above it; `None` for a clear sky. Cirrus stands at its base over the
/// airport, between `CIRRUS_LOWEST_M` and `CIRRUS_HIGHEST_M` (a report's `FEW700` is 21 km).
fn cloud_layer(
    weather: &Weather,
    airport_elevation: f64,
    at: vfs_core::geodesy::Geodetic,
    cirrus: dev::Cirrus,
) -> Option<vfs_render::CloudLayer> {
    const CIRRUS_LOWEST_M: f64 = 6_000.0;
    const CIRRUS_HIGHEST_M: f64 = 12_000.0;
    if weather.cloud_coverage <= 0.0 && cirrus.cover <= 0.0 {
        return None;
    }
    let wind = wind_ecef(weather.wind_direction, weather.wind_speed, at);
    let base = (airport_elevation + weather.cloud_base) as f32;
    Some(vfs_render::CloudLayer {
        base_m: base,
        top_m: base + CLOUD_DEPTH_M as f32,
        ground_m: airport_elevation as f32,
        coverage: weather.cloud_coverage.max(0.0) as f32,
        visibility_m: weather.visibility as f32,
        wind_ecef: wind.as_vec3(),
        cirrus: cirrus.cover.clamp(0.0, 1.0),
        cirrus_m: (airport_elevation + f64::from(cirrus.base_agl)).clamp(CIRRUS_LOWEST_M, CIRRUS_HIGHEST_M)
            as f32,
    })
}

/// Weather and seasonal look a capture flight shows without flying in it: `--wet`, `--rain`,
/// `--snow`, `--snow-cover`, `--wind`, `--visibility`, `--metar` and `--season`.
#[derive(Clone, Debug, Default)]
struct ShownWeather {
    /// How wet paved surfaces look, 0 to 1.
    wet: Option<f32>,
    /// How hard rain falls around the eye, 0 to 1.
    rain: Option<f32>,
    /// How hard snow falls around the eye, 0 to 1.
    snow: Option<f32>,
    /// How much snow lies on the ground, 0 to 1.
    snow_cover: Option<f32>,
    /// The wind water ripples under, in knots from the west.
    wind: Option<f32>,
    /// How far one sees, metres.
    visibility: Option<f32>,
    /// A METAR report whose weather is shown where the flags above don't say.
    metar: Option<String>,
    /// Whether all of its cloud layers show, not one.
    cloud_layers: bool,
    /// Calendar date override for seasonal foliage (captures default to `Season::Summer`).
    season: dev::Season,
}

/// What the US reports as its highest visibility, metres: 10 statute miles means 10 or more, as
/// ICAO's 9999 means 10 km or more, which the METAR reading already takes as clear air.
const REPORTED_CEILING_M: f64 = 10.0 * 1_609.344;
/// Visibility the renderer takes as clear air, metres.
const CLEAR_AIR_M: f64 = 50_000.0;

/// The renderer's low-visibility haze for `weather` seeing `visibility` metres: a layer over the
/// airport up to 1 000 m, or to the cloud base where that is lower. Returns the visibility and the
/// layer's top above the ellipsoid, metres. A report at the US ceiling (10 statute miles or more)
/// is clear air, not 16 km of haze.
fn haze(weather: &Weather, visibility: f64, airport_elevation: f64) -> (f32, f32) {
    let depth = if weather.cloud_coverage > 0.0 { weather.cloud_base.clamp(100.0, 1_000.0) } else { 1_000.0 };
    let seen = if visibility >= REPORTED_CEILING_M - 1.0 { CLEAR_AIR_M.max(visibility) } else { visibility };
    (seen as f32, (airport_elevation + depth) as f32)
}

/// The velocity, in ECEF axes, of a wind from `direction` degrees true at `speed` m/s over `at`:
/// it blows towards the opposite heading.
fn wind_ecef(direction: f64, speed: f64, at: vfs_core::geodesy::Geodetic) -> DVec3 {
    let [north, east, _down] = ned_basis(at.lat, at.lon).map(DVec3::from_array);
    let towards = (direction + 180.0) * DEG;
    (north * towards.cos() + east * towards.sin()) * speed
}

/// A fixed camera and sun in the local east-north-up frame, for the capture shots.
struct Look {
    lat: f64,
    lon: f64,
    yaw: f32,
    pitch: f32,
    altitude_m: f32,
    sun_elevation: f32,
    sun_azimuth: f32,
}

impl Default for Look {
    fn default() -> Self {
        // Jackson Hole field elevation, looking south down runway 19 with a mid-afternoon sun.
        Self {
            lat: VIEW_LAT * DEG,
            lon: VIEW_LON * DEG,
            yaw: 190_f32.to_radians(),
            pitch: 5_f32.to_radians(),
            altitude_m: 1964.0,
            sun_elevation: 25_f32.to_radians(),
            sun_azimuth: 220_f32.to_radians(),
        }
    }
}

impl Look {
    fn inputs(&self) -> FrameInputs {
        let (lat, lon) = (self.lat, self.lon);
        let [north, east, down] = ned_basis(lat, lon).map(|axis| DVec3::from(axis).as_vec3());
        // Azimuth clockwise from north, elevation above the horizon, mapped into ECEF axes.
        let direction = |azimuth: f32, elevation: f32| {
            (east * azimuth.sin() + north * azimuth.cos()) * elevation.cos() - down * elevation.sin()
        };
        FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, f64::from(self.altitude_m))),
            forward: direction(self.yaw, self.pitch),
            up: -down,
            fov_y: 55_f32.to_radians(),
            sun: direction(self.sun_azimuth, self.sun_elevation),
            exposure: Exposure::Auto { compensation_ev: 0.0 },
            dt: 1.0 / 60.0,
        }
    }
}

/// Name, altitude m, look azimuth deg, look pitch deg, sun azimuth deg, sun elevation deg.
type SkyShot = (&'static str, f32, f32, f32, f32, f32);

/// Fixed sky shots for `--capture-sky` and the smoke test.
const SKY_SHOTS: [SkyShot; 8] = [
    ("01-midday-south", 2000.0, 180.0, 8.0, 180.0, 55.0),
    ("02-afternoon", 1964.0, 190.0, 5.0, 220.0, 25.0),
    ("03-low-sun", 1964.0, 250.0, 3.0, 250.0, 6.0),
    ("04-sunset-toward", 1964.0, 250.0, 2.0, 250.0, 0.5),
    ("05-sunset-away", 1964.0, 70.0, 6.0, 250.0, 0.5),
    ("06-civil-twilight", 1964.0, 250.0, 2.0, 250.0, -4.0),
    ("07-cruise-10km", 10_000.0, 200.0, -2.0, 220.0, 30.0),
    ("08-stratosphere-40km", 40_000.0, 200.0, -8.0, 220.0, 20.0),
];

fn shot_inputs(shot: SkyShot) -> FrameInputs {
    let (_, altitude_m, look_azimuth, look_pitch, sun_azimuth, sun_elevation) = shot;
    Look {
        yaw: look_azimuth.to_radians(),
        pitch: look_pitch.to_radians(),
        altitude_m,
        sun_azimuth: sun_azimuth.to_radians(),
        sun_elevation: sun_elevation.to_radians(),
        ..Look::default()
    }
    .inputs()
}

fn named_shot(name: &str) -> Result<FrameInputs> {
    SKY_SHOTS.iter().find(|shot| shot.0 == name).map(|&shot| shot_inputs(shot)).context(name.to_owned())
}

/// Checks the whole frame produces the right colours: a blue zenith at midday, lit ground below it
/// that is darker than the sky, and a warmer than blue horizon toward a setting sun. Catches broken
/// LUTs, G-buffer bindings, depth or tone mapping on any backend.
fn sky_smoke() -> Result<()> {
    const WIDTH: usize = 160;
    let mut capture = vfs_render::Capture::new(WIDTH as u32, 90)?;
    capture.add_reference_ground();
    let pixel = |pixels: &[u8], x: usize, y: usize| {
        let i = (y * WIDTH + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    let midday = capture.frame(&named_shot("01-midday-south")?)?;
    let [r, g, b] = pixel(&midday, 80, 2);
    ensure!(b > g && g > r && b > 100, "midday zenith should be blue, got {r} {g} {b}");
    // Sunlit vegetation can be as bright as a deep blue zenith, so compare blueness, not brightness.
    let sky_blueness = i32::from(b) - i32::from(r);
    let ground = pixel(&midday, 80, 88);
    let ground_blueness = i32::from(ground[2]) - i32::from(ground[0]);
    let ground_sum: u32 = ground.iter().map(|&c| u32::from(c)).sum();
    ensure!(
        ground_sum > 30 && ground_blueness < sky_blueness / 2,
        "midday ground should be lit and far less blue than the zenith, got {ground:?}"
    );
    let sunset = capture.frame(&named_shot("04-sunset-toward")?)?;
    let [r, _, b] = pixel(&sunset, 80, 40);
    ensure!(r > b, "horizon toward a setting sun should be warm, got red {r} blue {b}");
    println!("Sky colours correct on {}", capture.adapter());
    Ok(())
}

fn capture_sky(dir: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut capture = vfs_render::Capture::new(1280, 720)?;
    capture.add_reference_ground();
    println!("Capturing on {}", capture.adapter());
    for shot in SKY_SHOTS {
        let pixels = capture.frame(&shot_inputs(shot))?;
        save_png(&dir.join(format!("{}.png", shot.0)), capture.size(), &pixels)?;
    }
    Ok(())
}

/// Name, latitude deg, longitude deg, altitude m, look azimuth deg, look pitch deg, sun azimuth
/// deg, sun elevation deg.
type TerrainShot = (&'static str, f64, f64, f32, f32, f32, f32, f32);

/// Streamed terrain around Jackson Hole, from the runway threshold to high above the Tetons.
const TERRAIN_SHOTS: [TerrainShot; 5] = [
    ("01-kjac-final-rwy19", 43.6400, -110.7300, 2400.0, 185.0, -6.0, 220.0, 30.0),
    ("02-tetons-from-east", 43.6600, -110.6000, 2900.0, 280.0, 2.0, 220.0, 30.0),
    ("03-valley-low-sun", 43.5600, -110.7600, 2300.0, 330.0, 0.0, 250.0, 8.0),
    ("04-grand-teton-close", 43.7300, -110.7300, 3600.0, 270.0, 0.0, 200.0, 40.0),
    ("05-high-over-wyoming", 43.6000, -110.7000, 12_000.0, 250.0, -18.0, 220.0, 35.0),
];

/// Renders each terrain shot once streaming settles and writes it as a PNG. Needs the network.
fn capture_terrain(dir: &std::path::Path) -> Result<()> {
    const SETTLE_LIMIT: Duration = Duration::from_secs(60);
    std::fs::create_dir_all(dir)?;
    let mut world = world::World::new(world::airport(START_AIRPORT)?)?;
    let mut capture = vfs_render::Capture::new(1600, 900)?;
    let link = world.link.clone();
    capture.add_pass_with(|gpu, layout| Box::new(world::terrain(gpu, layout, link)));
    println!("Capturing on {}; {}", capture.adapter(), vfs_terrain::ATTRIBUTION);
    for (name, lat, lon, altitude_m, look_azimuth, look_pitch, sun_azimuth, sun_elevation) in TERRAIN_SHOTS {
        let inputs = Look {
            lat: lat * DEG,
            lon: lon * DEG,
            yaw: look_azimuth.to_radians(),
            pitch: look_pitch.to_radians(),
            altitude_m,
            sun_azimuth: sun_azimuth.to_radians(),
            sun_elevation: sun_elevation.to_radians(),
        }
        .inputs();
        let started = Instant::now();
        let mut quiet = Quiet::default();
        // Frames come seconds apart on a software renderer: let each build more ground.
        world.link.set_build_time(SETTLE_BUILD_TIME);
        let mut pixels = capture.frame(&inputs)?;
        while !quiet.done(Instant::now()) && started.elapsed() < SETTLE_LIMIT {
            world.update(None, &[]);
            pixels = capture.frame(&inputs)?;
            quiet.frame(world.settled(), Instant::now());
            std::thread::sleep(Duration::from_millis(30));
        }
        world.link.set_build_time(vfs_terrain::BUILD_TIME);
        if !quiet.done(Instant::now()) {
            println!(
                "{name}: not settled after {:.0} s ({} elevation, {} terrain pending)",
                started.elapsed().as_secs_f32(),
                world.elevation_pending,
                world.link.pending()
            );
        }
        save_png(&dir.join(format!("{name}.png")), capture.size(), &pixels)?;
    }
    Ok(())
}

/// The bearing from `(lat, lon)` to `(to_lat, to_lon)`, radians clockwise from true north.
fn bearing(lat: f64, lon: f64, to_lat: f64, to_lon: f64) -> f64 {
    let d = to_lon - lon;
    (d.sin() * to_lat.cos()).atan2(lat.cos() * to_lat.sin() - lat.sin() * to_lat.cos() * d.cos())
}

/// Jackson Hole from the ground for its sign-off by day and night: from runway 19's threshold
/// down the runway, from the apron 80 m out from the terminal back towards it, and from taxiway A
/// along it, each 3 m over the ground, under an afternoon sun and after dark. Waits for the
/// terrain and buildings around each view, then lets exposure settle. Needs the network;
/// buildings need a cache and the building kit the authored assets (`locations`; in a checkout,
/// `VFS_CACHE` and `VFS_ASSETS_OUT`).
/// A `--capture-airport` view: its name, where (radians), the bearing looked along (radians), the
/// eye's height over the ground, metres, and how far it looks down (radians).
struct View {
    name: String,
    at: [f64; 2],
    heading: f64,
    eye_m: f64,
    pitch: f32,
}
impl View {
    /// `name:lat,lon,heading,agl,pitch`, degrees and metres.
    fn parse(text: &str) -> Result<Self> {
        let usage = "--view takes name:lat,lon,heading,agl,pitch (degrees, metres)";
        let (name, numbers) = text.split_once(':').context(usage)?;
        let numbers: Vec<f64> =
            numbers.split(',').map(|n| n.trim().parse::<f64>()).collect::<Result<_, _>>().context(usage)?;
        let [lat, lon, heading, eye_m, pitch] = numbers[..] else { anyhow::bail!(usage) };
        ensure!(
            !name.is_empty()
                && name.len() <= 64
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            "a view's name is up to 64 letters, digits, - and _: it names its files"
        );
        ensure!(
            (-85.0..=85.0).contains(&lat)
                && (-180.0..=180.0).contains(&lon)
                && heading.is_finite()
                && (0.5..=20_000.0).contains(&eye_m)
                && (-89.0..=89.0).contains(&pitch),
            "{usage}: a latitude within 85, a longitude within 180, 0.5 to 20 000 m and a pitch within 89"
        );
        Ok(Self {
            name: name.to_owned(),
            at: [lat.to_radians(), lon.to_radians()],
            heading: heading.to_radians(),
            eye_m,
            pitch: (pitch as f32).to_radians(),
        })
    }
}

/// KJAC's three views for `--capture-airport` without `--view`: runway 19's threshold, the apron
/// and taxiway A, from 3 m.
fn kjac_views(airport: &vfs_world::airports::Airport) -> Result<Vec<View>> {
    let runway = airport.runways.iter().find(|r| r.id == "19").context("KJAC has no runway 19")?.clone();
    let layout = PavementLayout::for_airport(airport)?.context("no pavement layout")?;
    let (apron_at, to_terminal) = kjac_apron(airport)?;
    let taxiway = layout
        .taxiways()
        .iter()
        .find(|t| t.name.as_deref() == Some("A"))
        .or_else(|| layout.taxiways().first())
        .context("no taxiway")?;
    let middle = taxiway.points.len() / 2;
    let (a, b) =
        (taxiway.points[middle.saturating_sub(1)], taxiway.points[middle.min(taxiway.points.len() - 1)]);
    let view = |name: &str, at: [f64; 2], heading: f64| View {
        name: name.to_owned(),
        at,
        heading,
        eye_m: 3.0,
        pitch: (-2_f32).to_radians(),
    };
    Ok(vec![
        view("01-threshold-19", [runway.lat, runway.lon], runway.heading),
        view("02-apron", apron_at, to_terminal),
        view("03-taxiway-a", a, bearing(a[0], a[1], b[0], b[1])),
    ])
}

/// A point on KJAC's apron 80 m out from the terminal's middle (from the building kit's layout)
/// towards runway 19's middle, and the bearing from it back to the terminal, radians.
fn kjac_apron(airport: &vfs_world::airports::Airport) -> Result<([f64; 2], f64)> {
    let runway = airport.runways.iter().find(|r| r.id == "19").context("KJAC has no runway 19")?;
    let terminal = vfs_airport::Layout::kjac()?
        .structure_footprints(airport, 0.0)?
        .into_iter()
        .find(|f| f.id == "kjac_terminal")
        .context("the kit has no terminal")?;
    let n = terminal.corners.len() as f64;
    let terminal_at = terminal.corners.iter().fold([0.0, 0.0], |s, p| [s[0] + p.0 / n, s[1] + p.1 / n]);
    let runway_middle = [0.5 * (runway.lat + runway.end_lat), 0.5 * (runway.lon + runway.end_lon)];
    let out = bearing(terminal_at[0], terminal_at[1], runway_middle[0], runway_middle[1]);
    let metres = vfs_world::airports::metres_per_radian(terminal_at[0]);
    let apron_at =
        [terminal_at[0] + 80.0 * out.cos() / metres[0], terminal_at[1] + 80.0 * out.sin() / metres[1]];
    Ok((apron_at, bearing(apron_at[0], apron_at[1], terminal_at[0], terminal_at[1])))
}

/// `airport`'s kit as `kit::AirportKit::for_airport` chooses it, with its passes in `capture`.
fn load_kit(
    capture: &mut vfs_render::Capture,
    airport: &vfs_world::airports::Airport,
    pavement: Option<&PavementLayout>,
    near: vfs_airport::Near<'_>,
    settled: bool,
) -> Result<Option<kit::AirportKit>> {
    let layout = capture.renderer_mut().view_layout().clone();
    let mut passes = Vec::new();
    let add = |pass| passes.push(pass);
    let kit = kit::AirportKit::for_airport(capture.gpu(), &layout, airport, pavement, near, settled, add)?;
    for pass in passes {
        capture.renderer_mut().add_pass(pass);
    }
    Ok(kit)
}

/// Saves views of `icao` by day and night once the ground and scenery under each have settled:
/// `views`, or KJAC's own without them. KJAC's building kit stands at KJAC alone, and
/// another airport's windsocks and beacon with `generated`, which they keep clear of. Without
/// `reflections` (`--no-reflections`), mirrors show only the sky and ground the resolve gives them,
/// for comparison. `snow_cover` (`--snow-cover`) lays that much snow on the ground, and `wet`
/// (`--wet`) wets the pavement, ground and roofs that much, under the views' clear sky.
/// `generated` (`--generated-pavement`) installs the generated layout first, drawn with its paint
/// and lights (true) or as asphalt alone. As the bench's, a shot doesn't depend on how long the
/// settling took, so two runs over the same cached tiles save the same picture.
#[allow(clippy::too_many_arguments)]
fn capture_airport(
    dir: &std::path::Path,
    icao: &str,
    views: Vec<View>,
    reflections: bool,
    snow_cover: Option<f32>,
    wet: Option<f32>,
    season: dev::Season,
    generated: Option<bool>,
) -> Result<()> {
    // A view waits up to as long as `--capture-flight` waits for its buildings: on Antigravity's
    // two-thread llvmpipe host KJAC's threshold view ran out its 90 s with 113 tile builds done and
    // 76 tiles still to mesh, where the other two views settled.
    const SETTLE_LIMIT: Duration = Duration::from_secs(180);
    // The kit's clock in every frame, where it was the wall clock: the beacon then turns to the
    // same angle in each run, as the bench's held aircraft's clock gives it there.
    const KIT_CLOCK_S: f64 = 0.0;
    std::fs::create_dir_all(dir)?;
    let mut world = world::World::new(world::airport(icao)?)?;
    let airport = world.airport.clone();
    let kjac = airport.icao == START_AIRPORT;
    let views = match (views.is_empty(), kjac) {
        (false, _) => views,
        (true, true) => kjac_views(&airport)?,
        (true, false) => anyhow::bail!("--capture-airport at {icao} takes one --view or more"),
    };
    let runway = airport.runways.iter().find(|r| r.id == "19" || !kjac).map(|r| r.id.clone());
    let mut capture = vfs_render::Capture::new(1600, 900)?;
    capture.renderer_mut().set_temporal(true);
    capture.renderer_mut().set_occlusion(true);
    capture.renderer_mut().set_reflections(reflections);
    capture.renderer_mut().set_snow_cover(snow_cover.unwrap_or(0.0));
    capture.renderer_mut().set_wetness(wet.unwrap_or(0.0));
    let link = world.link.clone();
    capture.add_pass_with(|gpu, layout| Box::new(world::terrain(gpu, layout, link)));
    let mut runways = None;
    capture.add_pass_with(|gpu, layout| {
        let pass = vfs_airport::AirportPass::new(gpu, layout);
        runways = Some(pass.controller());
        Box::new(pass)
    });
    let runways = runways.context("the runway pass was not built")?;
    runways.set_airport(Some(airport.clone()), runway);
    let mut scenery = scenery::Scenery::new(world.terrain(), world.link.floors(), &airport)?;
    // One clock for the trees and the ground.
    let day = season.day_of_year_now();
    capture.renderer_mut().set_season(Some(day));
    let snow_map = capture_snow(season, f64::NAN, airport.lat, airport.lon);
    let snow_credit = snow_map.is_some();
    capture.renderer_mut().set_snow_map(snow_map);
    if let Some(scenery) = &scenery {
        scenery.set_day_of_year(day);
        let link = Arc::clone(&scenery.link);
        capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, link)));
    }
    let mut airport_kit = load_kit(&mut capture, &airport, None, vfs_airport::Near::default(), false)?;
    if let Some(scenery) = &scenery {
        scenery.set_exclusions(clearing::exclusions(airport_kit.as_ref(), &airport))?;
    }
    // With `--generated-pavement`, the layout generated from the streamed tiles, settled and
    // installed before the views as the window installs it before a flight, and drawn with its
    // paint and lights or as asphalt alone (docs/design/m8-pavement.md, gate 11).
    if let Some(paint_and_lights) = generated {
        let scenery = scenery.as_mut().context("--generated-pavement needs a tile cache (VFS_CACHE)")?;
        let mut load = pavement::PavementLoad::new(&airport, true).with_context(|| {
            format!("{icao} has a bake; --generated-pavement is for airports without one")
        })?;
        let at =
            vfs_core::geodesy::Geodetic { lat: airport.lat, lon: airport.lon, altitude: airport.elevation };
        let started = Instant::now();
        // While the tiles are collected, through any that got no answer (m8-pavement-retry.md).
        while load.waiting() && started.elapsed() < SETTLE_LIMIT {
            world.update(Some([airport.lat, airport.lon, 0.0, 0.0]), scenery.ground());
            scenery.update(at, 0.0, 0.0, !world.settled(), Some(&mut load), &mut world.data);
            std::thread::sleep(Duration::from_millis(30));
        }
        let installed = load.install(true, |layout, drawn| {
            let plan = vfs_airport::TaxiwayPlan::generated(&airport, drawn, paint_and_lights);
            world.install_pavement(layout)?;
            runways.set_taxiways(&airport.icao, plan);
            Ok(())
        });
        ensure!(installed, "{}", load.notice().unwrap_or_default());
        // And an airport without a kit of its own has its windsocks and beacon, as in the window.
        if airport_kit.is_none() {
            let tiles = load.near();
            let near = vfs_airport::Near::tiles(&tiles);
            airport_kit = load_kit(&mut capture, &airport, load.drawn(), near, true)?;
            scenery.set_exclusions(clearing::exclusions(airport_kit.as_ref(), &airport))?;
        }
        let drawn = if paint_and_lights { "with its paint and lights" } else { "as asphalt alone" };
        println!(
            "generated pavement installed after {:.1} s, drawn {drawn}",
            started.elapsed().as_secs_f32()
        );
    }
    let credits = vfs_ui::Credits::new(
        capture.gpu(),
        CAPTURE_FORMAT,
        window_credits(scenery.is_some(), snow_credit, generated.is_some()),
    )?;
    capture.renderer_mut().add_overlay(Box::new(credits));
    let kit_state = if airport_kit.is_some() { "loaded" } else { "not built" };
    println!("Capturing on {}; building kit {kit_state}", capture.adapter());
    for View { name, at: [lat, lon], heading, eye_m, pitch } in views {
        let at = vfs_core::geodesy::Geodetic { lat, lon, altitude: airport.elevation };
        let started = Instant::now();
        let mut quiet = Quiet::default();
        // The last frame something was pending, and what, for the log if the view doesn't settle.
        let mut last_busy: Option<(f32, String)> = None;
        let eye = |world: &world::World| world.terrain().snapshot().sample(lat, lon).height_ellipsoid + eye_m;
        let look = |altitude: f64, sun_elevation: f32| Look {
            lat,
            lon,
            yaw: heading as f32,
            pitch,
            altitude_m: altitude as f32,
            sun_azimuth: 220_f32.to_radians(),
            sun_elevation: sun_elevation.to_radians(),
        };
        world.link.set_build_time(SETTLE_BUILD_TIME);
        while !quiet.done(Instant::now()) && started.elapsed() < SETTLE_LIMIT {
            world.update(
                Some([lat, lon, heading, 0.0]),
                scenery.as_ref().map_or(&[], scenery::Scenery::ground),
            );
            if let Some(scenery) = &mut scenery {
                // Standing still: a view never moves the region.
                scenery.update(at, 0.0, 0.0, !world.settled(), None, &mut world.data);
            }
            let surface = world.terrain().snapshot();
            runways.set_surface(Arc::clone(&surface) as Arc<dyn TerrainSampler>);
            let mut inputs = look(eye(&world), 35.0).inputs();
            if let Some(kit) = &mut airport_kit {
                let sun = inputs.sun.as_dvec3().to_array();
                kit.update(&airport, surface, sun, 0.0, KIT_CLOCK_S, quiet.frames == 0);
            }
            // No time passes in these frames, however many the build takes: nothing moves in them.
            inputs.dt = 0.0;
            capture.frame(&inputs)?;
            let buildings = scenery.as_ref().is_none_or(scenery::Scenery::settled);
            let settled = world.settled() && buildings;
            quiet.frame(settled, Instant::now());
            if !settled {
                last_busy = Some((started.elapsed().as_secs_f32(), pending_line(&world, scenery.as_ref())));
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        world.link.set_build_time(vfs_terrain::BUILD_TIME);
        if !quiet.done(Instant::now()) {
            let busy =
                last_busy.map_or(String::new(), |(at, what)| format!("; last pending at {at:.0} s: {what}"));
            println!(
                "{name}: not settled after {:.0} s ({}{busy})",
                started.elapsed().as_secs_f32(),
                pending_line(&world, scenery.as_ref()),
            );
        }
        // A view without its elevation, or at KJAC without its kit, isn't shot: offline its shots
        // would show the pavement on a plateau in sea-level blue (m8-capture-fail-closed.md).
        let terrain = world::contact_resident(&world.terrain().snapshot(), lat, lon);
        let kit = airport_kit.as_ref().map(|kit| (kit.placed_count(), kit.expected_count()));
        if let Some(why) = not_shot(terrain, kit) {
            anyhow::bail!("{name}: not shot: {why}");
        }
        let kit =
            kit.map_or(String::new(), |(placed, expected)| format!("; kit {placed} of {expected} placed"));
        println!("{name}: {} of {} contact tiles resident{kit}", terrain.0, terrain.1);
        for (time, sun_elevation) in [("day", 35.0), ("night", -20.0)] {
            let mut inputs = look(eye(&world), sun_elevation).inputs();
            // The kit's windows, floods and signs follow this shot's sun, not the settling's, and
            // it stands on the ground the shot shows, however recently that last changed.
            if let Some(kit) = &mut airport_kit {
                let sun = inputs.sun.as_dvec3().to_array();
                kit.update(&airport, world.terrain().snapshot(), sun, 0.0, KIT_CLOCK_S, true);
            }
            // As the bench's shots: from the first jitter offset, with no history and no adapted
            // exposure, so the shot doesn't depend on how many settle frames came before it or on
            // the shot before it; then long frames, so the exposure adapts in a few of them, and
            // two turns of the eight jitter offsets, so the temporal pass converges.
            capture.renderer_mut().restart();
            inputs.dt = 0.5;
            let mut pixels = Vec::new();
            for _ in 0..16 {
                pixels = capture.frame(&inputs)?;
            }
            save_png(&dir.join(format!("{name}-{time}.png")), capture.size(), &pixels)?;
        }
    }
    if let Some(scenery) = &scenery {
        println!("{}", scenery.summary().replace('\n', ". "));
    }
    Ok(())
}

/// Sections of the developer overlay in each of `--capture-flight`'s two overlay shots.
const OVERLAY_SHOTS: [(&str, &[&str]); 3] = [
    ("overlay-flight", &["Flight", "Start", "Weather"]),
    ("overlay-controls", &["Autopilot", "Controls", "Recording", "Aircraft model"]),
    ("overlay-performance", &["Performance"]),
];
/// Views from the left seat `--capture-flight` saves: ahead, down at the panel, out the left side.
const COCKPIT_SHOTS: [(&str, cockpit::Look); 4] = [
    ("cockpit-ahead", cockpit::Look { yaw: 0.0, pitch: -0.05, head: DVec3::ZERO }),
    ("cockpit-panel", cockpit::Look { yaw: 0.12, pitch: -0.4, head: DVec3::ZERO }),
    ("cockpit-pedestal", cockpit::Look { yaw: 0.3, pitch: -0.85, head: DVec3::ZERO }),
    ("cockpit-left", cockpit::Look { yaw: -1.3, pitch: -0.15, head: DVec3::ZERO }),
];

/// Flies the window's approach offscreen for half a minute, hands off except for a power reduction
/// after ten seconds, printing the readout every two seconds and saving a chase shot every ten.
/// Then saves the last frame with the developer overlay open, and from the left seat with the
/// pointer on the throttle in the panel shot. Needs the network.
/// When `--capture-flight` flies.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CaptureTime {
    Afternoon,
    /// The sun low, for long shadows: `--evening`.
    Evening,
    /// Dusk at the airport, the sun 4 degrees under its horizon, the lights on: `--dusk`.
    Dusk,
    /// After dark with the lights on: `--night`.
    Night,
}

fn capture_flight(
    dir: &std::path::Path,
    start: &Start,
    bench: bool,
    time: CaptureTime,
    render_scale: Option<f32>,
    stand_in: Option<f32>,
    shown: ShownWeather,
) -> Result<()> {
    let ShownWeather { wet, rain, snow, snow_cover, wind, visibility, metar, cloud_layers, season } = shown;
    // The aircraft's lights and panel are on from sunset, as a pilot has them.
    let night = matches!(time, CaptureTime::Night | CaptureTime::Dusk);
    // The flight itself flies the default weather.
    let weather = Weather::default();
    // The buildings get up to three minutes to settle before the flight starts: on a software
    // renderer KBOS's 90 tiles took 116 to 150 s on this cloud machine, about 90 s once the mesher
    // stopped rebuilding tiles for each level of ground that landed, and 34 to 37 s once the
    // terrain built 250 ms a frame while the flight waits and the mesher's results had room for a
    // frame's uploads. Slower hosts take longer. At the old 45 s a frame showed 11 to 25 of them
    // built. The start waits for them, so its own limit is past theirs.
    const SETTLE_LIMIT: Duration = Duration::from_secs(200);
    const FLIGHT: Duration = Duration::from_secs(30);
    const POWER_REDUCTION: Duration = Duration::from_secs(10);
    const BUILDINGS_LIMIT: Duration = Duration::from_secs(180);
    std::fs::create_dir_all(dir)?;
    let (mut world, runway) = start.world()?;
    if let Some(heights) = start_check::check(&mut world, &runway, &flight::Model::Systems.aircraft())? {
        println!("{heights}");
    }
    // What it shows: `--metar`'s report, read as the window reads a fetched one, or the default
    // weather; `--wind` ripples the water and carries rain and snow as that many knots from the
    // west would. Look only.
    let observed = metar
        .as_deref()
        .map(|raw| {
            // Only which month the report's day falls in hangs on it.
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_millis() as i64);
            vfs_world::metar::parse_metar(raw, weather, now, world.airport.elevation)
        })
        .transpose()
        .context("--metar takes a METAR report")?;
    let look = observed.as_ref().map_or(weather, dev::weather_from_metar);
    let cirrus = observed.as_ref().map_or(dev::Cirrus::default(), dev::cirrus_from_metar);
    let sky =
        observed.as_ref().filter(|_| cloud_layers).map(|o| cloud_stack::sky(o, world.airport.elevation));
    let reported = |read: fn(&str) -> f32| observed.as_ref().map(|observation| read(&observation.raw));
    let wet = wet.or_else(|| reported(dev::wetness_from_metar));
    let rain = rain.or_else(|| reported(dev::rain_from_metar));
    let snow = snow.or_else(|| reported(dev::snow_from_metar));
    let snow_cover = snow_cover.or_else(|| reported(dev::snow_cover_from_metar));
    if let Some(observation) = &observed {
        println!(
            "showing {}: cloud {:.2} at {:.0} m, visibility {:.0} m, rain {:.2}, snow {:.2}, wet {:.2}, \
             snow cover {:.2}",
            observation.raw,
            look.cloud_coverage,
            look.cloud_base,
            look.visibility,
            rain.unwrap_or(0.0),
            snow.unwrap_or(0.0),
            wet.unwrap_or(0.0),
            snow_cover.unwrap_or(0.0),
        );
    }
    let look_wind = wind.map_or((look.wind_direction, look.wind_speed), |kt| (270.0, f64::from(kt) * KNOT));
    let start_utc = match time {
        CaptureTime::Afternoon => flight::afternoon_utc(),
        CaptureTime::Evening => flight::evening_utc(),
        CaptureTime::Dusk => flight::dusk_utc(&world.airport),
        CaptureTime::Night => flight::night_utc(),
    };
    // The flight stays within a few kilometres of the airport: one window round it serves.
    let snow_map = capture_snow(season, start_utc, world.airport.lat, world.airport.lon);
    let stage::Stage {
        mut capture,
        runways,
        aircraft,
        model_missing,
        mut scenery,
        kit: mut airport_kit,
        mut cockpit,
    } = stage::Stage::new(&world, &runway, stage::SIZE, render_scale, stand_in, snow_map)?;
    // One clock for the trees and the ground.
    capture.renderer_mut().set_season(Some(season.day_of_year(start_utc)));
    if let Some(scenery) = &scenery {
        scenery.set_day_of_year(season.day_of_year(start_utc));
    }
    capture.renderer_mut().set_wetness(wet.unwrap_or(0.0));
    capture.renderer_mut().set_rain(rain.unwrap_or(0.0));
    capture.renderer_mut().set_snow(snow.unwrap_or(0.0));
    capture.renderer_mut().set_snow_cover(snow_cover.unwrap_or(0.0));
    let (tooltip, pointer) = vfs_ui::Tooltip::new(capture.gpu(), CAPTURE_FORMAT)?;
    capture.renderer_mut().add_overlay(Box::new(tooltip));
    let (mut dev, pass) = dev::DevOverlay::offscreen(
        capture.size(),
        capture.gpu(),
        CAPTURE_FORMAT,
        Weather::default(),
        (&world.airport.icao, &runway),
    );
    dev.set_season(season);
    capture.renderer_mut().add_overlay(Box::new(pass));
    let surface = world.terrain().snapshot();
    let initial = if flight::no_final(&world.airport, &runway) {
        flight::runway_start(&world.airport, &runway, &surface, &flight::Model::Systems.aircraft())?
    } else {
        flight::approach_start(&world.airport, &runway, &surface)?
    };
    let flight = flight::Flight::start(
        world.terrain(),
        &initial,
        Running,
        Weather::default(),
        start_utc,
        flight::Model::Systems,
    )?;
    flight.set_held(true);
    // At night the lights are on and the panel lit, as a pilot would have them.
    let base = if night { lit(flight.trimmed, &flight.aircraft) } else { flight.trimmed };
    if let (Some(cockpit), Some(snapshot)) = (&mut cockpit, flight.snapshot()) {
        cockpit.start_panel(&world.airport, &runway, &snapshot);
    }
    let (mut joints, mut propeller, mut wheels) = (JointValues::default(), 0.0, [0.0; 3]);
    let chase = Chase::default();
    let started = Instant::now();
    let mut released: Option<Instant> = None;
    let (mut next_line, mut next_shot) = (Duration::ZERO, Duration::ZERO);
    // Frames come seconds apart on a software renderer while the flight waits: let each build
    // more ground, as the other captures do, so the ground and the buildings on it settle sooner.
    world.link.set_build_time(SETTLE_BUILD_TIME);
    loop {
        if let Some(failure) = flight.failure() {
            anyhow::bail!("simulation stopped: {failure}");
        }
        let since = released.map_or(Duration::ZERO, |at| at.elapsed());
        let mut controls = base;
        if since >= POWER_REDUCTION {
            controls.throttle = 0.4;
        }
        flight.set_controls(controls);
        let snapshot = flight.snapshot().context("no snapshot")?;
        let s = &snapshot.sensors;
        world.update(
            Some([s.location.lat, s.location.lon, s.track * DEG, s.ground_speed]),
            scenery.as_ref().map_or(&[], scenery::Scenery::ground),
        );
        if season == dev::Season::Auto {
            capture.renderer_mut().set_season(Some(season.day_of_year(s.utc)));
        }
        if let Some(scenery) = &mut scenery {
            if season == dev::Season::Auto {
                scenery.set_day_of_year(season.day_of_year(s.utc));
            }
            scenery.update(
                s.location,
                s.track * DEG,
                s.ground_speed,
                !world.settled(),
                None,
                &mut world.data,
            );
        }
        // Shots should show the buildings, but a slow or missing tile server must not stop the run.
        let buildings_ready =
            scenery.as_ref().is_none_or(scenery::Scenery::settled) || started.elapsed() > BUILDINGS_LIMIT;
        // A loaded kit is placed whole before the release, as the terrain under the start is ready:
        // the start is 6.5 km out, and the field's ground can be missing when the start's isn't.
        let kit = airport_kit.as_ref().map(|kit| (kit.placed_count(), kit.expected_count()));
        let kit_placed = kit.is_none_or(|(placed, expected)| expected > 0 && placed == expected);
        let mut just_released = false;
        if released.is_none()
            && buildings_ready
            && kit_placed
            && may_start(&world, &snapshot, started.elapsed(), true)
        {
            println!("terrain ready after {:.1} s", started.elapsed().as_secs_f32());
            if let Some(scenery) = &scenery {
                println!("{}", scenery.summary().replace('\n', ". "));
                println!("buildings: {}", scenery.pending());
            }
            flight.release();
            world.link.set_build_time(vfs_terrain::BUILD_TIME);
            released = Some(Instant::now());
            just_released = true;
        }
        if released.is_none() && started.elapsed() >= SETTLE_LIMIT {
            let at = snapshot.sensors.location;
            anyhow::bail!("{}", never_released(world.terrain().snapshot().ready(at.lat, at.lon), kit));
        }
        if released.is_none() {
            std::thread::sleep(Duration::from_millis(30));
        }
        let pose = BodyTransform::from_snapshot(&snapshot);
        aircraft.set_pose(pose);
        aircraft.set_propeller_blur(propeller_blur(snapshot.sensors.rpm));
        aircraft.set_windshield_rain(windshield_rain(snapshot.sensors.ias, snapshot.sensors.rpm, false));
        let lamps = lights::beams(
            &snapshot,
            &flight.aircraft,
            &pose,
            aircraft.centre_of(lights::LANDING_LENS),
            aircraft.centre_of(lights::TAXI_LENS),
            cockpit.as_ref().and_then(cockpit::Cockpit::glareshield_strip),
        );
        capture.renderer_mut().set_lamps(&lamps);
        let surface = world.terrain().snapshot();
        runways.set_surface(Arc::clone(&surface) as Arc<dyn TerrainSampler>);
        if let Some(kit) = &mut airport_kit {
            kit.update(
                &world.airport,
                surface,
                sun::direction_ecef(snapshot.sensors.utc),
                look_wind.0,
                snapshot.sensors.time,
                just_released,
            );
            if just_released {
                println!("{}", kit.summary());
            }
        }
        capture.renderer_mut().set_shadow_focus(Some(shadow_focus(&snapshot)));
        let (elevation, at) = (world.airport.elevation, snapshot.sensors.location);
        cloud_stack::show(capture.renderer_mut(), &look, elevation, at, cirrus, sky.as_ref());
        capture.renderer_mut().set_sidereal_angle(sun::sidereal_angle(snapshot.sensors.utc));
        capture.renderer_mut().set_moon(Some(DVec3::from(sun::moon_ecef(snapshot.sensors.utc))));
        let seen = visibility.map_or(look.visibility, f64::from);
        let (seen, top) = haze(&look, seen, world.airport.elevation);
        capture.renderer_mut().set_visibility(seen, top);
        let (direction, speed) = look_wind;
        capture
            .renderer_mut()
            .set_surface_wind(wind_ecef(direction, speed, snapshot.sensors.location).as_vec3());
        joints.step_from_snapshot(&snapshot, &flight.aircraft, 1.0 / 30.0, &mut propeller, &mut wheels);
        aircraft.set_joints(joints.clone());
        dev.record(&snapshot);
        let pixels = capture.frame(&chase.inputs(&snapshot, 1.0 / 30.0))?;
        let Some(since) = released.map(|at| at.elapsed()) else { continue };
        if since >= next_line {
            println!("{:4.1} s  {}", since.as_secs_f32(), readout(&snapshot, "hands off", "", ""));
            next_line += Duration::from_secs(2);
        }
        if since >= next_shot {
            save_png(&dir.join(format!("flight-{:02}s.png", next_shot.as_secs())), capture.size(), &pixels)?;
            next_shot += Duration::from_secs(10);
        }
        if since >= FLIGHT {
            break;
        }
    }
    flight.set_held(true);
    let ticks = flight.replays_exactly()?;
    println!("replayed {ticks} ticks to the same state, bit for bit");
    let snapshot = flight.snapshot().context("no snapshot")?;
    // The flight ran a few ticks between the last frame and the hold, so pose the model again.
    let pose = BodyTransform::from_snapshot(&snapshot);
    aircraft.set_pose(pose);
    if let Some(kit) = &mut airport_kit {
        kit.update(
            &world.airport,
            world.terrain().snapshot(),
            sun::direction_ecef(snapshot.sensors.utc),
            look_wind.0,
            snapshot.sensors.time,
            true,
        );
    }
    let lamps = lights::beams(
        &snapshot,
        &flight.aircraft,
        &pose,
        aircraft.centre_of(lights::LANDING_LENS),
        aircraft.centre_of(lights::TAXI_LENS),
        cockpit.as_ref().and_then(cockpit::Cockpit::glareshield_strip),
    );
    capture.renderer_mut().set_lamps(&lamps);
    capture.renderer_mut().set_shadow_focus(Some(shadow_focus(&snapshot)));
    if bench {
        let (elevation, at) = (world.airport.elevation, snapshot.sensors.location);
        let layer = cloud_stack::show(capture.renderer_mut(), &look, elevation, at, cirrus, sky.as_ref());
        let inputs = chase.inputs(&snapshot, 1.0 / 60.0);
        let s = &snapshot.sensors;
        let aircraft = [s.location.lat, s.location.lon, s.track * DEG, s.ground_speed];
        let ground = scenery.as_ref().map_or(&[][..], scenery::Scenery::ground);
        let terrain = settle(&mut capture, &mut world, &inputs, aircraft, ground, BENCH_SETTLE_LIMIT)?;
        frame_times(&mut capture, &inputs, layer, Some(shadow_focus(&snapshot)), terrain, dir)?;
    }
    // The performance readouts show the held view's pass times, when the GPU can take them.
    let timing = capture.set_gpu_timing(true);
    let mut times = Vec::new();
    if timing {
        for _ in 0..3 {
            capture.time_frame(&chase.inputs(&snapshot, 1.0 / 30.0))?;
        }
        times = capture.gpu_times().unwrap_or_default();
        capture.set_gpu_timing(false);
    }
    let view = dev::View {
        snapshot: &snapshot,
        aircraft: &flight.aircraft,
        airport: &world.airport,
        status: "paused",
        notice: flight.notice(),
        data: world.data.line(),
        device: "Keyboard",
        pad: None,
        elevation_pending: world.elevation_pending,
        terrain_pending: world.link.pending(),
        frame_seconds: 1.0 / 30.0,
        model: aircraft.status(),
        model_missing: model_missing.as_deref(),
        buildings: scenery.as_ref().map(scenery::Scenery::summary),
        render: dev::Render {
            scale: capture.renderer_mut().render_scale(),
            size: capture.renderer_mut().render_size(),
            output: capture.size(),
            sharpen: capture.renderer_mut().upscale_sharpening(),
            reflections: capture.renderer_mut().reflections(),
            timing,
            times: &times,
        },
        ground: flight.ground(),
        courses: None,
    };
    dev.open = true;
    let mut mapping = vfs_input::AxisMapping::default();
    for (name, sections) in OVERLAY_SHOTS {
        dev.sections = Some(sections);
        // egui sizes new widgets on their first frame and draws them on the next.
        let mut pixels = Vec::new();
        for _ in 0..3 {
            dev.run(None, &view, &mut mapping);
            pixels = capture.frame(&chase.inputs(&snapshot, 1.0 / 30.0))?;
        }
        save_png(&dir.join(format!("{name}.png")), capture.size(), &pixels)?;
    }
    let Some(cockpit) = &mut cockpit else {
        println!("no cockpit shots: the cockpit model is not built");
        return Ok(());
    };
    dev.open = false;
    aircraft.set_visibility(cockpit::exterior_visibility(true));
    aircraft.set_windshield_rain(windshield_rain(snapshot.sensors.ias, snapshot.sensors.rpm, true));
    let (width, height) = capture.size();
    let size = (f64::from(width), f64::from(height));
    for (name, look) in COCKPIT_SHOTS {
        cockpit.update(capture.gpu(), &snapshot, &flight.aircraft, &joints, 1.0 / 30.0, true);
        let knob = cockpit.throttle_knob(&snapshot.controls);
        let pointed = look.pixel(knob, size).filter(|_| name == "cockpit-panel");
        let label = pointed.and_then(|at| cockpit.control_at(look, at, size)).map(|control| {
            let wiring = cockpit::Wiring::of(&flight.aircraft, Some(&snapshot));
            cockpit::describe(
                control,
                &flight::canonical(snapshot.controls, &flight.aircraft),
                flight.aircraft.limits.flaps,
                wiring,
            )
        });
        if let (Some(at), Some(label)) = (pointed, &label) {
            println!("{name}: the pointer at ({:.0}, {:.0}) is on: {label}", at.0, at.1);
        }
        pointer.show(label.as_deref(), pointed.unwrap_or_default());
        // Exposure adapts to the darker cabin over a second or two.
        let mut pixels = Vec::new();
        for _ in 0..45 {
            cockpit.update(capture.gpu(), &snapshot, &flight.aircraft, &joints, 1.0 / 30.0, true);
            pixels = capture.frame(&look.inputs(&snapshot, 1.0 / 30.0))?;
        }
        save_png(&dir.join(format!("{name}.png")), capture.size(), &pixels)?;
    }
    Ok(())
}

fn save_png(path: &std::path::Path, (width, height): (u32, u32), pixels: &[u8]) -> Result<()> {
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    encoder.write_header()?.write_image_data(pixels)?;
    println!("{}", path.display());
    Ok(())
}

/// Follows the aircraft from behind and above. Dragging orbits around it; C steps the distance.
struct Chase {
    /// Radians clockwise from the aircraft's heading.
    yaw: f64,
    /// Radians above the horizon.
    pitch: f64,
    distance: f64,
    dragging: bool,
    cursor: Option<(f64, f64)>,
}

impl Default for Chase {
    fn default() -> Self {
        Self { yaw: 0.0, pitch: 8.0 * DEG, distance: CHASE_DISTANCES[0], dragging: false, cursor: None }
    }
}

impl Chase {
    #[allow(dead_code)]
    fn inputs(&self, snapshot: &SimulationSnapshot, dt: f32) -> FrameInputs {
        self.inputs_at(snapshot, snapshot.sensors.utc, dt)
    }

    fn inputs_at(&self, snapshot: &SimulationSnapshot, utc_ms: f64, dt: f32) -> FrameInputs {
        let s = &snapshot.sensors;
        let target = DVec3::from(snapshot.state.position);
        let [north, east, down] = ned_basis(s.location.lat, s.location.lon).map(DVec3::from);
        let up = -down;
        let bearing = s.heading * DEG + self.yaw;
        let behind = -(north * bearing.cos() + east * bearing.sin());
        let eye = target + (behind * self.pitch.cos() + up * self.pitch.sin()) * self.distance;
        FrameInputs {
            eye_ecef: eye,
            forward: (target + up - eye).normalize().as_vec3(),
            up: up.as_vec3(),
            fov_y: CHASE_FOV_DEG.to_radians(),
            sun: DVec3::from(sun::direction_ecef(utc_ms)).as_vec3(),
            exposure: Exposure::Auto { compensation_ev: 0.0 },
            dt,
        }
    }

    fn cursor_moved(&mut self, x: f64, y: f64) {
        if let (true, Some((last_x, last_y))) = (self.dragging, self.cursor) {
            self.yaw += (x - last_x) * LOOK_RADIANS_PER_PIXEL;
            self.pitch = (self.pitch + (y - last_y) * LOOK_RADIANS_PER_PIXEL).clamp(-0.2, 1.5);
        }
        self.cursor = Some((x, y));
    }

    fn next_distance(&mut self) {
        let next = CHASE_DISTANCES.iter().position(|&d| d > self.distance + 0.1).unwrap_or(0);
        self.distance = CHASE_DISTANCES[next];
    }
}

/// Flight readout in the title bar until the developer overlay is native. It ends with `model`,
/// `flight::model_label`'s name for the aircraft flying.
fn readout(snapshot: &SimulationSnapshot, device: &str, status: &str, model: &str) -> String {
    let s = &snapshot.sensors;
    let c = &snapshot.controls;
    format!(
        "VectorFS - {:.0} kt, {:.0} ft, {:+.0} fpm, heading {:03.0}, throttle {:.0}%, flaps {:.0}°, trim {:+.2} - {device}{status}{model}",
        s.ias / KNOT,
        s.altitude_indicated / FOOT,
        s.vertical_speed / FOOT * 60.0,
        s.heading.rem_euclid(360.0),
        c.throttle * 100.0,
        c.flaps * 30.0,
        c.trim,
    )
}

/// How `flight`'s cockpit controls are wired, with the breakers it has tripped.
fn wiring(flight: Option<&flight::Flight>) -> cockpit::Wiring<'_> {
    flight.map_or_else(cockpit::Wiring::default, |flight| {
        cockpit::Wiring::of(&flight.aircraft, flight.snapshot().as_ref())
    })
}

#[derive(Default)]
struct Shell {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    presenter: Option<Presenter>,
    renderer: Option<Renderer>,
    world: Option<world::World>,
    /// Buildings around the airport; `None` without a tile cache.
    scenery: Option<scenery::Scenery>,
    /// Taxiways and aprons generated from the scenery's tiles; `None` at an airport with a bake.
    pavement: Option<pavement::PavementLoad>,
    /// The window's credits, and whether they credit the snow map.
    credits: Option<(Arc<Mutex<vfs_ui::Credits>>, bool)>,
    flight: Option<flight::Flight>,
    /// Active runway id for restarts and live UI summaries.
    active_runway: String,
    /// Set until terrain under the start point has arrived; the simulation is held until then.
    waiting_for_terrain: bool,
    model: Option<ModelController>,
    /// The cockpit model and its instruments; `None` when it is not built.
    cockpit: Option<cockpit::Cockpit>,
    /// Whether the view is from the left seat rather than the chase camera.
    in_cockpit: bool,
    look: cockpit::Look,
    /// The head's movement with the aircraft's accelerations, from the left seat.
    head: cockpit::HeadMotion,
    /// Set while the right button drags the cockpit view around.
    looking: bool,
    /// The cockpit control the left button holds.
    grip: Option<cockpit::Grip>,
    /// Whether Shift is held, for fine control movements.
    fine: bool,
    /// Trackpad scrolling not yet amounting to a whole wheel notch.
    wheel: f64,
    cursor: Option<(f64, f64)>,
    /// Names the cockpit control under the pointer.
    tooltip: Option<vfs_ui::TooltipHandle>,
    /// Product UI overlay handle and modal/mute coordinator (`--ui` only).
    ui: Option<ui::UiController>,
    /// `--smoke-window`'s count and watchdog, and whether it has asked to quit.
    smoke: Option<smoke::Window>,
    smoke_quit: bool,
    /// Versioned UI settings, read at launch and saved as they change under `--ui`.
    settings: settings::UiSettings,
    /// Where the settings are kept, under `--ui` only (m8-settings.md).
    store: Option<settings_store::Store<settings::UiSettings>>,
    /// Optional non-fatal Part 3 quarantined-settings notice shown on FirstRun and HangarHome.
    quarantine_notice: Option<String>,
    /// Live solar time-of-day offset (ms) set by `WeatherTimeSheet`; zero by default.
    utc_offset_ms: f64,
    /// Live METAR fetch & easing controller shared by `WeatherTimeSheet` (works without `--dev`).
    ui_metar: ui::UiMetarSession,
    /// Why the built exterior is not drawn, shown in the overlay until a model is imported.
    model_missing: Option<String>,
    joints: JointValues,
    propeller: f32,
    wheels: [f32; 3],
    input: Input,
    controllers: Option<Controllers>,
    chase: Chase,
    dev: Option<dev::DevOverlay>,
    /// Engine, wind and cockpit sound; `None` when muted or without an output device.
    speaker: Option<vfs_audio::Speaker>,
    /// The weather as last sent to the flight, for the cloud layer, the haze and the wind on
    /// water: what it was started with, then whatever the developer overlay sets (a fetched
    /// METAR, live weather easing in, a hand edit).
    weather: Weather,
    /// Cirrus above the cloud layer, as the developer overlay last set it (look only).
    cirrus: dev::Cirrus,
    /// The start airport's runways, and when they were last laid on the surface.
    runways: Option<vfs_airport::AirportController>,
    runways_laid: Option<Instant>,
    /// Standalone modular airport building kit seated on streamed terrain.
    kit: Option<kit::WindowKit>,
    start: Start,
    opened: Option<Instant>,
    last_frame: Option<Instant>,
    /// With `--hot-shaders`, when the shader files were last looked at for changes.
    hot_shaders: Option<Instant>,
    /// `--render-scale`, `--render-height` and `--stand-in`, if given. A render height is kept as
    /// the window resizes, until the developer overlay sets a scale.
    render_scale: Option<f32>,
    render_height: Option<f32>,
    stand_in: Option<f32>,
    /// `--wet`: how wet surfaces look until a METAR or the overlay says otherwise.
    wet: Option<f32>,
    /// `--rain`: how hard rain falls until a METAR or the overlay says otherwise.
    rain: Option<f32>,
    /// Smoothly accumulated/drying windshield surface wetness in the interactive window.
    windshield_wetness: vfs_model::WindshieldWetness,
    /// `--snow`: how hard snow falls until a METAR or the overlay says otherwise.
    snow: Option<f32>,
    /// `--snow-cover`: how much snow lies on the ground until a METAR or the overlay says otherwise.
    snow_cover: Option<f32>,
    /// `--season`: seasonal foliage override (`Auto` follows the simulation's UTC date).
    season: dev::Season,
    /// The day's snow map round the aircraft, for `Auto` and dated seasons.
    snow_maps: Option<snow::SnowMaps>,
    /// Whether the developer overlay asked for pass times and the GPU can give them, and their
    /// running averages.
    gpu_timing: bool,
    gpu_times: Vec<(&'static str, f64)>,
    error: Option<anyhow::Error>,
    /// The flight's failure, once the window has seen it: the flight stopped, and the window stays
    /// open on its last tick until a restart (m8-stopped-flight.md).
    stopped: Option<String>,
}

impl Shell {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        // Run any Hangar-scheduled scenery cache clear BEFORE World/Scenery/SnowMaps open streams.
        if self.settings.clear_cache_on_next_launch {
            if let Some(root) = locations::get().cache.as_deref() {
                match settings::clear_scenery_cache_at_startup(root) {
                    Ok(report) => log::info!(
                        "cleared scenery cache at startup ({:.1} MB freed)",
                        report.freed_bytes as f64 / (1024.0 * 1024.0)
                    ),
                    Err(err) => log::warn!("startup scenery cache clear refused/failed: {err:#}"),
                }
            }
            self.settings.clear_cache_on_next_launch = false;
        }
        let attributes = Window::default_attributes()
            .with_title("VectorFS")
            .with_inner_size(LogicalSize::new(1440.0, 900.0));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let size = window.inner_size();
        let (gpu, presenter) = Gpu::for_window(window.clone(), size.width, size.height)?;
        let (width, height) = presenter.size();
        let mut renderer = Renderer::new(&gpu, presenter.format(), width, height);
        renderer.set_temporal(true);
        renderer.set_occlusion(true);
        // The preset's values (m8-presets.md): the saved settings' under `--ui`, else Balanced,
        // the renderer's own defaults. A render height is kept as the window resizes.
        let flags = presets::Flags { render_scale: self.render_scale, render_height: self.render_height };
        let graphics = presets::startup(self.store.as_ref().map(|_| self.settings.saved_graphics()), flags);
        let (scale, follow) = render_target(graphics.render);
        if let Some(scale) = scale {
            renderer.set_render_scale(&gpu, scale);
        }
        if follow.is_some() {
            self.render_height = follow;
        }
        renderer.set_upscale_sharpening(graphics.sharpen);
        renderer.set_reflections(graphics.reflections);
        if self.render_scale.is_some() {
            let (render_width, render_height) = renderer.render_size();
            log::info!("rendering at {render_width} by {render_height}, upscaled to {width} by {height}");
        }
        if let Some(ms) = self.stand_in {
            renderer.set_stand_in_load(Some(ms));
            // Pass times are what calibrate it.
            self.gpu_timing = renderer.set_gpu_timing(&gpu, true);
            if self.gpu_timing {
                log::info!("stand-in load of {ms} GPU ms, calibrated from pass times");
            } else {
                log::warn!("stand-in load of {ms} ms is uncalibrated: this GPU has no timestamp queries");
            }
        }
        let (world, runway) = self.start.world()?;
        renderer.add_pass(Box::new(world::terrain(&gpu, renderer.view_layout(), world.link.clone())));
        let runways = vfs_airport::AirportPass::new(&gpu, renderer.view_layout());
        // A frame never waits for the airport's mesh: it's built on the pass's own thread, and
        // the last one is drawn until it's ready (docs/design/m8-airport-build.md).
        runways.controller().set_build_in_background(true);
        self.runways = Some(runways.controller());
        renderer.add_pass(Box::new(runways));
        // Made here for the kit to borrow from, and drawn after it.
        let (aircraft, missing) = model::pass(&gpu, renderer.view_layout(), model::exterior());
        let mut kit = kit::WindowKit::beside(&mut renderer, &aircraft);
        kit.move_to(&gpu, &mut renderer, kit::assets_root_for(&world.airport.icao), &world.airport);
        self.kit = Some(kit);
        self.scenery = scenery::Scenery::new(world.terrain(), world.link.floors(), &world.airport)?;
        self.pavement = pavement::PavementLoad::new(&world.airport, self.scenery.is_some());
        // One clock for the trees and the ground.
        renderer.set_season(Some(self.season.day_of_year_now()));
        if let Some(scenery) = &self.scenery {
            scenery.set_day_of_year(self.season.day_of_year_now());
            let link = Arc::clone(&scenery.link);
            renderer.add_pass(Box::new(Buildings::new(&gpu, renderer.view_layout(), link)));
        }
        log::info!("{}", vfs_terrain::ATTRIBUTION);
        self.model = Some(aircraft.controller());
        self.model_missing = missing;
        renderer.add_pass(Box::new(aircraft));
        match cockpit::Cockpit::new(&gpu, renderer.view_layout()) {
            Ok(Some((cockpit, pass))) => {
                renderer.add_pass(Box::new(pass));
                self.cockpit = Some(cockpit);
            }
            Ok(None) => {}
            Err(error) => log::error!("no cockpit view: {error:#}"),
        }
        let chosen = (world.airport.icao.as_str(), runway.as_str());
        let snow = self.season.snow_date(f64::NAN).is_some();
        let session_credits = window_credits(self.scenery.is_some(), snow, false);
        let ui_attribution = ui::ui_attribution_lines(session_credits.clone());
        let mut credits = vfs_ui::Credits::new(&gpu, presenter.format(), session_credits)?;
        credits.set_scale_factor(window.scale_factor());
        let credits = Arc::new(Mutex::new(credits));
        renderer.add_overlay(Box::new(SharedCredits(Arc::clone(&credits))));
        self.credits = Some((credits, snow));
        let (tooltip, handle) = vfs_ui::Tooltip::new(&gpu, presenter.format())?;
        handle.set_scale_factor(window.scale_factor());
        renderer.add_overlay(Box::new(tooltip));
        self.tooltip = Some(handle);
        if self.start.ui {
            let (ui_pass, ui_handle) = vfs_ui::UiOverlayPass::new(
                &gpu,
                presenter.format(),
                width,
                height,
                ui::LiveFlightSummary::default(),
            )?;
            ui_handle.set_scale_factor(window.scale_factor());
            let cache_root = locations::get().cache.as_deref();
            let cache_label = cache_root
                .map_or_else(|| "Disabled (checkout default)".to_owned(), |p| p.display().to_string());
            let cache_size_mb =
                cache_root.map(|p| settings::known_cache_size_bytes(p) as f64 / (1024.0 * 1024.0));
            ui_handle.set_world_map_source(Arc::new(map_airports::Database));
            ui_handle.set_world_map_launch(&world.airport.icao, &runway);
            let aircraft = self.start.model().aircraft();
            ui_handle.set_preflight_specs(ui::preflight_specs_from(
                &aircraft,
                flight::default_start_fuel_kg(&aircraft),
            ));
            ui_handle.set_preflight_start_state(match (self.start.cold, self.start.on_runway) {
                (true, _) => vfs_ui::InitialAircraftState::RampColdAndDark,
                (false, true) => vfs_ui::InitialAircraftState::RunwayReady,
                (false, false) => vfs_ui::InitialAircraftState::FinalApproach,
            });
            ui_handle.set_first_run_info(cache_label.clone(), None, ui_attribution.clone());
            ui_handle.set_graphics_state(vfs_ui::GraphicsState {
                preset: self.settings.preset.into(),
                preset_values: ui::preset_table_values(height),
                render_scale: renderer.render_scale(),
                sharpen: renderer.upscale_sharpening(),
                reflections: renderer.reflections(),
                audio_muted: self.start.muted(&self.settings),
                in_flight: false,
                cache_path_label: cache_label,
                cache_size_mb,
                cache_clear_scheduled: self.settings.clear_cache_on_next_launch,
                attribution_lines: ui_attribution,
            });
            ui_handle.set_quarantine_notice(self.quarantine_notice.clone());
            ui_handle
                .set_screen(ui::initial_ui_screen(self.settings.first_run_completed, self.start.first_run));
            renderer.add_overlay(Box::new(ui_pass));
            self.input.mapping = self.settings.axis_mapping.into_checked();
            let ctrl = ui::UiController::new(ui_handle, self.start.muted(&self.settings));
            ctrl.load_mapping_into_controls(&self.input.mapping);
            self.ui = Some(ctrl);
        }
        if let Some(wet) = self.wet {
            renderer.set_wetness(wet);
        }
        if let Some(rain) = self.rain {
            renderer.set_rain(rain);
            self.windshield_wetness.set_level(renderer.rain());
        }
        if let Some(snow) = self.snow {
            renderer.set_snow(snow);
        }
        if let Some(cover) = self.snow_cover {
            renderer.set_snow_cover(cover);
        }
        if ui::should_allocate_dev_overlay(self.start.ui, self.start.dev) {
            let (mut dev, pass) =
                dev::DevOverlay::new(&window, &gpu, presenter.format(), Weather::default(), chosen);
            renderer.add_overlay(Box::new(pass));
            if self.wet.is_some() {
                dev.set_wetness(renderer.wetness());
            }
            if self.rain.is_some() {
                dev.set_rain(renderer.rain());
            }
            if self.snow.is_some() {
                dev.set_snow(renderer.snow());
            }
            if self.snow_cover.is_some() {
                dev.set_snow_cover(renderer.snow_cover());
            }
            dev.set_season(self.season);
            self.dev = Some(dev);
        }
        self.snow_maps = Some(snow::SnowMaps::new(locations::get().cache.clone()));
        self.world = Some(world);
        // A saved last flight never fails the launch: one that can't start in its mode starts on
        // final to the same runway. A running start on the runway can't be trimmed yet.
        match self.fly_from(&runway, Weather::default()) {
            Err(error) if self.start.falls_back_to_final() => {
                log::warn!(
                    "settings: the last flight at {} runway {runway} didn't start ({error:#}); starting on final",
                    self.start.airport
                );
                self.fly_from_mode(&runway, Weather::default(), false, false)?;
            }
            started => started?,
        }
        self.controllers = Some(Controllers::start());
        if !self.start.mute {
            // Flying silently beats not flying: a missing or busy device is only logged.
            match vfs_audio::Speaker::open() {
                Ok(speaker) => self.speaker = Some(speaker),
                Err(error) => log::warn!("no sound: {error}"),
            }
        }
        self.renderer = Some(renderer);
        window.request_redraw();
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.presenter = Some(presenter);
        Ok(())
    }

    /// Starts the window's first flight at `runway` in the start's mode, held until terrain
    /// arrives: three miles out on final, or on the runway cold and dark or ready to go. The old
    /// flight keeps going if the new one cannot start.
    fn fly_from(&mut self, runway: &str, weather: Weather) -> Result<()> {
        self.fly_from_mode(runway, weather, self.start.cold, self.start.on_runway)
    }

    /// Starts a new flight at `runway` in the requested start mode (`cold` / `on_runway`), always
    /// preserving the window's active `Model` (`Systems`, `M7Ground`, or `M7GroundWind`).
    fn fly_from_mode(&mut self, runway: &str, weather: Weather, cold: bool, on_runway: bool) -> Result<()> {
        let world = self.world.as_ref().context("no world")?;
        let surface = world.terrain().snapshot();
        let model = self.start.model();
        let on_runway = on_runway || flight::no_final(&world.airport, runway);
        let (start, condition) = if on_runway {
            (
                flight::runway_start(&world.airport, runway, &surface, &model.aircraft())?,
                if cold { ColdAndDark } else { Running },
            )
        } else {
            (flight::approach_start(&world.airport, runway, &surface)?, Running)
        };
        let flight = flight::Flight::start(
            world.terrain(),
            &start,
            condition,
            weather,
            flight::afternoon_utc(),
            model,
        )?;
        // Only once the flight has started: a start that fails leaves the old runways drawn, as the
        // world goes back to the old airport.
        self.start.cold = cold;
        self.start.on_runway = on_runway;
        self.active_runway = runway.to_owned();
        self.weather = weather;
        self.utc_offset_ms = 0.0;
        self.ui_metar.restarted();
        self.settings.last_airport = world.airport.icao.clone();
        self.settings.last_runway = runway.to_owned();
        self.settings.last_start_state = match (cold, on_runway) {
            (true, _) => settings::StartState::RampColdAndDark,
            (false, true) => settings::StartState::RunwayReady,
            (false, false) => settings::StartState::FinalApproach,
        };
        let airport = world.airport.clone();
        if let Some(runways) = &self.runways {
            runways.set_airport(Some(airport.clone()), Some(runway.to_owned()));
            self.runways_laid = None;
        }
        if let (Some(cockpit), Some(snapshot)) = (&mut self.cockpit, flight.snapshot()) {
            cockpit.start_panel(&airport, runway, &snapshot);
        }
        self.kit_to(&airport);
        flight.set_held(true);
        self.input.set_base(flight.trimmed);
        self.waiting_for_terrain = true;
        self.opened = Some(Instant::now());
        self.stopped = None;
        if let Some(ui) = &mut self.ui {
            ui.clear_prior_hold();
            ui.handle.set_preflight_specs(ui::preflight_specs_from(
                &flight.aircraft,
                flight::default_start_fuel_kg(&flight.aircraft),
            ));
            ui.handle.set_weather_metar_status(None, None, None);
        }
        self.flight = Some(flight);
        if let Some(dev) = &mut self.dev {
            dev.restarted();
        }
        Ok(())
    }

    /// A flight from `airport` is to start: its kit in place of another airport's, and the scenery's
    /// buildings left out of that kit's footprints. It can't fail, so the flight either has started
    /// or hasn't touched the old one's kit.
    fn kit_to(&mut self, airport: &vfs_world::airports::Airport) {
        let Some(kit) = &mut self.kit else { return };
        if let (Some(gpu), Some(renderer)) = (&self.gpu, &mut self.renderer) {
            kit.move_to(gpu, renderer, kit::assets_root_for(&airport.icao), airport);
        }
        kit.begin(airport);
        exclude_kit(self.scenery.as_ref(), kit, airport);
    }

    fn request(&mut self, request: dev::Request) {
        match request {
            dev::Request::Sim(command) => {
                // The window shows the weather the flight flies in.
                if let flight::Command::Weather(weather) = &command {
                    self.weather = *weather;
                }
                if let Some(flight) = &self.flight {
                    flight.send(command);
                }
            }
            dev::Request::Autopilot(was, next) => {
                let courses = self.cockpit.as_mut().map(cockpit::Cockpit::courses);
                let edit = autopilot::Edit::noted(was, next, courses);
                self.request(dev::Request::Sim(flight::Command::Autopilot(edit)));
            }
            dev::Request::Course(mode) => {
                if let Some(cockpit) = &mut self.cockpit {
                    cockpit.press_course(mode);
                }
            }
            dev::Request::Restart { airport, runway, weather } => {
                if let Err(error) = self.fly_at(&airport, &runway, weather) {
                    log::error!("restart at {airport} runway {runway} failed: {error:#}");
                    if let Some(dev) = &mut self.dev {
                        dev.report(format!("Restart failed: {error:#}"));
                    }
                }
            }
            dev::Request::LoadModel(path) => {
                if let Some(model) = &self.model {
                    model.load(path);
                }
            }
            dev::Request::RenderScale(scale) => {
                // A scale chosen by hand replaces any render height asked for.
                self.render_height = None;
                if let (Some(gpu), Some(renderer)) = (&self.gpu, &mut self.renderer) {
                    renderer.set_render_scale(gpu, scale);
                }
            }
            dev::Request::Wetness(wetness) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_wetness(wetness);
                }
            }
            dev::Request::Rain(rain) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_rain(rain);
                }
            }
            dev::Request::Snow(snow) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_snow(snow);
                }
            }
            dev::Request::SnowCover(cover) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_snow_cover(cover);
                }
            }
            dev::Request::Cirrus(cirrus) => self.cirrus = cirrus,
            dev::Request::Season(season) => {
                self.season = season;
                let day = match self.flight.as_ref().and_then(flight::Flight::snapshot) {
                    Some(snapshot) => season.day_of_year(snapshot.sensors.utc),
                    None => season.day_of_year_now(),
                };
                if let Some(scenery) = &self.scenery {
                    scenery.set_day_of_year(day);
                }
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_season(Some(day));
                }
            }
            dev::Request::Sharpen(on) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_upscale_sharpening(on);
                }
            }
            dev::Request::Reflections(on) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_reflections(on);
                }
            }
            dev::Request::GpuTiming(on) => {
                if let (Some(gpu), Some(renderer)) = (&self.gpu, &mut self.renderer) {
                    self.gpu_timing = renderer.set_gpu_timing(gpu, on);
                    self.gpu_times.clear();
                    if on
                        && !self.gpu_timing
                        && let Some(dev) = &mut self.dev
                    {
                        dev.report("This GPU has no timestamp queries, so passes can't be timed".to_owned());
                    }
                }
            }
        }
    }

    /// Moves the world to `icao` if it is elsewhere and starts a flight there. The old flight is
    /// frozen while the world moves, so if the new one cannot start, the world goes back and the
    /// old flight carries on exactly as it was.
    fn fly_at(&mut self, icao: &str, runway: &str, weather: Weather) -> Result<()> {
        self.fly_at_mode(icao, runway, weather, self.start.cold, self.start.cold)
    }

    /// Same as [`Self::fly_at`], honoring an explicit `(cold, on_runway)` start mode while
    /// preserving the window's active `Model` (`Systems`, `M7Ground`, or `M7GroundWind`).
    fn fly_at_mode(
        &mut self,
        icao: &str,
        runway: &str,
        weather: Weather,
        cold: bool,
        on_runway: bool,
    ) -> Result<()> {
        let world = self.world.as_ref().context("no world")?;
        if world.airport.icao == icao {
            return self.fly_from_mode(runway, weather, cold, on_runway);
        }
        let (airport, previous) = (world::airport(icao)?, world.airport.clone());
        if let Some(flight) = &self.flight {
            flight.freeze();
        }
        let previous_pavement = self.pavement.take();
        let mut flown = self.world.as_mut().context("no world")?.set_airport(airport);
        if flown.is_ok() {
            flown = self.fly_from_mode(runway, weather, cold, on_runway);
        }
        if flown.is_ok()
            && let Some(world) = &self.world
        {
            if let Some(scenery) = &mut self.scenery
                && let Err(error) = scenery.set_airport(&world.airport)
            {
                log::warn!("buildings did not move to {icao}: {error:#}");
            }
            self.pavement = pavement::PavementLoad::new(&world.airport, self.scenery.is_some());
            self.set_credits(false);
        }
        if let Err(error) = &flown {
            let world = self.world.as_mut().context("no world")?;
            // If the world cannot go back, the old flight stays frozen rather than fly elsewhere.
            world
                .set_airport(previous)
                .with_context(|| format!("{error:#}, and the world could not go back"))?;
            // With its generated layout, if it had one: the old flight's ground stays as it was.
            if let Some(layout) = previous_pavement.as_ref().and_then(pavement::PavementLoad::installed) {
                world
                    .install_pavement(layout)
                    .with_context(|| format!("{error:#}, and the world could not go back"))?;
            }
            self.pavement = previous_pavement;
            // The kit is still the old flight's: a new one's goes in only once its flight has started.
            if let Some(flight) = &self.flight {
                flight.thaw();
            }
        }
        flown
    }

    /// Sets the window's credits: `generated`, whether a generated layout is installed.
    fn set_credits(&self, generated: bool) {
        if let Some((credits, snow)) = &self.credits {
            credits.lock().unwrap_or_else(std::sync::PoisonError::into_inner).set_lines(window_credits(
                self.scenery.is_some(),
                *snow,
                generated,
            ));
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        log::error!("{error:#}");
        self.error = Some(error);
        event_loop.exit();
    }

    /// Opens the GPS's search, if it has power.
    fn ask_direct_to(&mut self) {
        let here = self.flight.as_ref().and_then(|flight| flight.snapshot()).map(|s| s.sensors.location);
        if let (Some(here), Some(ui)) = (here, &self.ui)
            && self.cockpit.as_ref().is_some_and(cockpit::Cockpit::gps_powered)
        {
            ui.handle.with_in_flight_mut(|hud| hud.open_direct_to(Arc::new(places::Places { here })));
        }
    }

    /// Sends the GPS to what was chosen in its search.
    fn fly_direct(&mut self) {
        let chosen = self.ui.as_ref().and_then(|ui| ui.handle.with_in_flight_mut(|hud| hud.take_direct_to()));
        let here = self.flight.as_ref().and_then(|flight| flight.snapshot()).map(|s| s.sensors.location);
        if let (Some(place), Some(here), Some(cockpit)) = (chosen, here, &mut self.cockpit) {
            cockpit.fly_direct(&place, here);
        }
    }

    /// Lets go of whatever the mouse holds: a cockpit control, the view or the chase camera.
    fn let_go(&mut self) {
        if let Some(cockpit) = &mut self.cockpit {
            cockpit.release_panel();
        }
        if let Some(grip) = self.grip.take() {
            grip.release(&mut self.input);
        }
        self.looking = false;
        self.chase.dragging = false;
    }

    /// True when either the developer overlay or the product UI owns the pointer.
    fn over_overlay(&self) -> bool {
        self.dev.as_ref().is_some_and(dev::DevOverlay::wants_pointer)
            || self.ui.as_ref().is_some_and(|u| u.handle.wants_pointer())
    }

    fn set_cockpit_view(&mut self, cockpit: bool) {
        if !cockpit {
            self.in_cockpit = false;
        } else if self.cockpit.is_some() {
            self.in_cockpit = true;
            self.look = cockpit::Look::default();
            self.head = cockpit::HeadMotion::default();
        } else {
            log::warn!("no cockpit view: the cockpit model is not built");
        }
        self.let_go();
    }

    fn handle_ui_action(&mut self, event_loop: &ActiveEventLoop, action: vfs_ui::UiEventAction) {
        use vfs_ui::{
            CameraMode, FirstRunAction, GraphicsAction, HangarAction, InFlightAction, PauseAction,
            PreflightAction, UiEventAction, WeatherAction, WorldMapAction,
        };
        if let Some(msg) = ui::describe_unimplemented_action(action) {
            log::info!("{msg}");
            if let Some(dev) = &mut self.dev {
                dev.report(msg.to_owned());
            }
        }
        match action {
            UiEventAction::InFlight(InFlightAction::SelectCamera(CameraMode::Cockpit)) => {
                self.set_cockpit_view(true);
            }
            UiEventAction::InFlight(InFlightAction::SelectCamera(CameraMode::Exterior)) => {
                self.set_cockpit_view(false);
            }
            UiEventAction::InFlight(InFlightAction::DirectTo) => self.fly_direct(),
            UiEventAction::InFlight(InFlightAction::ToggleMute(muted)) => {
                self.settings.audio_muted = muted;
            }
            UiEventAction::Pause(PauseAction::RestartApproach) => {
                let runway = self.active_runway.clone();
                if let Err(error) = self.fly_from_mode(&runway, self.weather, false, false) {
                    log::error!("restart approach on runway {runway} failed: {error:#}");
                    if let Some(dev) = &mut self.dev {
                        dev.report(format!("Restart failed: {error:#}"));
                    }
                }
            }
            UiEventAction::Pause(PauseAction::QuitToDesktop)
            | UiEventAction::Hangar(HangarAction::QuitToDesktop) => {
                event_loop.exit();
            }
            UiEventAction::Hangar(HangarAction::DismissNotice) => {
                self.quarantine_notice = None;
            }
            UiEventAction::WorldMap(WorldMapAction::LaunchFlight(state)) => {
                let (icao, runway) = self
                    .ui
                    .as_ref()
                    .and_then(|u| u.handle.selected_world_map_launch())
                    .map(|(i, r, _)| (i, r))
                    .unwrap_or_else(|| {
                        (
                            self.world
                                .as_ref()
                                .map_or_else(|| START_AIRPORT.to_owned(), |w| w.airport.icao.clone()),
                            self.active_runway.clone(),
                        )
                    });
                let (cold, on_runway) = ui::launch_start_mode(state);
                if let Err(error) = self.fly_at_mode(&icao, &runway, self.weather, cold, on_runway) {
                    log::error!("launch flight at {icao} runway {runway} failed: {error:#}");
                    if let Some(dev) = &mut self.dev {
                        dev.report(format!("Launch failed: {error:#}"));
                    }
                }
            }
            UiEventAction::Controls(act) => {
                if let Some(ui) = &self.ui {
                    ui.apply_controls_action(act, &mut self.input.mapping);
                    self.settings.axis_mapping = settings::AxisMappingSettings::from(self.input.mapping);
                }
            }
            UiEventAction::Weather(act) => match act {
                WeatherAction::SetManual(draft) => {
                    self.ui_metar.cancel_live_on_manual_edit();
                    for req in ui::weather_draft_to_requests(self.weather, &draft) {
                        self.request(req);
                    }
                }
                WeatherAction::ToggleLiveMetar(on) => {
                    if let Some(world) = &self.world {
                        self.ui_metar.set_live(on, &world.airport, self.weather);
                    }
                }
                WeatherAction::FetchLiveMetar => {
                    if let Some(world) = &self.world {
                        self.ui_metar.fetch_now(&world.airport, self.weather);
                    }
                }
                WeatherAction::SetTimeMinutes(mins) => {
                    if let Some(sim_utc) =
                        self.flight.as_ref().and_then(flight::Flight::snapshot).map(|s| s.sensors.utc)
                    {
                        self.utc_offset_ms = ui::utc_offset_for_minutes(sim_utc, mins);
                    }
                }
                WeatherAction::SetSeason(season) => {
                    self.request(dev::Request::Season(ui::season_to_dev(season)));
                }
                WeatherAction::Back => {}
            },
            UiEventAction::Graphics(act) => match act {
                GraphicsAction::SelectPreset(preset) => {
                    self.settings.preset = preset.into();
                    if let Some(table) = ui::graphics_preset_to_table(preset) {
                        let g = presets::values(table);
                        let (scale, follow) = render_target(g.render);
                        self.render_height = follow;
                        let resolved_scale = match (scale, follow) {
                            (Some(s), _) => s,
                            (None, Some(h)) => {
                                let out_h = self.presenter.as_ref().map_or(1080, |p| p.size().1);
                                scale_for_height(h, out_h).clamp(0.5, 1.0)
                            }
                            (None, None) => self.settings.render_scale,
                        };
                        self.settings.render_scale = resolved_scale;
                        self.settings.sharpen = g.sharpen;
                        self.settings.reflections = g.reflections;
                        self.request(dev::Request::RenderScale(resolved_scale));
                        self.request(dev::Request::Sharpen(g.sharpen));
                        self.request(dev::Request::Reflections(g.reflections));
                    }
                }
                GraphicsAction::SetRenderScale(scale) => {
                    self.render_height = None;
                    self.settings.render_scale = scale;
                    let out_h = self.presenter.as_ref().map_or(1080, |p| p.size().1);
                    self.settings.preset = vfs_ui::GraphicsPreset::classify_with(
                        self.settings.preset.into(),
                        ui::preset_table_values(out_h),
                        self.settings.render_scale,
                        self.settings.sharpen,
                        self.settings.reflections,
                    )
                    .into();
                    self.request(dev::Request::RenderScale(scale));
                }
                GraphicsAction::SetSharpen(on) => {
                    self.settings.sharpen = on;
                    let out_h = self.presenter.as_ref().map_or(1080, |p| p.size().1);
                    self.settings.preset = vfs_ui::GraphicsPreset::classify_with(
                        self.settings.preset.into(),
                        ui::preset_table_values(out_h),
                        self.settings.render_scale,
                        self.settings.sharpen,
                        self.settings.reflections,
                    )
                    .into();
                    self.request(dev::Request::Sharpen(on));
                }
                GraphicsAction::SetReflections(on) => {
                    self.settings.reflections = on;
                    let out_h = self.presenter.as_ref().map_or(1080, |p| p.size().1);
                    self.settings.preset = vfs_ui::GraphicsPreset::classify_with(
                        self.settings.preset.into(),
                        ui::preset_table_values(out_h),
                        self.settings.render_scale,
                        self.settings.sharpen,
                        self.settings.reflections,
                    )
                    .into();
                    self.request(dev::Request::Reflections(on));
                }
                GraphicsAction::ToggleMute(muted) => {
                    self.settings.audio_muted = muted;
                }
                GraphicsAction::ScheduleCacheClear => {
                    self.settings.clear_cache_on_next_launch = true;
                    log::info!("scenery cache clear scheduled for next launch");
                }
                GraphicsAction::Back => {}
            },
            UiEventAction::Preflight(PreflightAction::SelectStartState(st)) => {
                self.settings.last_start_state = st.into();
            }
            UiEventAction::FirstRun(act) => match act {
                FirstRunAction::EnterHangar => {
                    self.settings.first_run_completed = true;
                }
                FirstRunAction::StartDefaultFlight => {
                    self.settings.first_run_completed = true;
                    if self.world.as_ref().is_some_and(|w| w.airport.icao != START_AIRPORT)
                        && let Err(error) = self.fly_at_mode(START_AIRPORT, "19", self.weather, false, false)
                    {
                        log::error!("first-run launch at {START_AIRPORT} failed: {error:#}");
                    }
                }
                FirstRunAction::DismissNotice => {
                    self.quarantine_notice = None;
                }
                FirstRunAction::OpenControls => {}
            },
            _ => {}
        }
    }

    /// The cockpit control under window point `cursor`, when flying from the cockpit and neither
    /// overlay is in the way.
    fn control_under(&self, cursor: (f64, f64)) -> Option<&vfs_model::Interaction> {
        let (window, cockpit) = (self.window.as_ref()?, self.cockpit.as_ref()?);
        if !self.in_cockpit || self.over_overlay() {
            return None;
        }
        let size = window.inner_size();
        cockpit.control_at(self.look, cursor, (f64::from(size.width), f64::from(size.height)))
    }

    fn action(&mut self, action: Action) {
        match action {
            Action::Pause => {
                if let Some(flight) = &self.flight
                    && !self.waiting_for_terrain
                {
                    flight.set_held(!flight.held());
                }
            }
            Action::Camera if self.in_cockpit => {
                self.in_cockpit = false;
                self.let_go();
            }
            Action::Camera => self.chase.next_distance(),
            Action::Panel => log::info!("the instrument panel is not native yet"),
            Action::Flaps => {}
        }
    }

    /// Flies one frame: reads input, hands it to the simulation and draws the latest state.
    /// Returns what the developer overlay asked for.
    fn frame(&mut self) -> Result<Vec<dev::Request>> {
        let now = Instant::now();
        let dt = self.last_frame.map_or(1.0 / 60.0, |last| (now - last).as_secs_f64().min(0.25));
        self.last_frame = Some(now);
        let (Some(window), Some(gpu), Some(presenter), Some(renderer), Some(world), Some(flight)) =
            (&self.window, &self.gpu, &mut self.presenter, &mut self.renderer, &mut self.world, &self.flight)
        else {
            return Ok(Vec::new());
        };
        if let Some(failure) = flight::stop(&mut self.stopped, flight.failure()) {
            log::error!("simulation stopped: {failure}");
        }
        // A stopped flight is as still as a held one: no sound, and the pause menu's audio rule.
        let held = flight.held() || self.stopped.is_some();
        if let Some(controls) = flight.take_over() {
            self.input.set_base(controls);
        }
        let pad = self.controllers.as_ref().and_then(Controllers::pad);
        if let Some(grip) = &mut self.grip {
            grip.tick(dt, &mut self.input);
        }
        flight.set_controls(self.input.poll(dt, pad.as_ref()));
        let Some((snapshot, pause)) = flight.published() else { return Ok(Vec::new()) };
        let s = &snapshot.sensors;
        let display_utc = s.utc + self.utc_offset_ms;
        world.update(
            Some([s.location.lat, s.location.lon, s.track * DEG, s.ground_speed]),
            self.scenery.as_ref().map_or(&[], scenery::Scenery::ground),
        );
        if self.season == dev::Season::Auto {
            renderer.set_season(Some(self.season.day_of_year(display_utc)));
        }
        if let Some(maps) = &mut self.snow_maps
            && let Some(map) = maps.update(self.season.snow_date(display_utc), s.location.lat, s.location.lon)
        {
            renderer.set_snow_map(map);
        }
        if let Some(scenery) = &mut self.scenery {
            if self.season == dev::Season::Auto {
                scenery.set_day_of_year(self.season.day_of_year(display_utc));
            }
            scenery.update(
                s.location,
                s.track * DEG,
                s.ground_speed,
                !world.settled(),
                self.pavement.as_mut(),
                &mut world.data,
            );
        }
        // A generated layout goes in only while the flight is held before its start, and is drawn
        // from then on.
        let runways = self.runways.as_ref();
        if let Some(load) = &mut self.pavement
            && load.install(self.waiting_for_terrain, |layout, drawn| {
                let paint = pavement::PAINT_AND_LIGHTS;
                let plan = vfs_airport::TaxiwayPlan::generated(&world.airport, drawn, paint);
                world.install_pavement(layout)?;
                if let Some(runways) = runways {
                    runways.set_taxiways(&world.airport.icao, plan);
                }
                Ok(())
            })
        {
            // Laid again on the surface with the layout at once.
            self.runways_laid = None;
            if let Some((credits, snow)) = &self.credits {
                credits.lock().unwrap_or_else(std::sync::PoisonError::into_inner).set_lines(window_credits(
                    self.scenery.is_some(),
                    *snow,
                    true,
                ));
            }
        }
        let loading = self.opened.map_or(Duration::ZERO, |at| at.elapsed());
        let pavement_settled = self.pavement.as_ref().is_none_or(pavement::PavementLoad::settled);
        let mut just_released = false;
        if self.waiting_for_terrain && may_start(world, &snapshot, loading, pavement_settled) {
            self.waiting_for_terrain = false;
            let pavement = self.pavement.as_ref();
            if let Some(notice) = pavement.and_then(pavement::PavementLoad::notice) {
                log::warn!("{notice}");
            }
            // The last frame the pavement above could go in: from here on it's what the flight has.
            if let (Some(kit), Some(gpu)) = (&mut self.kit, &self.gpu)
                && kit.place(
                    gpu,
                    renderer,
                    kit::assets_root_for(&world.airport.icao),
                    &world.airport,
                    pavement,
                )
            {
                exclude_kit(self.scenery.as_ref(), kit, &world.airport);
            }
            flight.release();
            if self.ui.as_mut().is_some_and(ui::UiController::terrain_released_under_modal) {
                flight.set_held(true);
            }
            just_released = true;
        }
        if let Some(kit) = self.kit.as_mut().and_then(kit::WindowKit::kit_mut) {
            kit.update(
                &world.airport,
                world.terrain().snapshot(),
                sun::direction_ecef(display_utc),
                self.weather.wind_direction,
                s.time,
                just_released,
            );
        }
        if let Some(model) = &self.model {
            let pose = BodyTransform::from_snapshot(&snapshot);
            model.set_pose(pose);
            renderer.set_shadow_focus(Some(shadow_focus(&snapshot)));
            renderer.set_lamps(&lights::beams(
                &snapshot,
                &flight.aircraft,
                &pose,
                model.centre_of(lights::LANDING_LENS),
                model.centre_of(lights::TAXI_LENS),
                self.cockpit.as_ref().and_then(cockpit::Cockpit::glareshield_strip),
            ));
            renderer.set_clouds(cloud_layer(&self.weather, world.airport.elevation, s.location, self.cirrus));
            renderer.set_sidereal_angle(sun::sidereal_angle(display_utc));
            renderer.set_moon(Some(DVec3::from(sun::moon_ecef(display_utc))));
            let (seen, top) = haze(&self.weather, self.weather.visibility, world.airport.elevation);
            renderer.set_visibility(seen, top);
            renderer.set_surface_wind(
                wind_ecef(self.weather.wind_direction, self.weather.wind_speed, s.location).as_vec3(),
            );
            // Streamed tiles publish new surfaces often; relaying the runways every few seconds keeps
            // them on the ground without rebuilding them every frame.
            if let Some(runways) = &self.runways
                && self.runways_laid.is_none_or(|at| at.elapsed() > Duration::from_secs(2))
            {
                runways.set_surface(world.terrain().snapshot());
                self.runways_laid = Some(Instant::now());
            }
            let aircraft = &flight.aircraft;
            self.joints.step_from_snapshot(
                &snapshot,
                aircraft,
                dt as f32,
                &mut self.propeller,
                &mut self.wheels,
            );
            model.set_joints(self.joints.clone());
            model.set_visibility(cockpit::exterior_visibility(self.in_cockpit));
            model.set_emission(lights::exterior(&snapshot, &flight.aircraft));
            model.set_propeller_blur(propeller_blur(snapshot.sensors.rpm));
            let ws = windshield_rain(snapshot.sensors.ias, snapshot.sensors.rpm, self.in_cockpit);
            let falling = renderer.rain();
            let surface_rain =
                self.windshield_wetness.step(falling, ws.airspeed_mps, ws.slipstream_mps, dt as f32);
            renderer.set_surface_rain(Some(surface_rain));
            model.set_windshield_rain(ws);
            model.set_windshield_drying(self.windshield_wetness.drying(falling));
        }
        if let Some(cockpit) = &mut self.cockpit {
            cockpit.refuse_lines(flight.no_lines());
            cockpit.guard(flight.guarded());
            let asked = cockpit.update(gpu, &snapshot, &flight.aircraft, &self.joints, dt, self.in_cockpit);
            asked.into_iter().for_each(|press| flight.send(flight::Command::Press(press)));
        }
        if let Some(tooltip) = &self.tooltip {
            let size = window.inner_size();
            let over_overlay = self.dev.as_ref().is_some_and(dev::DevOverlay::wants_pointer)
                || self.ui.as_ref().is_some_and(|u| u.handle.wants_pointer());
            let pointed = self.cursor.filter(|_| self.in_cockpit && !self.looking && !over_overlay);
            let held = (self.grip.as_ref().map(cockpit::Grip::interaction))
                .or_else(|| self.cockpit.as_ref()?.held_on_panel());
            let control = held.or_else(|| {
                pointed.zip(self.cockpit.as_ref()).and_then(|(cursor, cockpit)| {
                    let size = (f64::from(size.width), f64::from(size.height));
                    cockpit.control_at(self.look, cursor, size)
                })
            });
            let text = control.map(|control| {
                if let Some(says) = self.cockpit.as_ref().and_then(|c| c.describe_panel(control)) {
                    return says;
                }
                let wiring = cockpit::Wiring::of(&flight.aircraft, Some(&snapshot));
                cockpit::describe(
                    control,
                    &flight::canonical(snapshot.controls, &flight.aircraft),
                    flight.aircraft.limits.flaps,
                    wiring,
                )
            });
            tooltip.show(text.as_deref(), pointed.unwrap_or_default());
        }
        let mut ui_requests = Vec::new();
        if let Some(ui) = &self.ui {
            let current_shown = dev::Shown {
                weather: self.weather,
                wetness: renderer.wetness(),
                rain: renderer.rain(),
                snow: renderer.snow(),
                snow_cover: renderer.snow_cover(),
                cirrus: self.cirrus,
            };
            let (metar_reqs, metar_changed) = self.ui_metar.poll(&world.airport, current_shown, now);
            ui_requests.extend(metar_reqs);
            if metar_changed {
                ui.handle.set_weather_metar_status(
                    self.ui_metar.last_raw.clone(),
                    self.ui_metar.last_observed.clone(),
                    self.ui_metar.last_error.clone(),
                );
            }
            ui.handle.tick(dt as f32);
            ui.sync_camera(self.in_cockpit);
            ui.sync_pad_telemetry(pad.as_ref(), &self.input.mapping);
            let summary = ui::LiveFlightSummary::from_live_at_utc(
                &snapshot,
                display_utc,
                &world.airport,
                &self.active_runway,
                &self.weather,
                &flight.aircraft,
                self.start.cold,
                self.start.on_runway,
            );
            ui.sync_live_screens(
                summary,
                &world.airport,
                &self.active_runway,
                self.start.cold,
                self.start.on_runway,
                &flight.aircraft,
            );
            let live_draft = ui::weather_draft_from_live(
                &self.weather,
                self.cirrus,
                renderer.rain(),
                renderer.snow(),
                renderer.wetness(),
                renderer.snow_cover(),
            );
            let live_mins = ui::utc_minutes_from_ms(display_utc);
            let live_season = ui::dev_to_season(self.season);
            let live_metar = self.ui_metar.is_live();
            ui.handle.set_weather_sheet_state(live_metar, live_draft, live_mins, live_season);
            let snow_flag = self.season.snow_date(display_utc).is_some();
            let generated_pavement =
                self.pavement.as_ref().and_then(pavement::PavementLoad::installed).is_some();
            let live_attr = ui::ui_attribution_lines(window_credits(
                self.scenery.is_some(),
                snow_flag,
                generated_pavement,
            ));
            ui.handle.with_graphics_mut(|g| {
                let mut gs = g.state().clone();
                gs.render_scale = renderer.render_scale();
                gs.sharpen = renderer.upscale_sharpening();
                gs.reflections = renderer.reflections();
                gs.audio_muted = ui.muted;
                gs.cache_clear_scheduled = self.settings.clear_cache_on_next_launch;
                gs.attribution_lines = live_attr.clone();
                if &gs != g.state() {
                    g.set_state(gs);
                }
            });
            let pavement_notice = (!self.waiting_for_terrain)
                .then(|| self.pavement.as_ref().and_then(pavement::PavementLoad::notice))
                .flatten();
            ui.handle.set_pavement_notice(pavement_notice);
            let (terrain, at) = (world.terrain(), &snapshot.sensors.location);
            let waiting = data_status::Waiting::of(
                self.waiting_for_terrain,
                || terrain.snapshot().ready(at.lat, at.lon),
                held,
                snapshot.paused,
                pause.as_ref(),
            );
            let (words, stays) = world.data.notice(waiting, Instant::now()).unzip();
            ui.handle.set_data_notice(words, stays == Some(true));
            if let Some(p) = &pad {
                let device = p.name.clone();
                if ui.handle.screen() == vfs_ui::UiScreen::FirstRun {
                    let cache_label = locations::get().cache.as_deref().map_or_else(
                        || "Disabled (checkout default)".to_owned(),
                        |root| root.display().to_string(),
                    );
                    let snow_flag = self.season.snow_date(display_utc).is_some();
                    let generated =
                        self.pavement.as_ref().and_then(pavement::PavementLoad::installed).is_some();
                    let attr = ui::ui_attribution_lines(window_credits(
                        self.scenery.is_some(),
                        snow_flag,
                        generated,
                    ));
                    ui.handle.set_first_run_info(cache_label, Some(device), attr);
                }
            }
        }
        let status = flight::title_status(
            flight::status(self.waiting_for_terrain, flight.held(), &snapshot, pause.as_ref()),
            self.stopped.as_deref(),
        );
        let model = flight::model_label(&flight.aircraft);
        window.set_title(&readout(&snapshot, &self.input.device, &status, model));
        if let Some(speaker) = &self.speaker {
            let listener = if self.in_cockpit { Listener::Cabin } else { Listener::Exterior };
            let active =
                self.ui.as_ref().map_or(!self.waiting_for_terrain && !held && !snapshot.paused, |u| {
                    u.audio_active(self.waiting_for_terrain, held, snapshot.paused)
                });
            let radio = self.cockpit.as_ref().map(cockpit::Cockpit::radio).unwrap_or_default();
            let cue = Cue::from_snapshot(&snapshot, &flight.aircraft, listener, active);
            speaker.set(Cue { radio, ..cue });
        }
        let mut requests = match &mut self.dev {
            Some(dev) => {
                dev.record(&snapshot);
                let view = dev::View {
                    snapshot: &snapshot,
                    aircraft: &flight.aircraft,
                    airport: &world.airport,
                    status: status.trim_start_matches(" - "),
                    notice: flight.notice().or_else(|| {
                        // A flight under way without its generated layout says so.
                        (!self.waiting_for_terrain)
                            .then(|| self.pavement.as_ref().and_then(pavement::PavementLoad::notice))
                            .flatten()
                    }),
                    data: world.data.line(),
                    device: &self.input.device,
                    pad: pad.as_ref(),
                    elevation_pending: world.elevation_pending,
                    terrain_pending: world.link.pending(),
                    frame_seconds: dt,
                    model: self.model.as_ref().map_or(ModelStatus::Idle, ModelController::status),
                    model_missing: self.model_missing.as_deref(),
                    buildings: self.scenery.as_ref().map(scenery::Scenery::summary),
                    render: dev::Render {
                        scale: renderer.render_scale(),
                        size: renderer.render_size(),
                        output: presenter.size(),
                        sharpen: renderer.upscale_sharpening(),
                        reflections: renderer.reflections(),
                        timing: self.gpu_timing,
                        times: &self.gpu_times,
                    },
                    ground: flight.ground(),
                    courses: self.cockpit.as_ref().map(|c| c.says_courses(&snapshot.autopilot)),
                };
                dev.run(Some(window), &view, &mut self.input.mapping)
            }
            None => Vec::new(),
        };
        requests.extend(ui_requests);
        let camera = if self.in_cockpit {
            self.look.head = self.head.step(&snapshot, dt);
            self.look.inputs_at(&snapshot, display_utc, dt as f32)
        } else {
            self.chase.inputs_at(&snapshot, display_utc, dt as f32)
        };
        if let Some(height) = self.render_height {
            // Unchanged scales cost nothing; a resized window gets a new one.
            renderer.set_render_scale(gpu, scale_for_height(height, presenter.size().1));
        }
        if let Some(checked) = &mut self.hot_shaders
            && checked.elapsed() >= SHADER_POLL
        {
            *checked = Instant::now();
            report_reloads(renderer.reload(gpu), self.dev.as_mut());
        }
        presenter.render(gpu, renderer, &camera)?;
        if let (Some(smoke), Some(ui)) = (&self.smoke, &self.ui) {
            self.smoke_quit |= smoke.presented(&format!("{:?}", ui.handle.screen()));
        }
        // Settings that changed this frame are saved, at most once a second (m8-settings.md).
        if let Some(store) = &mut self.store
            && let Some(notice) = store.changed(&self.settings, Instant::now())
        {
            if let Some(ui) = &self.ui {
                ui.handle.set_quarantine_notice(Some(notice.clone()));
            }
            self.quarantine_notice = Some(notice);
        }
        if self.gpu_timing
            && let Some(times) = renderer.poll_gpu_times(gpu)
        {
            average(&mut self.gpu_times, times);
        }
        window.request_redraw();
        Ok(requests)
    }
}

/// Running averages of pass times, over about a second at 60 frames a second. A frame whose
/// passes differ, as when the aircraft shadow comes or goes, starts them again.
fn average(averages: &mut Vec<(&'static str, f64)>, times: Vec<(&'static str, f64)>) {
    const KEEP: f64 = 0.95;
    let same = averages.len() == times.len() && averages.iter().zip(&times).all(|(a, t)| a.0 == t.0);
    if !same {
        *averages = times;
        return;
    }
    for (average, (_, ms)) in averages.iter_mut().zip(times) {
        average.1 = average.1 * KEEP + ms * (1.0 - KEEP);
    }
}

/// Logs what a round of shader hot reload did, and shows the last of it in the dev overlay.
fn report_reloads(reloads: vfs_render::Reloads, dev: Option<&mut dev::DevOverlay>) {
    let mut message = None;
    if !reloads.rebuilt.is_empty() {
        log::info!("shaders rebuilt: {}", reloads.rebuilt.join(", "));
        message = Some(format!("Shaders rebuilt: {}", reloads.rebuilt.join(", ")));
    }
    for (label, error) in &reloads.failed {
        log::error!("shader {label} kept its last pipeline: {error}");
        let first = error.lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
        message = Some(format!("Shader {label} kept its last pipeline: {first}"));
    }
    if let (Some(message), Some(dev)) = (message, dev) {
        dev.report(message);
    }
}

impl ApplicationHandler for Shell {
    /// A clean quit saves the settings' last value; a failure is logged by the store.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(store) = &mut self.store {
            let _ = store.quit(&self.settings);
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none()
            && let Err(error) = self.open(event_loop)
        {
            self.fail(event_loop, error);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        // Let go of a held cockpit control first, whatever the view or the overlay does with the
        // release.
        if let WindowEvent::MouseInput { button: MouseButton::Left, state: ElementState::Released, .. } =
            event
        {
            if let Some(cockpit) = &mut self.cockpit {
                cockpit.release_panel();
            }
            if let Some(grip) = self.grip.take() {
                grip.release(&mut self.input);
            }
        }
        if let (Some(dev), Some(window)) = (&mut self.dev, &self.window)
            && dev.on_window_event(window, &event)
        {
            return;
        }
        // Backquote always toggles the developer overlay, even over a product UI modal.
        if let WindowEvent::KeyboardInput {
            event: KeyEvent { physical_key: PhysicalKey::Code(KeyCode::Backquote), state, repeat, .. },
            ..
        } = &event
        {
            if let Some(dev) = &mut self.dev
                && *state == ElementState::Pressed
                && !*repeat
            {
                dev.open = !dev.open;
            }
            return;
        }
        if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = &event {
            if let Some(tooltip) = &self.tooltip {
                tooltip.set_scale_factor(*scale_factor);
            }
            if let Some(ui) = &self.ui {
                ui.handle.set_scale_factor(*scale_factor);
            }
            return;
        }
        let ui_consumed = if let Some(ui) = &mut self.ui
            && !matches!(
                event,
                WindowEvent::CloseRequested
                    | WindowEvent::Resized(_)
                    | WindowEvent::Focused(_)
                    | WindowEvent::RedrawRequested
            ) {
            let currently_held = self.flight.as_ref().is_some_and(flight::Flight::held);
            let route = ui.route_event(&event, currently_held, self.waiting_for_terrain);
            if let Some(hold) = route.modal_hold {
                if hold {
                    self.input.release_all();
                    self.let_go();
                }
                if let Some(flight) = &self.flight {
                    flight.set_held(hold);
                }
            }
            if let Some(action) = route.action {
                self.handle_ui_action(event_loop, action);
            }
            route.consumed
        } else {
            false
        };
        if ui_consumed {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let (Some(gpu), Some(presenter)) = (&self.gpu, &mut self.presenter) {
                    presenter.resize(gpu, size.width, size.height);
                }
            }
            WindowEvent::Focused(false) => {
                self.input.release_all();
                self.let_go();
            }
            WindowEvent::ModifiersChanged(modifiers) => self.fine = modifiers.state().shift_key(),
            WindowEvent::MouseInput { button, state, .. } => {
                let pressed = state == ElementState::Pressed && !self.over_overlay();
                match button {
                    MouseButton::Left if self.in_cockpit => {
                        if let Some(grip) = self.grip.take() {
                            grip.release(&mut self.input);
                        }
                        if pressed
                            && let Some(cursor) = self.cursor
                            && let Some(control) = self.control_under(cursor).cloned()
                        {
                            let pressed = (self.cockpit.as_mut())
                                .map_or(Pressed::Elsewhere, |cockpit| cockpit.press_panel(&control, cursor));
                            match pressed {
                                Pressed::Panel => {}
                                Pressed::DirectTo => self.ask_direct_to(),
                                Pressed::Elsewhere => {
                                    let wiring = wiring(self.flight.as_ref());
                                    self.grip = Grip::take(&control, &mut self.input, cursor, wiring);
                                }
                            }
                        }
                    }
                    MouseButton::Left => self.chase.dragging = pressed,
                    MouseButton::Right => self.looking = pressed && self.in_cockpit,
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => f64::from(lines),
                    MouseScrollDelta::PixelDelta(pixels) => {
                        self.wheel += pixels.y / WHEEL_NOTCH_PIXELS;
                        let whole = self.wheel.trunc();
                        self.wheel -= whole;
                        whole
                    }
                };
                if let (true, None, Some(cursor)) = (self.in_cockpit, &self.grip, self.cursor)
                    && notches != 0.0
                    && let Some(control) = self.control_under(cursor).cloned()
                {
                    let on_panel = (self.cockpit.as_mut())
                        .is_some_and(|cockpit| cockpit.scroll_panel(&control, notches, self.fine));
                    if !on_panel {
                        let wiring = wiring(self.flight.as_ref());
                        cockpit::scroll(&control, notches, self.fine, &mut self.input, wiring);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let (true, Some((x, y))) = (self.looking, self.cursor) {
                    self.look.turn(position.x - x, position.y - y);
                }
                let height = self.window.as_ref().map_or(1.0, |window| f64::from(window.inner_size().height));
                if let Some(grip) = &mut self.grip {
                    grip.drag((position.x, position.y), height, self.fine, &mut self.input);
                }
                if let Some(cockpit) = &mut self.cockpit {
                    cockpit.drag_panel((position.x, position.y), self.fine);
                }
                self.cursor = Some((position.x, position.y));
                self.chase.cursor_moved(position.x, position.y);
            }
            WindowEvent::CursorLeft { .. } => self.cursor = None,
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code @ (KeyCode::F1 | KeyCode::F2)),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => {
                self.set_cockpit_view(code == KeyCode::F1);
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state, repeat, .. },
                ..
            } => {
                if let Some(key) = keys::flight_key(code)
                    && let Some(action) = self.input.key(key, state == ElementState::Pressed, repeat)
                {
                    self.action(action);
                }
            }
            WindowEvent::RedrawRequested => match self.frame() {
                Ok(requests) => {
                    for request in requests {
                        self.request(request);
                    }
                    // The windowed smoke leaves as closing the window does.
                    if std::mem::take(&mut self.smoke_quit) {
                        event_loop.exit();
                    }
                }
                Err(error) => self.fail(event_loop, error),
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {

    /// `--capture-airport`'s `--view` reads a name and five numbers in degrees and metres, and
    /// refuses a name that couldn't name a file and numbers out of range.
    #[test]
    fn a_view_reads_its_name_place_and_look() {
        let v = super::View::parse("longfellow:42.3595,-71.0760,15,25,-4").unwrap();
        assert_eq!(v.name, "longfellow");
        assert!(
            (v.at[0] - 42.3595_f64.to_radians()).abs() < 1e-12
                && (v.at[1] + 71.076_f64.to_radians()).abs() < 1e-12
        );
        assert!((v.heading - 15_f64.to_radians()).abs() < 1e-12 && v.eye_m == 25.0);
        assert!((v.pitch + 4_f32.to_radians()).abs() < 1e-6);
        for bad in [
            "",
            "no-numbers",
            "x:1,2,3,4",
            "x:1,2,3,4,5,6",
            "../up:42,-71,0,25,0",
            "x:91,-71,0,25,0",
            "x:42,-71,0,0,0",
            "x:42,-71,NaN,25,0",
            "x:42,-71,0,25,-95",
        ] {
            assert!(super::View::parse(bad).is_err(), "{bad}");
        }
    }

    /// The credits name every data source drawn, WorldCover's land cover among them, its line in
    /// two as its terms word it.
    #[test]
    fn the_credits_name_the_land_cover() {
        for buildings in [true, false] {
            let lines = credits(buildings, false);
            assert!(lines.iter().any(|l| l == "Land cover: © ESA WorldCover project 2021"), "{lines:?}");
            assert!(lines.iter().any(|l| l.starts_with("Contains modified Copernicus Sentinel data (2021)")));
            assert!(!lines.iter().any(|l| l.starts_with("Snow cover")), "no snow map, no credit: {lines:?}");
        }
        let lines = credits(true, true);
        assert_eq!(
            lines.last().map(String::as_str),
            Some("Snow cover: US National Ice Center (IMS), via NSIDC")
        );
    }

    /// Gate W9 of m8-real-windsocks.md: the windsocks are OpenStreetMap's, from the app's own file,
    /// so it's credited whatever came from the network.
    #[test]
    fn openstreetmap_is_credited_with_and_without_the_network() {
        for case in 0..8 {
            let [buildings, snow, generated] = [1, 2, 4].map(|bit| case & bit != 0);
            for lines in [credits(buildings, snow), window_credits(buildings, snow, generated)] {
                let named = |line: &&String| {
                    line.contains("© OpenStreetMap contributors")
                        && line.contains("openstreetmap.org/copyright")
                };
                assert!(lines.iter().any(|line| named(&line)), "{lines:?}");
            }
        }
    }

    /// The window credits the pavement's database once a layout generated from the streamed tiles
    /// is installed, beside the tiles' own line, and only once (`docs/design/m8-pavement.md`,
    /// "Credit"); before that, and in every capture, the lines are `credits`' own.
    #[test]
    fn a_generated_layout_adds_the_pavement_credit_to_the_window() {
        let pavement = vfs_world::pavement::ATTRIBUTION;
        for snow in [false, true] {
            for buildings in [true, false] {
                assert_eq!(window_credits(buildings, snow, false), credits(buildings, snow));
            }
            let plain = credits(true, snow);
            assert!(!plain.iter().any(|l| l == pavement), "{plain:?}");
            let lines = window_credits(true, snow, true);
            assert_eq!(lines.len(), plain.len() + 1);
            assert_eq!(lines[..2], plain[..2], "imagery, then the tiles' credit");
            assert_eq!(lines[2], pavement);
            assert_eq!(lines[3..], plain[2..]);
            // Without buildings `credits` already carries the line: it isn't doubled.
            let bare = window_credits(false, snow, true);
            assert_eq!(bare.iter().filter(|l| *l == pavement).count(), 1, "{bare:?}");
        }
    }

    /// A capture takes a view after some twenty fast frames with nothing pending, as before, or
    /// three slow ones; anything pending starts the count again.
    #[test]
    fn a_view_is_quiet_after_a_time_and_a_few_frames() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut fast = Quiet::default();
        let frames = (0..40).map(|i| fast.frame(true, at(i * 40))).position(|done| done);
        assert_eq!(frames, Some(20), "the twentieth 40 ms frame after the first");
        let mut slow = Quiet::default();
        assert!(!slow.frame(true, at(0)) && !slow.frame(true, at(3000)));
        assert!(slow.frame(true, at(6000)), "the third frame of seconds");
        let mut broken = Quiet::default();
        assert!(!broken.frame(true, at(0)) && !broken.frame(true, at(3000)));
        assert!(!broken.frame(false, at(6000)));
        assert!(!broken.frame(true, at(9000)) && !broken.frame(true, at(12000)));
        assert!(broken.frame(true, at(15000)));
        assert_eq!(broken.frames, 3);
    }

    /// A US report of 10 statute miles is clear air; 3 miles hazes; the layer stops at a low cloud
    /// base.
    #[test]
    fn ten_statute_miles_is_clear_air() {
        let weather = Weather { cloud_coverage: 0.0, ..Weather::default() };
        assert_eq!(haze(&weather, 10.0 * 1_609.344, 2_000.0), (50_000.0, 3_000.0));
        assert_eq!(haze(&weather, 3.0 * 1_609.344, 2_000.0).0, (3.0 * 1_609.344) as f32);
        let low = Weather { cloud_coverage: 1.0, cloud_base: 300.0, ..Weather::default() };
        assert_eq!(haze(&low, 5_000.0, 2_000.0), (5_000.0, 2_300.0));
    }
    use super::*;

    /// A command line, split at its spaces.
    fn args(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    /// The tests run from a checkout.
    const CHECKOUT: locations::Install = locations::Install::Checkout;

    /// The three install kinds, as part 1's tests spell them.
    fn installs() -> [(&'static str, locations::Install); 3] {
        [
            (
                "bundle",
                locations::Install::Bundle {
                    app: "/Applications/VectorFS.app".into(),
                    resources: "/Applications/VectorFS.app/Contents/Resources".into(),
                },
            ),
            ("portable", locations::Install::Portable { root: "/opt/VectorFS".into() }),
            ("checkout", CHECKOUT),
        ]
    }

    /// m8-ui-default.md's table: each command line, and whether the UI is on in a bundle, a
    /// portable folder and a checkout.
    fn ui_table() -> Vec<(String, [bool; 3])> {
        let mut table: Vec<(String, [bool; 3])> = vec![
            ("vectorfs".into(), [true, true, false]),
            ("vectorfs --ui".into(), [true, true, true]),
            ("vectorfs --no-ui".into(), [false, false, false]),
            ("vectorfs --ui --no-ui".into(), [true, true, true]),
            ("vectorfs --no-ui --ui".into(), [true, true, true]),
            ("vectorfs --smoke-window".into(), [true, true, true]),
            ("vectorfs --dev".into(), [true, true, false]),
            ("vectorfs --dev --no-ui".into(), [false, false, false]),
            ("vectorfs --airport KBOS --mute".into(), [true, true, false]),
        ];
        for flag in HEADLESS {
            table.push((format!("vectorfs {flag} out"), [false; 3]));
            table.push((format!("vectorfs --ui {flag} out"), [false; 3]));
        }
        table
    }

    /// m8-ui-default.md, gate 1: the UI is on by default in a bundle or portable folder and off
    /// in a checkout; `--ui` wins over `--no-ui`; a headless run never draws it. The log line
    /// says why.
    #[test]
    fn ui_default_gate_1_the_decision() {
        for (line, expected) in ui_table() {
            for ((kind, install), on) in installs().iter().zip(expected) {
                assert_eq!(ui_decision(install, &args(&line)).0, on, "{kind}: {line}");
                assert_eq!(Start::from_args(&args(&line), install).ui, on, "{kind}: {line}");
            }
        }
        let [bundle, portable, checkout] = installs().map(|(_, install)| install);
        let why = |install: &locations::Install, line: &str| ui_decision(install, &args(line)).1;
        assert_eq!(why(&bundle, "vectorfs"), "the packaged default");
        assert_eq!(why(&portable, "vectorfs"), "the packaged default");
        assert_eq!(why(&checkout, "vectorfs"), "a checkout");
        assert_eq!(why(&bundle, "vectorfs --no-ui"), "--no-ui");
        assert_eq!(why(&checkout, "vectorfs --ui --no-ui"), "--ui");
        assert_eq!(why(&checkout, "vectorfs --smoke-window"), "--smoke-window");
        assert_eq!(why(&bundle, "vectorfs --smoke"), "a headless run");
    }

    /// m8-ui-default.md, gate 2 (settings gate 9 restated): a launch keeps its settings exactly
    /// when the UI is on and the run isn't headless, over the same table.
    #[test]
    fn ui_default_gate_2_settings_follow_the_ui() {
        for (line, expected) in ui_table() {
            let headless = HEADLESS.iter().any(|flag| args(&line).iter().any(|arg| arg == flag));
            for ((kind, install), on) in installs().iter().zip(expected) {
                assert_eq!(keeps_settings(install, &args(&line)), on && !headless, "{kind}: {line}");
            }
        }
    }

    /// m8-settings.md, gate 9: settings are kept for the product UI's windowed launches, and
    /// never without `--ui` or for a headless run. In a checkout, as gate 9 was written.
    #[test]
    fn gate_9_settings_are_kept_under_ui_only() {
        let keeps = |line: &str| keeps_settings(&CHECKOUT, &args(line));
        assert!(keeps("vectorfs --ui"));
        assert!(keeps("vectorfs --smoke-window"));
        assert!(keeps("vectorfs --ui --airport KBOS --mute"));
        for line in [
            "vectorfs",
            "vectorfs --dev",
            "vectorfs --airport KBOS",
            "vectorfs --ui --smoke",
            "vectorfs --ui --capture-sky out",
            "vectorfs --ui --capture-terrain out",
            "vectorfs --ui --capture-airport out --view x",
            "vectorfs --ui --bench-suite out",
            "vectorfs --capture-flight out --ui",
        ] {
            assert!(!keeps(line), "{line}");
        }
    }

    /// m8-settings.md, gate 10: a relaunch comes back with the first run completed, the preset,
    /// the mute and the last flight as they were left. Its first flight is the last one unless a
    /// flag names the start ("Step 2's reading of the last flight").
    #[test]
    fn gate_10_a_relaunch_comes_back_as_it_was_left() {
        use settings::{PresetChoice, StartState, UiSettings};
        let config = std::env::temp_dir().join(format!("vfs-relaunch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&config);
        let open = || settings_store::Store::<UiSettings>::open(Some(&config), std::time::SystemTime::now());
        let (mut store, first) = open();
        assert_eq!(first.settings, UiSettings::default(), "the first launch has the defaults");

        // A session: the first run done, Performance chosen, muted, and a flight started ready
        // on KBOS 22R.
        let performance = presets::values(presets::Preset::Performance);
        let presets::RenderSize::Scale(scale) = performance.render else { panic!("a scale") };
        let left = UiSettings {
            first_run_completed: true,
            preset: PresetChoice::Performance,
            render_scale: scale,
            sharpen: performance.sharpen,
            reflections: performance.reflections,
            audio_muted: true,
            last_airport: "KBOS".into(),
            last_runway: "22R".into(),
            last_start_state: StartState::RunwayReady,
            ..first.settings.clone()
        };
        assert_eq!(store.quit(&left), None);
        let (_, again) = open();
        assert_eq!(again, settings_store::Opened { settings: left.clone(), notice: None });
        let saved = &again.settings;

        assert_eq!(ui::initial_ui_screen(saved.first_run_completed, false), vfs_ui::UiScreen::InFlight);
        assert_eq!(presets::startup(Some(saved.saved_graphics()), presets::Flags::default()), performance);
        assert!(Start::from_args(&args("vectorfs --ui"), &CHECKOUT).muted(saved));

        let start_after = |line: &str, saved: &UiSettings| {
            let line = args(line);
            let mut start = Start::from_args(&line, &CHECKOUT);
            start.resume(&line, saved);
            (start.airport, start.runway, start.cold, start.on_runway)
        };
        assert_eq!(start_after("vectorfs --ui", saved), ("KBOS".into(), Some("22R".into()), false, true));
        // A flag names the start: the flags', as today.
        for line in
            ["vectorfs --ui --airport KJAC", "vectorfs --ui --runway 01", "vectorfs --ui --cold-and-dark"]
        {
            let today = Start::from_args(&args(line), &CHECKOUT);
            assert_eq!(
                start_after(line, saved),
                (today.airport, today.runway, today.cold, today.on_runway),
                "{line}"
            );
        }
        // Not in the table: the default start. No such runway: the airport's default.
        let unknown = UiSettings { last_airport: "ZZZZ".into(), ..left.clone() };
        assert_eq!(start_after("vectorfs --ui", &unknown), (START_AIRPORT.into(), None, false, false));
        let no_runway = UiSettings { last_runway: "99".into(), ..left.clone() };
        assert_eq!(start_after("vectorfs --ui", &no_runway), ("KBOS".into(), None, false, true));

        // A resumed start that fails is flown on final; a flag's start, or a final, isn't.
        let falls_back = |line: &str, saved: &UiSettings| {
            let line = args(line);
            let mut start = Start::from_args(&line, &CHECKOUT);
            start.resume(&line, saved);
            start.falls_back_to_final()
        };
        assert!(falls_back("vectorfs --ui", saved), "runway ready");
        let cold = UiSettings { last_start_state: StartState::RampColdAndDark, ..left.clone() };
        assert!(falls_back("vectorfs --ui", &cold), "cold and dark");
        let final_approach = UiSettings { last_start_state: StartState::FinalApproach, ..left.clone() };
        assert!(!falls_back("vectorfs --ui", &final_approach), "final");
        assert!(!falls_back("vectorfs --ui --cold-and-dark", saved), "a flag's start");
        assert!(!falls_back("vectorfs --ui", &unknown), "an unknown airport's default start");
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn a_presets_height_is_followed_and_its_scale_set_once() {
        use presets::RenderSize::{Height, Scale};
        assert_eq!(render_target(Height(1080.0)), (None, Some(1080.0)), "m8-presets.md, gate 4");
        assert_eq!(render_target(Scale(0.75)), (Some(0.75), None));
    }

    #[test]
    fn a_render_height_is_a_fraction_of_the_output_height() {
        assert!((scale_for_height(1080.0, 1600) - 0.675).abs() < 1e-6);
        assert_eq!(scale_for_height(1080.0, 1080), 1.0);
        // Over 1 at a small window; the renderer keeps it to full size.
        assert!(scale_for_height(1080.0, 900) > 1.0);
        assert!(scale_for_height(1080.0, 0).is_finite());
    }

    #[test]
    fn the_bench_suite_takes_an_output_size_and_refuses_a_render_size_it_would_clamp() {
        let args = |line: &str| line.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(output_size(&args("vectorfs --bench-suite out")).unwrap(), None);
        assert_eq!(output_size(&args("vectorfs --size 2560x1440")).unwrap(), Some((2560, 1440)));
        for wrong in
            ["--size", "--size 2560", "--size 2560x", "--size 2560X1440", "--size 0x900", "--size 9000x900"]
        {
            assert!(output_size(&args(wrong)).is_err(), "{wrong}");
        }
        // Balanced, about 1080p inside, upscaled to a 1440p display; full size at 1080.
        assert_eq!(suite_scale(None, Some(1080.0), 1440).unwrap(), Some(0.75));
        assert_eq!(suite_scale(None, Some(1080.0), 1080).unwrap(), Some(1.0));
        assert_eq!(suite_scale(Some(0.67), None, 900).unwrap(), Some(0.67));
        assert_eq!(suite_scale(None, None, 900).unwrap(), None);
        // The default output is 900 high, which the renderer would quietly keep to full size.
        let taller = suite_scale(None, Some(1080.0), 900).unwrap_err().to_string();
        assert!(taller.contains("--size"), "{taller}");
        assert!(suite_scale(None, Some(400.0), 900).is_err());
        assert!(suite_scale(Some(1.2), None, 900).is_err());
        assert!(suite_scale(Some(f32::NAN), None, 900).is_err());
    }

    /// Holding the yoke with the left button, as from the cockpit.
    fn holding_the_yoke() -> Shell {
        let mut shell = Shell { in_cockpit: true, ..Shell::default() };
        let map = vfs_model::InteractionMap::trainer180();
        let mut grip =
            Grip::take(&map.nodes["yoke"], &mut shell.input, (0.0, 0.0), cockpit::Wiring::default()).unwrap();
        grip.drag((100.0, 100.0), 900.0, false, &mut shell.input);
        shell.grip = Some(grip);
        assert!(shell.input.poll(0.0, None).aileron > 0.0);
        shell
    }

    #[test]
    fn leaving_the_cockpit_with_c_lets_go_of_a_held_control() {
        let mut shell = holding_the_yoke();
        shell.action(Action::Camera);
        let controls = shell.input.poll(0.0, None);
        assert!(!shell.in_cockpit && shell.grip.is_none());
        assert_eq!((controls.aileron, controls.elevator), (0.0, 0.0), "the yoke recentres");
    }

    #[test]
    fn letting_go_recentres_the_yoke_and_stops_looking() {
        let mut shell = holding_the_yoke();
        shell.looking = true;
        shell.let_go();
        assert!(shell.grip.is_none() && !shell.looking);
        assert_eq!(shell.input.poll(0.0, None).aileron, 0.0);
    }

    /// m8-capture-fail-closed.md, gate 1(a): a view is shot with all nine contact tiles, not with
    /// none or eight.
    #[test]
    fn a_view_without_all_its_contact_tiles_is_not_shot() {
        assert!(not_shot((0, 9), None).is_some());
        assert!(not_shot((8, 9), None).is_some());
        assert_eq!(not_shot((9, 9), None), None);
        // No tile asked for is no ground known, not an empty check.
        assert!(not_shot((0, 0), None).is_some());
    }

    /// Gate 1(c): a loaded kit is placed whole, or the view isn't shot; no kit, no check.
    #[test]
    fn a_view_at_kjac_without_its_whole_kit_is_not_shot() {
        assert!(not_shot((9, 9), Some((0, 7))).is_some());
        assert!(not_shot((9, 9), Some((6, 7))).is_some());
        assert!(not_shot((9, 9), Some((0, 0))).is_some());
        assert_eq!(not_shot((9, 9), Some((7, 7))), None);
        assert_eq!(not_shot((9, 9), None), None);
    }

    /// Gate 1(d): the reason names every failed check, with its counts.
    #[test]
    fn a_view_not_shot_says_why() {
        assert_eq!(
            not_shot((0, 9), Some((0, 7))).as_deref(),
            Some(
                "0 of 9 zoom 14 elevation tiles around the view arrived; the airport's kit placed 0 of 7 structures"
            )
        );
        assert_eq!(
            not_shot((8, 9), Some((7, 7))).as_deref(),
            Some("8 of 9 zoom 14 elevation tiles around the view arrived")
        );
        assert_eq!(
            not_shot((9, 9), Some((6, 7))).as_deref(),
            Some("the airport's kit placed 6 of 7 structures")
        );
    }

    /// The flight's limit names what never arrived: the terrain's message as it was, the kit's,
    /// or both.
    #[test]
    fn a_flight_that_never_released_says_why() {
        assert_eq!(never_released(false, None), "terrain under the start never arrived");
        assert_eq!(never_released(false, Some((7, 7))), "terrain under the start never arrived");
        assert_eq!(never_released(true, Some((0, 7))), "KJAC's kit was never placed (0 of 7 structures)");
        assert_eq!(
            never_released(false, Some((0, 7))),
            "terrain under the start never arrived; KJAC's kit was never placed (0 of 7 structures)"
        );
    }
}
