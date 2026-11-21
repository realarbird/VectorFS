//! The airport's lights through temporal upscaling: from the final approach at night, with the view
//! held, the lamps rendered at three quarters of the output's size show as many lit pixels as at
//! full size and settle as still.

use std::sync::Arc;

use vfs_airport::AirportPass;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface};
use vfs_render::glam::DVec3;
use vfs_render::{Capture, Exposure, FrameInputs};
use vfs_world::airports::find_airport;

#[derive(Debug)]
struct Flat;

const GROUND: f64 = 1_950.0;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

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

/// What a held view from 2 km out on KJAC's final for 19 at night shows at render `scale` with
/// the temporal pass on: the number of pixels brighter than 60, and the mean change per channel
/// from one frame to the next over the last few frames.
fn night_final(scale: f32) -> Option<(usize, f64)> {
    let mut capture = Capture::for_test(WIDTH, HEIGHT)?;
    let mut controller = None;
    capture.add_pass_with(|gpu, layout| {
        let pass = AirportPass::new(gpu, layout);
        controller = Some(pass.controller());
        Box::new(pass)
    });
    let controller = controller.expect("the airport pass was not built");
    controller.set_surface(Arc::new(Flat));
    let airport = find_airport("KJAC").unwrap();
    let r = airport.runways.iter().find(|r| r.id == "19").unwrap().clone();
    controller.set_airport(Some(airport), Some("19".into()));
    capture.set_render_scale(scale);
    capture.renderer_mut().set_temporal(true);
    let [_, _, down] = ned_basis(r.lat, r.lon).map(DVec3::from_array);
    let threshold = DVec3::from(to_ecef(r.lat, r.lon, GROUND));
    let along = (DVec3::from(to_ecef(r.end_lat, r.end_lon, GROUND)) - threshold).normalize();
    let eye = threshold - along * 2_000.0 - down * 2_000.0 * 3f64.to_radians().tan();
    let middle = threshold + along * (0.5 * r.length);
    let forward = (middle - eye).normalize();
    let up = (-down - forward * forward.dot(-down)).normalize();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: up.as_vec3(),
        fov_y: 30f32.to_radians(),
        // Night: the sun well below the horizon.
        sun: (down * 0.5 + along).normalize().as_vec3(),
        exposure: Exposure::Auto { compensation_ev: 0.0 },
        dt: 1.0 / 60.0,
    };
    let mut frames = Vec::new();
    for _ in 0..32 {
        frames.push(capture.frame(&inputs).expect("capture night approach frame"));
    }
    let last = frames.last().expect("night approach needs at least one frame");
    let lit = last.as_chunks::<4>().0.iter().filter(|p| p[..3].iter().any(|&c| c > 60)).count();
    let tail = &frames[24..];
    let change: f64 = tail
        .windows(2)
        .map(|pair| {
            pair[0].iter().zip(&pair[1]).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>()
                / pair[0].len() as f64
        })
        .sum::<f64>()
        / (tail.len() - 1) as f64;
    Some((lit, change))
}

#[test]
fn upscaled_lights_show_as_at_full_size_and_settle_as_still() {
    let Some((full_lit, full_change)) = night_final(1.0) else { return };
    let (lit, change) = night_final(0.75).unwrap();
    assert!(full_lit > 50, "the full-size frame shows only {full_lit} lit pixels");
    assert!(
        (lit as f64 - full_lit as f64).abs() < 0.3 * full_lit as f64,
        "{lit} lit pixels upscaled against {full_lit} at full size"
    );
    // The approach flashers keep time, so frames differ a little even at full size.
    assert!(
        change < 2.0 * full_change + 0.05,
        "upscaled lights change by {change:.3} per channel a frame against {full_change:.3} at full size"
    );
}
