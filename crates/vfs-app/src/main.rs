//! VectorFS desktop shell: owns the window, the event loop and the render device.
//! `--smoke` renders offscreen and exits, for CI machines without a display.
//!
//! The window flies the trainer from a three mile final over streamed terrain: Jackson Hole's
//! runway 19, or wherever `--airport ICAO` and `--runway ID` say. Arrow keys fly the yoke, A and D
//! the rudder, W and S the throttle, Q and E the trim, F steps the flaps and B holds the brakes.
//! Space pauses, C steps the chase camera back and dragging orbits it. A controller works the same
//! way as in the web build. Backquote shows the developer overlay, which has every control the web
//! build had.

mod dev;
mod flight;
mod sun;
mod world;

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::{DEG, FOOT, KNOT};
use vfs_core::types::{SimulationSnapshot, TerrainSampler, Weather};
use vfs_input::{Action, Controllers, Input, Key};
use vfs_model::{AircraftModelPass, BodyTransform, JointValues, ModelController};
use vfs_render::glam::DVec3;
use vfs_render::{CAPTURE_FORMAT, Exposure, FrameInputs, Gpu, Presenter, Renderer};
use vfs_terrain::Terrain;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

/// Jackson Hole, Wyoming (KJAC), degrees.
const VIEW_LAT: f64 = 43.6073;
const VIEW_LON: f64 = -110.7377;
const LOOK_RADIANS_PER_PIXEL: f64 = 0.003;
/// Airport the window's flight starts at unless `--airport` names another.
const START_AIRPORT: &str = "KJAC";
/// Distances behind the aircraft the chase camera steps through, metres.
const CHASE_DISTANCES: [f64; 3] = [14.0, 40.0, 120.0];
const CHASE_FOV_DEG: f32 = 48.0;
/// The flight starts once the view has streamed in, or after this long with contact terrain.
const LOADING_LIMIT: Duration = Duration::from_secs(15);

/// Whether a held flight may start: terrain under the aircraft is resident and the view has
/// finished streaming, or loading has taken long enough.
fn may_start(world: &world::World, snapshot: &SimulationSnapshot, loading: Duration) -> bool {
    let at = snapshot.sensors.location;
    world.terrain().snapshot().ready(at.lat, at.lon) && (world.settled() || loading > LOADING_LIMIT)
}

/// Where a flight starts: `--airport` and `--runway` from the command line.
#[derive(Clone)]
struct Start {
    airport: String,
    /// `None` takes the world's default runway.
    runway: Option<String>,
}

impl Default for Start {
    fn default() -> Self {
        Self { airport: START_AIRPORT.to_owned(), runway: None }
    }
}

impl Start {
    fn from_args(args: &[String]) -> Self {
        let value =
            |name: &str| args.iter().position(|arg| arg == name).and_then(|i| args.get(i + 1)).cloned();
        Self {
            airport: value("--airport").unwrap_or_else(|| START_AIRPORT.to_owned()),
            runway: value("--runway"),
        }
    }

    /// The world around the start airport, and the runway to fly to.
    fn world(&self) -> Result<(world::World, String)> {
        let world = world::World::new(world::airport(&self.airport)?)?;
        let runway = self.runway.clone().unwrap_or_else(|| world.default_runway());
        Ok((world, runway))
    }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args: Vec<String> = std::env::args().collect();
    let start = Start::from_args(&args);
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
    if let Some(dir) = args.iter().position(|arg| arg == "--capture-flight").and_then(|i| args.get(i + 1)) {
        return capture_flight(std::path::Path::new(dir), &start);
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut shell = Shell { start, ..Shell::default() };
    event_loop.run_app(&mut shell)?;
    shell.error.map_or(Ok(()), Err)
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
    capture.add_pass_with(|gpu, layout| Box::new(Terrain::new(gpu, layout, link)));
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
        let mut quiet_frames = 0;
        let mut pixels = capture.frame(&inputs)?;
        while quiet_frames < 20 && started.elapsed() < SETTLE_LIMIT {
            world.update(None);
            pixels = capture.frame(&inputs)?;
            quiet_frames = if world.settled() { quiet_frames + 1 } else { 0 };
            std::thread::sleep(Duration::from_millis(30));
        }
        if quiet_frames < 20 {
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

/// Sections of the developer overlay in each of `--capture-flight`'s two overlay shots.
const OVERLAY_SHOTS: [(&str, &[&str]); 2] = [
    ("overlay-flight", &["Flight", "Start", "Weather"]),
    ("overlay-controls", &["Autopilot", "Controls", "Recording"]),
];

/// Flies the window's approach offscreen for half a minute, hands off except for a power reduction
/// after ten seconds, printing the readout every two seconds and saving a chase shot every ten.
/// Then saves the last frame with the developer overlay open. Needs the network.
fn capture_flight(dir: &std::path::Path, start: &Start) -> Result<()> {
    const SETTLE_LIMIT: Duration = Duration::from_secs(60);
    const FLIGHT: Duration = Duration::from_secs(30);
    const POWER_REDUCTION: Duration = Duration::from_secs(10);
    std::fs::create_dir_all(dir)?;
    let (mut world, runway) = start.world()?;
    let mut capture = vfs_render::Capture::new(1600, 900)?;
    let link = world.link.clone();
    capture.add_pass_with(|gpu, layout| Box::new(Terrain::new(gpu, layout, link)));
    let mut model = None;
    if let Some(path) = exterior_model() {
        let asset = Arc::new(vfs_model::GlbAsset::load_from_path(&path)?);
        capture.add_pass_with(|gpu, layout| {
            let pass = AircraftModelPass::from_asset(gpu, layout, asset);
            model = Some(pass.controller());
            Box::new(pass)
        });
    }
    let (mut dev, pass) = dev::DevOverlay::offscreen(
        capture.size(),
        capture.gpu(),
        CAPTURE_FORMAT,
        Weather::default(),
        (&world.airport.icao, &runway),
    );
    capture.renderer_mut().add_overlay(Box::new(pass));
    let initial = flight::approach_start(&world.airport, &runway, &world.terrain().snapshot())?;
    let flight =
        flight::Flight::start(world.terrain(), &initial, Weather::default(), flight::afternoon_utc())?;
    flight.set_held(true);
    let (mut joints, mut propeller, mut wheels) = (JointValues::default(), 0.0, [0.0; 3]);
    let chase = Chase::default();
    let started = Instant::now();
    let mut released: Option<Instant> = None;
    let (mut next_line, mut next_shot) = (Duration::ZERO, Duration::ZERO);
    loop {
        if let Some(failure) = flight.failure() {
            anyhow::bail!("simulation stopped: {failure}");
        }
        let since = released.map_or(Duration::ZERO, |at| at.elapsed());
        let mut controls = flight.trimmed;
        if since >= POWER_REDUCTION {
            controls.throttle = 0.4;
        }
        flight.set_controls(controls);
        let snapshot = flight.snapshot().context("no snapshot")?;
        let s = &snapshot.sensors;
        world.update(Some([s.location.lat, s.location.lon, s.track * DEG, s.ground_speed]));
        if released.is_none() && may_start(&world, &snapshot, started.elapsed()) {
            println!("terrain ready after {:.1} s", started.elapsed().as_secs_f32());
            flight.release();
            released = Some(Instant::now());
        }
        ensure!(
            released.is_some() || started.elapsed() < SETTLE_LIMIT,
            "terrain under the start never arrived"
        );
        if released.is_none() {
            std::thread::sleep(Duration::from_millis(30));
        }
        if let Some(model) = &model {
            model.set_pose(BodyTransform::from_snapshot(&snapshot));
            joints.step_from_snapshot(&snapshot, &flight.aircraft, 1.0 / 30.0, &mut propeller, &mut wheels);
            model.set_joints(joints.clone());
        }
        dev.record(&snapshot);
        let pixels = capture.frame(&chase.inputs(&snapshot, 1.0 / 30.0))?;
        let Some(since) = released.map(|at| at.elapsed()) else { continue };
        if since >= next_line {
            println!("{:4.1} s  {}", since.as_secs_f32(), readout(&snapshot, "hands off", ""));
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
    replay_matches(&flight)?;
    let snapshot = flight.snapshot().context("no snapshot")?;
    // The flight ran a few ticks between the last frame and the hold, so pose the model again.
    if let Some(model) = &model {
        model.set_pose(BodyTransform::from_snapshot(&snapshot));
    }
    let view = dev::View {
        snapshot: &snapshot,
        aircraft: &flight.aircraft,
        airport: &world.airport,
        status: "paused",
        notice: flight.notice(),
        device: "Keyboard",
        pad: None,
        elevation_pending: world.elevation_pending,
        terrain_pending: world.link.pending(),
        frame_seconds: 1.0 / 30.0,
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
    Ok(())
}

/// Records a held flight, replays the recording on the simulation thread and checks it ends in
/// exactly the state the live flight did.
fn replay_matches(flight: &flight::Flight) -> Result<()> {
    const REPLAY_LIMIT: Duration = Duration::from_secs(90);
    let (reply, recorded) = std::sync::mpsc::channel();
    flight.send(flight::Command::Record(reply));
    let recording = recorded.recv_timeout(Duration::from_secs(10))?.map_err(anyhow::Error::msg)?;
    let live = flight.snapshot().context("no snapshot")?;
    let ticks = recording.header.ticks;
    flight.send(flight::Command::Replay(Box::new(recording)));
    flight.set_held(false);
    let started = Instant::now();
    // The replay holds the flight again when it ends, however it ends.
    while !flight.held() {
        ensure!(started.elapsed() < REPLAY_LIMIT, "replay unfinished: {:?}", flight.notice());
        std::thread::sleep(Duration::from_millis(50));
    }
    let replayed = flight.snapshot().context("no snapshot")?;
    let bits = |s: &SimulationSnapshot| vfs_sim::dynamics::pack(&s.state).map(f64::to_bits);
    ensure!(bits(&replayed) == bits(&live), "replay of {ticks} ticks diverged: {:?}", flight.notice());
    println!("replayed {ticks} ticks to the same state, bit for bit");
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
    fn inputs(&self, snapshot: &SimulationSnapshot, dt: f32) -> FrameInputs {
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
            sun: DVec3::from(sun::direction_ecef(s.utc)).as_vec3(),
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

/// Flight readout in the title bar until the developer overlay is native.
fn readout(snapshot: &SimulationSnapshot, device: &str, status: &str) -> String {
    let s = &snapshot.sensors;
    let c = &snapshot.controls;
    format!(
        "VectorFS - {:.0} kt, {:.0} ft, {:+.0} fpm, heading {:03.0}, throttle {:.0}%, flaps {:.0}°, trim {:+.2} - {device}{status}",
        s.ias / KNOT,
        s.altitude_indicated / FOOT,
        s.vertical_speed / FOOT * 60.0,
        s.heading.rem_euclid(360.0),
        c.throttle * 100.0,
        c.flaps * 30.0,
        c.trim,
    )
}

fn flight_key(code: KeyCode) -> Option<Key> {
    Some(match code {
        KeyCode::ArrowUp => Key::Up,
        KeyCode::ArrowDown => Key::Down,
        KeyCode::ArrowLeft => Key::Left,
        KeyCode::ArrowRight => Key::Right,
        KeyCode::KeyA => Key::RudderLeft,
        KeyCode::KeyD => Key::RudderRight,
        KeyCode::KeyW => Key::ThrottleUp,
        KeyCode::KeyS => Key::ThrottleDown,
        KeyCode::KeyQ => Key::TrimDown,
        KeyCode::KeyE => Key::TrimUp,
        KeyCode::KeyB => Key::Brakes,
        KeyCode::Space => Key::Pause,
        KeyCode::KeyC => Key::Camera,
        KeyCode::KeyM => Key::Panel,
        KeyCode::KeyF => Key::Flaps,
        _ => return None,
    })
}

/// The exterior model `assets-src` builds: `VFS_ASSETS_OUT/trainer180/trainer180_exterior.glb`.
fn exterior_model() -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(std::env::var_os("VFS_ASSETS_OUT")?)
        .join("trainer180")
        .join("trainer180_exterior.glb");
    path.exists().then_some(path)
}

#[derive(Default)]
struct Shell {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    presenter: Option<Presenter>,
    renderer: Option<Renderer>,
    world: Option<world::World>,
    flight: Option<flight::Flight>,
    /// Set until terrain under the start point has arrived; the simulation is held until then.
    waiting_for_terrain: bool,
    model: Option<ModelController>,
    joints: JointValues,
    propeller: f32,
    wheels: [f32; 3],
    input: Input,
    controllers: Option<Controllers>,
    chase: Chase,
    dev: Option<dev::DevOverlay>,
    start: Start,
    opened: Option<Instant>,
    last_frame: Option<Instant>,
    error: Option<anyhow::Error>,
}

impl Shell {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let attributes = Window::default_attributes()
            .with_title("VectorFS")
            .with_inner_size(LogicalSize::new(1440.0, 900.0));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let size = window.inner_size();
        let (gpu, presenter) = Gpu::for_window(window.clone(), size.width, size.height)?;
        let (width, height) = presenter.size();
        let mut renderer = Renderer::new(&gpu, presenter.format(), width, height);
        let (world, runway) = self.start.world()?;
        renderer.add_pass(Box::new(Terrain::new(&gpu, renderer.view_layout(), world.link.clone())));
        log::info!("{}", vfs_terrain::ATTRIBUTION);
        match exterior_model() {
            Some(path) => match AircraftModelPass::load_from_path(&gpu, renderer.view_layout(), &path) {
                Ok(pass) => {
                    self.model = Some(pass.controller());
                    renderer.add_pass(Box::new(pass));
                }
                Err(error) => log::warn!("aircraft model {} not loaded: {error}", path.display()),
            },
            None => log::warn!("no aircraft model; build it with assets-src and set VFS_ASSETS_OUT"),
        }
        let chosen = (world.airport.icao.as_str(), runway.as_str());
        let (dev, pass) = dev::DevOverlay::new(&window, &gpu, presenter.format(), Weather::default(), chosen);
        renderer.add_overlay(Box::new(pass));
        self.dev = Some(dev);
        self.world = Some(world);
        self.fly_from(&runway, Weather::default())?;
        self.controllers = Some(Controllers::start());
        self.renderer = Some(renderer);
        window.request_redraw();
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.presenter = Some(presenter);
        Ok(())
    }

    /// Starts a new flight three miles out on final to `runway`, held until terrain arrives. The
    /// old flight keeps going if the new one cannot start.
    fn fly_from(&mut self, runway: &str, weather: Weather) -> Result<()> {
        let world = self.world.as_ref().context("no world")?;
        let start = flight::approach_start(&world.airport, runway, &world.terrain().snapshot())?;
        let flight = flight::Flight::start(world.terrain(), &start, weather, flight::afternoon_utc())?;
        flight.set_held(true);
        self.input.set_base(flight.trimmed);
        self.waiting_for_terrain = true;
        self.opened = Some(Instant::now());
        self.flight = Some(flight);
        if let Some(dev) = &mut self.dev {
            dev.restarted();
        }
        Ok(())
    }

    fn request(&mut self, request: dev::Request) {
        match request {
            dev::Request::Sim(command) => {
                if let Some(flight) = &self.flight {
                    flight.send(command);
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
        }
    }

    /// Moves the world to `icao` if it is elsewhere and starts a flight there. If the flight
    /// cannot start, the world goes back to the airport it was at.
    fn fly_at(&mut self, icao: &str, runway: &str, weather: Weather) -> Result<()> {
        let world = self.world.as_mut().context("no world")?;
        if world.airport.icao == icao {
            return self.fly_from(runway, weather);
        }
        let previous = world.airport.clone();
        world.set_airport(world::airport(icao)?)?;
        let flown = self.fly_from(runway, weather);
        if flown.is_err()
            && let Some(world) = &mut self.world
        {
            world.set_airport(previous)?;
        }
        flown
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        log::error!("{error:#}");
        self.error = Some(error);
        event_loop.exit();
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
        if let Some(failure) = flight.failure() {
            anyhow::bail!("simulation stopped: {failure}");
        }
        if let Some(controls) = flight.take_over() {
            self.input.set_base(controls);
        }
        let pad = self.controllers.as_ref().and_then(Controllers::pad);
        flight.set_controls(self.input.poll(dt, pad.as_ref()));
        let Some(snapshot) = flight.snapshot() else { return Ok(Vec::new()) };
        let s = &snapshot.sensors;
        world.update(Some([s.location.lat, s.location.lon, s.track * DEG, s.ground_speed]));
        let loading = self.opened.map_or(Duration::ZERO, |at| at.elapsed());
        if self.waiting_for_terrain && may_start(world, &snapshot, loading) {
            self.waiting_for_terrain = false;
            flight.release();
        }
        if let Some(model) = &self.model {
            model.set_pose(BodyTransform::from_snapshot(&snapshot));
            let aircraft = &flight.aircraft;
            self.joints.step_from_snapshot(
                &snapshot,
                aircraft,
                dt as f32,
                &mut self.propeller,
                &mut self.wheels,
            );
            model.set_joints(self.joints.clone());
        }
        let status = if self.waiting_for_terrain {
            " - loading terrain"
        } else if snapshot.state.crashed {
            " - crashed"
        } else if flight.held() {
            " - paused"
        } else if snapshot.paused {
            " - waiting for terrain"
        } else {
            ""
        };
        window.set_title(&readout(&snapshot, &self.input.device, status));
        let requests = match &mut self.dev {
            Some(dev) => {
                dev.record(&snapshot);
                let view = dev::View {
                    snapshot: &snapshot,
                    aircraft: &flight.aircraft,
                    airport: &world.airport,
                    status: status.trim_start_matches(" - "),
                    notice: flight.notice(),
                    device: &self.input.device,
                    pad: pad.as_ref(),
                    elevation_pending: world.elevation_pending,
                    terrain_pending: world.link.pending(),
                    frame_seconds: dt,
                };
                dev.run(Some(window), &view, &mut self.input.mapping)
            }
            None => Vec::new(),
        };
        presenter.render(gpu, renderer, &self.chase.inputs(&snapshot, dt as f32))?;
        window.request_redraw();
        Ok(requests)
    }
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none()
            && let Err(error) = self.open(event_loop)
        {
            self.fail(event_loop, error);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let (Some(dev), Some(window)) = (&mut self.dev, &self.window)
            && dev.on_window_event(window, &event)
        {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let (Some(gpu), Some(presenter)) = (&self.gpu, &mut self.presenter) {
                    presenter.resize(gpu, size.width, size.height);
                }
            }
            WindowEvent::Focused(false) => self.input.release_all(),
            WindowEvent::MouseInput { button: MouseButton::Left, state, .. } => {
                let over_overlay = self.dev.as_ref().is_some_and(dev::DevOverlay::wants_pointer);
                self.chase.dragging = state == ElementState::Pressed && !over_overlay;
            }
            WindowEvent::CursorMoved { position, .. } => self.chase.cursor_moved(position.x, position.y),
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(KeyCode::Backquote), state, repeat, .. },
                ..
            } => {
                if let Some(dev) = &mut self.dev
                    && state == ElementState::Pressed
                    && !repeat
                {
                    dev.open = !dev.open;
                }
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state, repeat, .. },
                ..
            } => {
                if let Some(key) = flight_key(code)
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
                }
                Err(error) => self.fail(event_loop, error),
            },
            _ => {}
        }
    }
}
