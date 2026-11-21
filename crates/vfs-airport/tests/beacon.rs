//! The rotating beacon on KJAC's tower at night, seen from 1.5 km due east of it, just above its
//! height: a white flash as its white lens sweeps past, nothing a second later, and a green one
//! half a turn after the white. The airport's other lights, on the ground, are well below it in
//! the narrow view. By day it is off.

use std::sync::Arc;

use vfs_airport::{AirportPass, Geometry, LightKind};
use vfs_core::geodesy::{from_ecef, ned_basis};
use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface};
use vfs_render::glam::DVec3;
use vfs_render::{Capture, Exposure, FrameInputs};
use vfs_world::airports::find_airport;

#[derive(Debug)]
struct Flat;

const GROUND: f64 = 1_950.0;
const WIDTH: u32 = 160;
const HEIGHT: u32 = 120;

impl TerrainSampler for Flat {
    fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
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

/// The red, green and blue summed over a few pixels round the frame's middle, where the beacon
/// is, and the brightest pixel there.
fn beacon_pixels(pixels: &[u8]) -> ([u32; 3], [u8; 3]) {
    let (cx, cy) = (WIDTH / 2, HEIGHT / 2);
    let mut sum = [0u32; 3];
    let mut best = [0u8; 3];
    let total = |p: [u8; 3]| p.iter().map(|&c| u32::from(c)).sum::<u32>();
    for y in cy - 3..=cy + 3 {
        for x in cx - 3..=cx + 3 {
            let i = ((y * WIDTH + x) * 4) as usize;
            let p = [pixels[i], pixels[i + 1], pixels[i + 2]];
            for (s, c) in sum.iter_mut().zip(p) {
                *s += u32::from(c);
            }
            if total(p) > total(best) {
                best = p;
            }
        }
    }
    (sum, best)
}

#[test]
fn the_beacon_flashes_white_then_green_towards_an_eye_east_of_it() {
    let airport = find_airport("KJAC").unwrap();
    let geometry = Geometry::build(&airport, Some("19"), &Flat);
    let beacon = geometry
        .lights
        .iter()
        .find(|l| matches!(l.kind, LightKind::Beacon(false)))
        .expect("KJAC has a rotating beacon")
        .ecef;
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else { return };
    let mut controller = None;
    capture.add_pass_with(|gpu, layout| {
        let pass = AirportPass::new(gpu, layout);
        controller = Some(pass.controller());
        Box::new(pass)
    });
    let controller = controller.expect("the airport pass was not built");
    controller.set_surface(Arc::new(Flat));
    controller.set_airport(Some(airport), Some("19".into()));
    let at = from_ecef(beacon.to_array());
    let [north, east, down] = ned_basis(at.lat, at.lon).map(DVec3::from_array);
    // 1.5 km east, 10 m above the head, where it is at its strongest; the lights on the ground
    // 1.5 km off are a degree below it, 30 pixels in the 4 degree view, and those 3 km off half that.
    let eye = beacon + east * 1_500.0 - down * 10.0;
    let forward = (beacon - eye).normalize();
    let up = (-down - forward * forward.dot(-down)).normalize();
    let mut shot = 0;
    let night = (down * 0.5 + north).normalize();
    let day = (-down + north).normalize();
    let mut frame = |dt: f32, sun: DVec3| {
        let inputs = FrameInputs {
            eye_ecef: eye,
            forward: forward.as_vec3(),
            up: up.as_vec3(),
            fov_y: 4f32.to_radians(),
            sun: sun.as_vec3(),
            // A dark-adapted eye at night, a day exposure by day.
            exposure: Exposure::Manual(if sun.dot(-down) < 0.0 { 0.18 * 8192.0 } else { 8.0 }),
            dt,
        };
        let pixels = capture.frame(&inputs).expect("beacon frame");
        if let Ok(dir) = std::env::var("VFS_AIRPORT_SHOTS") {
            let name = format!("beacon-{shot}.png");
            let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).expect("write png");
        }
        shot += 1;
        beacon_pixels(&pixels)
    };
    // The pass's clock starts at 0, the white lens facing east: a warm-up that keeps it there.
    let _ = frame(0.0, night);
    // At 1/60 s the white beam is 1.2 degrees past the eye.
    let white = frame(1.0 / 60.0, night);
    // A second later it has turned 72 degrees on, and the green is still behind.
    let dark = frame(1.0, night);
    // Half a turn after the white, 2.5 s, the green faces east.
    let _ = frame(1.0, night);
    let green = frame(0.5, night);
    // By day, a turn after the white flash and a second after that are the same frame.
    let _ = frame(1.0, day);
    let _ = frame(1.0, day);
    let day_flash = frame(0.5, day);
    let day_after = frame(1.0, day);
    eprintln!("beacon (summed, brightest): white {white:?}, a second later {dark:?}, green {green:?}");
    assert!(white.1.iter().all(|&c| c > 200), "the white flash is {white:?}");
    let [r, g, b] = white.0;
    assert!(r.abs_diff(g) < r / 5 && g.abs_diff(b) < g / 5, "the white flash is coloured: {white:?}");
    assert!(dark.0.iter().sum::<u32>() < 60, "between flashes the beacon still shows {dark:?}");
    // The green's core is near white, as any bright light's is in the tone map; round it, green.
    let [r, g, _] = green.0;
    assert!(green.1[1] > 200 && g > r + r / 2, "the green flash is {green:?}");
    assert_eq!(day_flash, day_after, "the beacon flashes by day");
}
