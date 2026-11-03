//! VectorFS desktop shell: owns the window, the event loop and the render device.
//! `--smoke` renders offscreen and exits, for CI machines without a display.
//!
//! Until the simulation is wired in, the window is a free-look view over the reference ground at
//! Jackson Hole: drag to look around, arrow keys move the sun, Page Up and Page Down change altitude.

use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::glam::DVec3;
use vfs_render::{Exposure, FrameInputs, Gpu, Presenter, ReferenceGround, Renderer};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

/// Jackson Hole, Wyoming (KJAC), degrees.
const VIEW_LAT: f64 = 43.6073;
const VIEW_LON: f64 = -110.7377;
const LOOK_RADIANS_PER_PIXEL: f32 = 0.003;
const SUN_STEP: f32 = 1.0_f32.to_radians();
const ALTITUDE_STEP: f32 = 1.25;

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--smoke") {
        println!("Smoke frames rendered on {}", vfs_render::smoke_test()?);
        sky_smoke()?;
        return Ok(());
    }
    if let Some(dir) = args.iter().position(|arg| arg == "--capture-sky").and_then(|i| args.get(i + 1)) {
        return capture_sky(std::path::Path::new(dir));
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut shell = Shell::default();
    event_loop.run_app(&mut shell)?;
    shell.error.map_or(Ok(()), Err)
}

/// Free-look camera and sun, in the local east-north-up frame.
struct Look {
    yaw: f32,
    pitch: f32,
    altitude_m: f32,
    sun_elevation: f32,
    sun_azimuth: f32,
    dragging: bool,
    cursor: Option<(f64, f64)>,
}

impl Default for Look {
    fn default() -> Self {
        // Jackson Hole field elevation, looking south down runway 19 with a mid-afternoon sun.
        Self {
            yaw: 190_f32.to_radians(),
            pitch: 5_f32.to_radians(),
            altitude_m: 1964.0,
            sun_elevation: 25_f32.to_radians(),
            sun_azimuth: 220_f32.to_radians(),
            dragging: false,
            cursor: None,
        }
    }
}

impl Look {
    fn inputs(&self) -> FrameInputs {
        let (lat, lon) = (VIEW_LAT * DEG, VIEW_LON * DEG);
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

    fn key(&mut self, code: KeyCode) {
        match code {
            KeyCode::ArrowUp => self.sun_elevation = (self.sun_elevation + SUN_STEP).min(1.55),
            KeyCode::ArrowDown => self.sun_elevation = (self.sun_elevation - SUN_STEP).max(-0.3),
            KeyCode::ArrowLeft => self.sun_azimuth -= 5.0 * SUN_STEP,
            KeyCode::ArrowRight => self.sun_azimuth += 5.0 * SUN_STEP,
            KeyCode::PageUp => self.altitude_m = (self.altitude_m * ALTITUDE_STEP).min(90_000.0),
            KeyCode::PageDown => self.altitude_m = (self.altitude_m / ALTITUDE_STEP).max(2.0),
            _ => {}
        }
    }

    fn cursor_moved(&mut self, x: f64, y: f64) {
        if let (true, Some((last_x, last_y))) = (self.dragging, self.cursor) {
            self.yaw += (x - last_x) as f32 * LOOK_RADIANS_PER_PIXEL;
            self.pitch = (self.pitch - (y - last_y) as f32 * LOOK_RADIANS_PER_PIXEL).clamp(-1.5, 1.5);
        }
        self.cursor = Some((x, y));
    }

    fn title(&self) -> String {
        format!(
            "VectorFS - {:.0} m, sun {:.0}° at {:.0}°",
            self.altitude_m,
            self.sun_elevation.to_degrees(),
            self.sun_azimuth.to_degrees().rem_euclid(360.0)
        )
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
        let name = shot.0;
        let pixels = capture.frame(&shot_inputs(shot))?;
        let (width, height) = capture.size();
        let path = dir.join(format!("{name}.png"));
        let mut encoder =
            png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&path)?), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        encoder.write_header()?.write_image_data(&pixels)?;
        println!("{}", path.display());
    }
    Ok(())
}

#[derive(Default)]
struct Shell {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    presenter: Option<Presenter>,
    renderer: Option<Renderer>,
    look: Look,
    error: Option<anyhow::Error>,
}

impl Shell {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let attributes = Window::default_attributes()
            .with_title(self.look.title())
            .with_inner_size(LogicalSize::new(1440.0, 900.0));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let size = window.inner_size();
        let (gpu, presenter) = Gpu::for_window(window.clone(), size.width, size.height)?;
        let (width, height) = presenter.size();
        let mut renderer = Renderer::new(&gpu, presenter.format(), width, height);
        renderer.add_pass(Box::new(ReferenceGround::new(&gpu, renderer.view_layout())));
        self.renderer = Some(renderer);
        window.request_redraw();
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.presenter = Some(presenter);
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        log::error!("{error:#}");
        self.error = Some(error);
        event_loop.exit();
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
        let (Some(window), Some(gpu), Some(presenter), Some(renderer)) =
            (&self.window, &self.gpu, &mut self.presenter, &mut self.renderer)
        else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => presenter.resize(gpu, size.width, size.height),
            WindowEvent::MouseInput { button: MouseButton::Left, state, .. } => {
                self.look.dragging = state == ElementState::Pressed;
            }
            WindowEvent::CursorMoved { position, .. } => self.look.cursor_moved(position.x, position.y),
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state: ElementState::Pressed, .. },
                ..
            } => {
                self.look.key(code);
                window.set_title(&self.look.title());
            }
            WindowEvent::RedrawRequested => {
                let window = window.clone();
                if let Err(error) = presenter.render(gpu, renderer, &self.look.inputs()) {
                    self.fail(event_loop, error);
                    return;
                }
                window.request_redraw();
            }
            _ => {}
        }
    }
}
