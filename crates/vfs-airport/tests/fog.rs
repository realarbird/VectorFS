//! The airport's lights in low visibility: from 2 km out on KJAC's final at night, 1 500 m haze
//! dims the lamps to a fraction of the lit pixels a clear night shows. Bright lamps still show past
//! the visibility, as they do (Allard's law); haze dims them, it doesn't blank them.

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

/// The number of pixels brighter than 60 in a held view from 2 km out on KJAC's final for 19 at
/// night, `visibility` metres in a haze layer 1 000 m deep.
fn lit_on_final(visibility: f32) -> Option<usize> {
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
    capture.renderer_mut().set_visibility(visibility, (GROUND + 1_000.0) as f32);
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
        sun: (down * 0.5 + along).normalize().as_vec3(),
        // The dark-adapted eye, so both nights are seen alike.
        exposure: Exposure::Manual(0.18 * 8192.0),
        dt: 1.0 / 60.0,
    };
    capture.frame(&inputs).expect("capture fog warm-up frame");
    let last = capture.frame(&inputs).expect("capture fog measurement frame");
    Some(last.as_chunks::<4>().0.iter().filter(|p| p[..3].iter().any(|&c| c > 60)).count())
}

#[test]
fn haze_dims_the_lamps_on_a_night_final() {
    let Some(clear) = lit_on_final(50_000.0) else { return };
    let hazy = lit_on_final(1_500.0).unwrap();
    eprintln!("lit pixels: {clear} on a clear night, {hazy} in 1 500 m haze");
    assert!(clear > 50, "the clear night shows only {clear} lit pixels");
    assert!(hazy < clear / 2, "1 500 m haze leaves {hazy} of {clear} lit pixels");
}
