//! The apron floodlights light the ground at night, most under each mast, less farther from it.
//! The ground is the reference ground, the ellipsoid itself, so the airport stands at height 0.

use std::sync::Arc;

use vfs_airport::{AirportPass, Geometry, MAST_HEIGHT};
use vfs_core::geodesy::{from_ecef, ned_basis};
use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface};
use vfs_render::glam::DVec3;
use vfs_render::{Capture, Exposure, FrameInputs};
use vfs_world::airports::find_airport;

/// Level ground on the ellipsoid, where the reference ground lies.
#[derive(Debug)]
struct Flat;

const GROUND: f64 = 0.0;
const WIDTH: u32 = 240;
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

fn save(name: &str, pixels: &[u8]) {
    let Ok(dir) = std::env::var("VFS_AIRPORT_SHOTS") else { return };
    let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().and_then(|mut w| w.write_image_data(pixels)).expect("write png");
}

fn luma(pixels: &[u8], x: u32, y: u32) -> f64 {
    let i = ((y * WIDTH + x) * 4) as usize;
    pixels[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0
}

#[test]
fn floodlights_light_the_apron_at_night_most_under_each_mast() {
    let airport = find_airport("KJAC").unwrap();
    let masts = Geometry::build(&airport, Some("19"), &Flat).floods;
    let mast = masts.first().expect("KJAC has floodlight masts");
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else { return };
    capture.add_reference_ground();
    let mut controller = None;
    capture.add_pass_with(|gpu, layout| {
        let pass = AirportPass::new(gpu, layout);
        controller = Some(pass.controller());
        Box::new(pass)
    });
    let controller = controller.expect("the airport pass was not built");
    controller.set_surface(Arc::new(Flat));
    controller.set_airport(Some(airport), Some("19".into()));
    // Straight down onto the mast's foot from 120 m, a 70 degree field: some 170 m across.
    let at = from_ecef(mast.foot.to_array());
    let [north, _, down] = ned_basis(at.lat, at.lon).map(DVec3::from_array);
    let frame = |capture: &mut Capture, sun: DVec3| {
        let inputs = FrameInputs {
            eye_ecef: mast.foot - down * 120.0,
            forward: down.as_vec3(),
            up: north.as_vec3(),
            fov_y: 70f32.to_radians(),
            sun: sun.normalize().as_vec3(),
            // An eye adapted to a lit apron: middle grey at about 2 cd/m², -16 EV.
            exposure: Exposure::Manual(0.18 * 65_536.0),
            dt: 1.0 / 60.0,
        };
        let _ = capture.frame(&inputs).expect("warm-up");
        capture.frame(&inputs).expect("frame")
    };
    let night = frame(&mut capture, down * 0.4 + north);
    save("floodlights-night.png", &night);
    let lit = night.as_chunks::<4>().0.iter().filter(|p| p[..3].iter().any(|&c| c > 20)).count();
    let share = lit as f64 / f64::from(WIDTH * HEIGHT);
    // The foot is in the middle of the frame; a mast height off is some 22 pixels at this range.
    let (cx, cy) = (WIDTH / 2, HEIGHT / 2);
    // The mast's head stands over its foot, a sprite some 4 pixels across from here: the ground
    // is read just beside it.
    let foot = [(cx + 6, cy), (cx - 6, cy), (cx, cy + 6), (cx, cy - 6)]
        .map(|(x, y)| luma(&night, x, y))
        .iter()
        .sum::<f64>()
        / 4.0;
    let head = luma(&night, cx, cy);
    let off = |heights: f64| {
        let d = (heights * MAST_HEIGHT / 120.0 / (35f64.to_radians().tan()) * f64::from(WIDTH) / 2.0) as u32;
        [(cx + d, cy), (cx - d, cy), (cx, cy + d), (cx, cy - d)].map(|(x, y)| luma(&night, x, y))
    };
    let (one, two) = (off(1.0), off(2.0));
    eprintln!(
        "floodlights: {} at KJAC, {:.0}% of the frame lit; the head {head:.0}, by the foot {foot:.0}, a height off {one:?}, two {two:?}",
        masts.len(),
        share * 100.0
    );
    assert!(share > 0.5, "only {:.0}% of the frame lit", share * 100.0);
    assert!(foot > 40.0, "the ground under the mast is dark: {foot:.0}");
    // From above, the head shows as a bright point by the little light it sends up.
    assert!(head > foot, "the mast's head {head:.0} over the ground's {foot:.0}");
    // Somewhere in each direction it falls off; a neighbouring mast may light the far side.
    assert!(one.iter().fold(0.0_f64, |a, &b| a.max(b)) < foot + 1.0);
    assert!(two.iter().fold(f64::INFINITY, |a, &b| a.min(b)) < 0.9 * foot, "{two:?} against {foot}");
}
