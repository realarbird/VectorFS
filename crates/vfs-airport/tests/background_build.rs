//! Gate 2 of docs/design/m8-airport-build.md, on a GPU: with the mesh built in the background,
//! a frame drawn while a build of over a second runs takes under 100 ms, and the mesh is drawn
//! once it's built.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use vfs_airport::AirportPass;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface};
use vfs_render::glam::DVec3;
use vfs_render::{Capture, Exposure, FrameInputs};
use vfs_world::airports::find_airport;

const GROUND: f64 = 1_950.0;

/// Flat ground. While `hold` is set, each sample sleeps 2 ms first.
#[derive(Debug)]
struct Held(Arc<AtomicBool>);

impl TerrainSampler for Held {
    fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
        if self.0.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(2));
        }
        TerrainSample {
            height_ellipsoid: GROUND,
            height_msl: GROUND,
            normal: [0.0, 0.0, 1.0],
            friction: 0.42,
            surface: TerrainSurface::Grass,
            quality: TerrainQuality::Dem,
            tile_key: String::new(),
            patch_hash: String::new(),
        }
    }
    fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
        0.0
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        true
    }
}

#[test]
fn gate_2_a_frame_never_waits_for_the_airport_s_mesh() {
    let Some(mut capture) = Capture::for_test(320, 240) else { return };
    let mut controller = None;
    capture.add_pass_with(|gpu, layout| {
        let pass = AirportPass::new(gpu, layout);
        controller = Some(pass.controller());
        Box::new(pass)
    });
    let controller = controller.expect("the airport pass was not built");
    controller.set_build_in_background(true);
    // KJAC's 19 from 2 km out on a 3° final, at night, so its lights show once it's built.
    let airport = find_airport("KJAC").unwrap();
    let r = airport.runways.iter().find(|r| r.id == "19").unwrap().clone();
    let [_, _, down] = ned_basis(r.lat, r.lon).map(DVec3::from_array);
    let threshold = DVec3::from(to_ecef(r.lat, r.lon, GROUND));
    let along = (DVec3::from(to_ecef(r.end_lat, r.end_lon, GROUND)) - threshold).normalize();
    let eye = threshold - along * 2_000.0 - down * 2_000.0 * 3f64.to_radians().tan();
    let forward = (threshold + along * (0.5 * r.length) - eye).normalize();
    let up = (-down - forward * forward.dot(-down)).normalize();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: up.as_vec3(),
        fov_y: 30f32.to_radians(),
        sun: (down * 0.5 + along).normalize().as_vec3(),
        exposure: Exposure::Manual(0.18 * 8192.0),
        dt: 1.0 / 60.0,
    };
    let lit =
        |pixels: &[u8]| pixels.as_chunks::<4>().0.iter().filter(|p| p[..3].iter().any(|&c| c > 60)).count();
    // Warm up with nothing to draw, so the frames timed below don't include first-use costs.
    for _ in 0..3 {
        capture.frame(&inputs).unwrap();
    }
    let hold = Arc::new(AtomicBool::new(true));
    controller.set_surface(Arc::new(Held(Arc::clone(&hold))));
    controller.set_airport(Some(airport), Some("19".into()));
    let asked = Instant::now();
    let (mut frames, mut slowest, mut dark) = (0, Duration::ZERO, usize::MAX);
    while asked.elapsed() < Duration::from_millis(1_200) {
        let started = Instant::now();
        let pixels = capture.frame(&inputs).unwrap();
        slowest = slowest.max(started.elapsed());
        dark = dark.min(lit(&pixels));
        frames += 1;
        assert!(!controller.built(), "the held build finished");
    }
    hold.store(false, Ordering::SeqCst);
    let mut pixels = Vec::new();
    while !controller.built() {
        assert!(asked.elapsed() < Duration::from_secs(60), "the mesh never came");
        pixels = capture.frame(&inputs).unwrap();
    }
    for _ in 0..2 {
        pixels = capture.frame(&inputs).unwrap();
    }
    let shown = lit(&pixels);
    println!(
        "gate 2: {frames} frames during a {:?} build, the slowest {slowest:?}; {dark} lit pixels \
         before the mesh, {shown} after",
        asked.elapsed()
    );
    assert!(slowest < Duration::from_millis(100), "a frame took {slowest:?}");
    assert!(shown > dark + 50, "the built mesh isn't drawn: {shown} lit pixels against {dark}");
}
