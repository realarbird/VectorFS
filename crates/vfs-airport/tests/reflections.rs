//! The airport's lights in wet pavement: from 150 m out on KJAC's final at night, a wet runway
//! mirrors its lamps below them on the screen; dry again, the frame is the dry frame, byte for
//! byte. In the flare, the lamps just ahead mirror too, and every reflection fades out rather than
//! ending at an edge.

use std::sync::Arc;

use vfs_airport::{AirportPass, Geometry, LightKind};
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

fn save(name: &str, pixels: &[u8]) {
    let Ok(dir) = std::env::var("VFS_AIRPORT_SHOTS") else { return };
    let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().and_then(|mut w| w.write_image_data(pixels)).expect("write png");
}

/// Pixels with a channel brighter than 60, and the mean row of those.
fn lit(pixels: &[u8]) -> (usize, f64) {
    let rows: Vec<u32> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, p)| p[..3].iter().any(|&c| c > 60))
        .map(|(i, _)| i as u32 / WIDTH)
        .collect();
    let mean = rows.iter().map(|&r| f64::from(r)).sum::<f64>() / rows.len().max(1) as f64;
    (rows.len(), mean)
}

#[test]
fn a_wet_runway_mirrors_its_lights_below_them() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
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
    let [_, _, down] = ned_basis(r.lat, r.lon).map(DVec3::from_array);
    let threshold = DVec3::from(to_ecef(r.lat, r.lon, GROUND));
    let along = (DVec3::from(to_ecef(r.end_lat, r.end_lon, GROUND)) - threshold).normalize();
    let eye = threshold - along * 150.0 - down * 150.0 * 3f64.to_radians().tan();
    let middle = threshold + along * (0.5 * r.length);
    let forward = (middle - eye).normalize();
    let up = (-down - forward * forward.dot(-down)).normalize();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: up.as_vec3(),
        fov_y: 30f32.to_radians(),
        sun: (down * 0.5 + along).normalize().as_vec3(),
        // The dark-adapted eye.
        exposure: Exposure::Manual(0.18 * 8192.0),
        dt: 1.0 / 60.0,
    };
    let mut shot = |wetness: f32| {
        capture.renderer_mut().set_wetness(wetness);
        capture.frame(&inputs).expect("warm-up frame");
        capture.frame(&inputs).expect("measurement frame")
    };
    let dry = shot(0.0);
    let wet = shot(1.0);
    let dry_again = shot(0.0);
    save("dry.png", &dry);
    save("wet.png", &wet);
    assert!(dry == dry_again, "dry pavement after rain is not the dry frame");
    let (dry_lit, _) = lit(&dry);
    let (wet_lit, _) = lit(&wet);
    // Where the wet frame is lit and the dry one isn't: the reflections. Most should hang below a
    // lamp: a lit pixel of the dry frame higher up its column, within 40 rows; the rest spread
    // sideways from it.
    let bright = |p: &[u8; 4]| p[..3].iter().any(|&c| c > 60);
    let dry_px = dry.as_chunks::<4>().0;
    let wet_px = wet.as_chunks::<4>().0;
    // Bloom spreads a little of any added light everywhere, so a pixel counts as reflected only
    // where some channel rose by more than 40 levels.
    let added: Vec<(u32, u32)> = (0..WIDTH * HEIGHT)
        .filter(|&i| {
            let (w, d) = (&wet_px[i as usize], &dry_px[i as usize]);
            bright(w) && w[..3].iter().zip(&d[..3]).any(|(w, d)| w.saturating_sub(*d) > 40)
        })
        .map(|i| (i % WIDTH, i / WIDTH))
        .collect();
    let hanging = added
        .iter()
        .filter(|&&(x, y)| {
            (y.saturating_sub(40)..y).any(|above| bright(&dry_px[(above * WIDTH + x) as usize]))
        })
        .count();
    eprintln!(
        "lit pixels: {dry_lit} dry, {wet_lit} wet; {} added, {hanging} of them below a lamp",
        added.len()
    );
    // Nothing reflects nearer than the runway's start: the threshold's row on the screen, from the
    // angle below the view's centre that the threshold lies at.
    let towards = (threshold - eye).normalize();
    let below = towards.dot(forward).acos().min(f64::from(inputs.fov_y));
    let threshold_row = f64::from(HEIGHT) / 2.0 * (1.0 + below.tan() / (0.5 * f64::from(inputs.fov_y)).tan());
    let nearest = added.iter().map(|&(_, y)| f64::from(y)).fold(0.0, f64::max);
    eprintln!("the threshold at row {threshold_row:.1}; the nearest reflection at row {nearest:.0}");
    assert!(dry_lit > 50, "the dry night shows only {dry_lit} lit pixels");
    assert!(nearest < threshold_row + 3.0, "a reflection lies before the runway, at row {nearest:.0}");
    assert!(added.len() > 100, "a wet runway adds only {} lit pixels", added.len());
    assert!(
        hanging * 10 > added.len() * 7,
        "only {hanging} of {} reflected pixels hang below a lamp",
        added.len()
    );
}

/// Where `point` falls on the screen, in pixels, for an eye at `eye` looking along `forward`.
fn on_screen(point: DVec3, eye: DVec3, forward: DVec3, up: DVec3, fov_y: f64) -> (f64, f64) {
    let right = forward.cross(up);
    let v = point - eye;
    let depth = v.dot(forward);
    let tan = (0.5 * fov_y).tan();
    let aspect = f64::from(WIDTH) / f64::from(HEIGHT);
    let x = v.dot(right) / (depth * tan * aspect);
    let y = v.dot(up) / (depth * tan);
    (0.5 * (1.0 + x) * f64::from(WIDTH), 0.5 * (1.0 - y) * f64::from(HEIGHT))
}

/// From 12 m over the threshold, the old quad dropped every lamp nearer than 75 m: its reflection
/// would have begun past the eye. Each still mirrors, and its reflection doesn't end at an edge:
/// going down its column into the dark, the added light fades rather than falling off a cliff.
#[test]
fn close_lamps_mirror_and_their_reflections_fade_out() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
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
    let lights = Geometry::build(&airport, Some("19"), &Flat).lights;
    controller.set_airport(Some(airport), Some("19".into()));
    let [_, _, down] = ned_basis(r.lat, r.lon).map(DVec3::from_array);
    let threshold = DVec3::from(to_ecef(r.lat, r.lon, GROUND));
    let along = (DVec3::from(to_ecef(r.end_lat, r.end_lon, GROUND)) - threshold).normalize();
    let height = 12.0;
    let eye = threshold - down * height;
    let forward = (threshold + along * 80.0 - eye).normalize();
    let up = (-down - forward * forward.dot(-down)).normalize();
    let fov_y = 60f64.to_radians();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: up.as_vec3(),
        fov_y: fov_y as f32,
        sun: (down * 0.5 + along).normalize().as_vec3(),
        exposure: Exposure::Manual(0.18 * 8192.0),
        dt: 1.0 / 60.0,
    };
    let mut shot = |wetness: f32| {
        capture.renderer_mut().set_wetness(wetness);
        capture.frame(&inputs).expect("warm-up frame");
        capture.frame(&inputs).expect("measurement frame")
    };
    let dry = shot(0.0);
    let wet = shot(1.0);
    save("close-dry.png", &dry);
    save("close-wet.png", &wet);
    let dry_px = dry.as_chunks::<4>().0;
    let wet_px = wet.as_chunks::<4>().0;
    let added = |x: u32, y: u32| {
        let i = (y * WIDTH + x) as usize;
        let rise = wet_px[i][..3].iter().zip(&dry_px[i][..3]).map(|(w, d)| w.saturating_sub(*d));
        rise.max().unwrap_or(0)
    };
    // The edge lamps in view within 150 m, and their level distances.
    let near: Vec<(f64, (f64, f64))> = lights
        .iter()
        .filter(|l| l.kind == LightKind::Edge && (l.ecef - eye).dot(forward) > 0.0)
        .map(|l| {
            let level = (l.ecef - eye) - down * (l.ecef - eye).dot(down);
            (level.length(), on_screen(l.ecef, eye, forward, up, fov_y))
        })
        .filter(|&(reach, (x, y))| {
            reach < 150.0 && (8.0..f64::from(WIDTH) - 8.0).contains(&x) && y < f64::from(HEIGHT) - 30.0
        })
        .collect();
    // Those the old quad dropped: nearer than the eye's height over twice two spreads of slope,
    // 0.16.
    let close: Vec<(f64, f64)> =
        near.iter().filter(|&&(reach, _)| reach < height / 0.16).map(|&(_, at)| at).collect();
    let mirrored = close
        .iter()
        .filter(|&&(x, y)| {
            let (column, row) = (x.round() as u32, y.round() as u32);
            (column - 3..=column + 3).any(|x| (row + 2..row + 30).any(|y| added(x, y) > 40))
        })
        .count();
    // Down their columns into the dark (to no more than 20 levels added), the steepest step. A
    // distant lamp's whole reflection is a few pixels long, so only near ones are long enough to
    // fade.
    let cliff = near
        .iter()
        .flat_map(|&(_, (x, y))| {
            let (column, row) = (x.round() as u32, y.round() as u32);
            (column - 3..=column + 3).flat_map(move |x| (row..HEIGHT - 1).map(move |y| (x, y)))
        })
        .filter(|&(x, y)| added(x, y + 1) <= 20)
        .map(|(x, y)| added(x, y).saturating_sub(added(x, y + 1)))
        .max()
        .unwrap_or(0);
    eprintln!(
        "{} edge lamps in view within 150 m, {} of them close and {mirrored} of those mirrored; \
         the steepest step into the dark {cliff}",
        near.len(),
        close.len()
    );
    assert!(close.len() >= 2, "only {} close edge lamps in view", close.len());
    assert!(mirrored == close.len(), "only {mirrored} of {} close edge lamps mirror", close.len());
    assert!(cliff <= 30, "a reflection ends {cliff} levels above the dark");
}
