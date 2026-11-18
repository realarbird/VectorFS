//! Wet pavement (`Renderer::set_wetness`): looked at from above, wet asphalt is darker than dry;
//! looked at down the approach towards a low sun, it glares.

use std::sync::Arc;

use vfs_airport::AirportPass;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface};
use vfs_render::glam::DVec3;
use vfs_render::{Capture, Exposure, FrameInputs};
use vfs_world::airports::{Runway, find_airport};

/// Level ground at 1 950 m, so the pavement lies flat where the test expects it.
#[derive(Debug)]
struct Flat;

const GROUND: f64 = 1_950.0;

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

fn runway_19() -> Runway {
    find_airport("KJAC").unwrap().runways.into_iter().find(|r| r.id == "19").unwrap()
}

/// A frame of KJAC's runway 19 at `wetness`, `width` by `height`, with the camera and sun from
/// `inputs`.
fn frame(wetness: f32, width: u32, height: u32, inputs: &FrameInputs) -> Option<Vec<u8>> {
    let mut capture = Capture::for_test(width, height)?;
    let mut controller = None;
    capture.add_pass_with(|gpu, layout| {
        let pass = AirportPass::new(gpu, layout);
        controller = Some(pass.controller());
        Box::new(pass)
    });
    let controller = controller.expect("the airport pass was not built");
    controller.set_surface(Arc::new(Flat));
    controller.set_airport(Some(find_airport("KJAC").unwrap()), Some("19".into()));
    capture.renderer_mut().set_wetness(wetness);
    let _ = capture.frame(inputs).expect("warm-up");
    Some(capture.frame(inputs).expect("frame"))
}

/// Mean luma over a block of pixels.
fn luma(pixels: &[u8], width: u32, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) -> f64 {
    let mut sum = 0.0;
    let count = f64::from(xs.len() as u32 * ys.len() as u32);
    for y in ys {
        for x in xs.clone() {
            let i = ((y * width + x) * 4) as usize;
            sum += 0.2126 * f64::from(pixels[i])
                + 0.7152 * f64::from(pixels[i + 1])
                + 0.0722 * f64::from(pixels[i + 2]);
        }
    }
    sum / count
}

#[test]
fn wet_asphalt_is_darker_from_above_and_glares_towards_a_low_sun() {
    let r = runway_19();
    let threshold = DVec3::from(to_ecef(r.lat, r.lon, GROUND));
    let far_end = DVec3::from(to_ecef(r.end_lat, r.end_lon, GROUND));
    let along = (far_end - threshold).normalize();
    let [_, _, down] = ned_basis(r.lat, r.lon).map(DVec3::from_array);
    let side = along.cross(-down).normalize();

    // From 3 m above bare asphalt a quarter of the width from the centreline, halfway down, under
    // a high sun.
    let spot = threshold + along * (0.5 * r.length) + side * (0.25 * r.width);
    let above = FrameInputs {
        eye_ecef: spot - down * 3.0,
        forward: down.as_vec3(),
        up: along.as_vec3(),
        fov_y: 10f32.to_radians(),
        sun: (-down * 0.9 + side * 0.3 + along * 0.3).normalize().as_vec3(),
        exposure: Exposure::Manual(2.5),
        dt: 1.0 / 60.0,
    };
    let Some(dry) = frame(0.0, 64, 64, &above) else { return };
    let wet = frame(1.0, 64, 64, &above).unwrap();
    let (dry_above, wet_above) = (luma(&dry, 64, 24..40, 24..40), luma(&wet, 64, 24..40, 24..40));
    assert!(wet_above < 0.85 * dry_above, "from above: {wet_above:.1} wet, {dry_above:.1} dry");

    // From 2 km out on a 3 degree path, looking at the runway's middle, with the sun 10 degrees up
    // beyond the far end.
    let eye = threshold - along * 2_000.0 - down * 2_000.0 * 3f64.to_radians().tan();
    let middle = threshold + along * (0.5 * r.length);
    let forward = (middle - eye).normalize();
    let up = (-down - forward * forward.dot(-down)).normalize();
    let sun_up = 10f64.to_radians();
    let approach = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: up.as_vec3(),
        fov_y: 20f32.to_radians(),
        sun: (along * sun_up.cos() - down * sun_up.sin()).normalize().as_vec3(),
        exposure: Exposure::Manual(2.5),
        dt: 1.0 / 60.0,
    };
    let dry = frame(0.0, 320, 240, &approach).unwrap();
    let wet = frame(1.0, 320, 240, &approach).unwrap();
    // The runway around its middle, at the centre of the frame.
    let (dry_ahead, wet_ahead) = (luma(&dry, 320, 150..170, 116..124), luma(&wet, 320, 150..170, 116..124));
    assert!(wet_ahead > 1.3 * dry_ahead, "towards the sun: {wet_ahead:.1} wet, {dry_ahead:.1} dry");
}
