//! The airport pass draws taxiway paint yellow and runway paint white, looked at straight down.

use std::sync::Arc;

use vfs_airport::AirportPass;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface};
use vfs_render::glam::DVec3;
use vfs_render::{Capture, Exposure, FrameInputs, NoAdapter};
use vfs_world::airports::find_airport;
use vfs_world::pavement::PavementLayout;

/// Level ground at 1 950 m, so the paint lies flat where the test expects it.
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

/// The middle pixel looking straight down from 3 m above `(lat, lon)` at KJAC with a 6 degree
/// field, under a high sun: 0.31 m across, so a 15 cm line fills the middle of the frame.
fn straight_down(lat: f64, lon: f64) -> Option<[u8; 3]> {
    let mut capture = match Capture::new(64, 64) {
        Ok(capture) => capture,
        Err(error) if NoAdapter::caused(&error) => {
            eprintln!("Skipping taxiway paint capture: {error:#}");
            return None;
        }
        Err(error) => panic!("{error:#}"),
    };
    let mut controller = None;
    capture.add_pass_with(|gpu, layout| {
        let pass = AirportPass::new(gpu, layout);
        controller = Some(pass.controller());
        Box::new(pass)
    });
    let controller = controller.expect("the airport pass was not built");
    controller.set_surface(Arc::new(Flat));
    controller.set_airport(Some(find_airport("KJAC").unwrap()), Some("19".into()));
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, GROUND + 3.0)),
        forward: down.as_vec3(),
        up: north.as_vec3(),
        fov_y: 6.0f32.to_radians(),
        sun: (-down * 0.9 + east * 0.3 + north * 0.3).normalize().as_vec3(),
        exposure: Exposure::Manual(2.5),
        dt: 1.0 / 60.0,
    };
    let _ = capture.frame(&inputs).expect("warm-up");
    let pixels = capture.frame(&inputs).expect("frame");
    let middle = (32 * 64 + 32) * 4;
    Some([pixels[middle], pixels[middle + 1], pixels[middle + 2]])
}

#[test]
fn taxiway_paint_is_yellow_and_runway_paint_white() {
    let airport = find_airport("KJAC").unwrap();
    let layout = PavementLayout::for_airport(&airport).unwrap().unwrap();
    // A vertex in the middle of taxiway A, the parallel taxiway, far from the runway.
    let a = layout.taxiways().iter().find(|t| t.name.as_deref() == Some("A")).unwrap();
    let p = a.points[a.points.len() / 2];
    let Some(taxiway) = straight_down(p[0], p[1]) else { return };
    // The runway's centreline about halfway down: white paint, unless a gap between stripes is
    // under the eye, so a few places are tried.
    let r = &airport.runways[0];
    let runway = [0.5, 0.505, 0.51, 0.515, 0.52]
        .into_iter()
        .filter_map(|t| straight_down(r.lat + (r.end_lat - r.lat) * t, r.lon + (r.end_lon - r.lon) * t))
        .find(|pixel| pixel[2] > 40)
        .expect("no runway centreline stripe under any of the eyes");
    eprintln!("taxiway {taxiway:?}, runway {runway:?}");
    let [r, g, b] = taxiway.map(f32::from);
    // Yellow: red at least green, and both well above blue, which white paint is not.
    assert!(r > 60.0 && r >= g && g > 2.0 * b, "taxiway paint is not yellow: {taxiway:?}");
    let [r, g, b] = runway.map(f32::from);
    assert!(b > 0.8 * r && (r - g).abs() < 0.15 * r, "runway paint is not white: {runway:?}");
}
