//! Rain and snow on the GPU: heavy rain streaks the view, with or without temporal anti-aliasing;
//! snow shows; dry again, the frame is the dry frame, byte for byte; the ground hides what falls
//! beneath it.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{Capture, CloudLayer, Exposure, FrameInputs};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;
/// The share of the frame heavy rain must change. The overcast's own dither from frame to frame
/// changes about 0.003 of it.
const SHOWS: f64 = 0.03;
/// The same for heavy snow, whose flakes are fewer pixels than rain's streaks: about half the 0.031
/// it changes on lavapipe.
const SNOW_SHOWS: f64 = 0.015;

/// The share of pixels that differ by more than a few display levels.
fn changed(a: &[u8], b: &[u8]) -> f64 {
    let count = a
        .chunks(4)
        .zip(b.chunks(4))
        .filter(|(a, b)| a[..3].iter().zip(&b[..3]).any(|(a, b)| a.abs_diff(*b) > 3))
        .count();
    count as f64 / f64::from(WIDTH * HEIGHT)
}

/// How much brighter or darker the frame is on average, display levels a channel.
fn difference(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = a
        .chunks(4)
        .zip(b.chunks(4))
        .map(|(a, b)| a[..3].iter().zip(&b[..3]).map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>())
        .sum();
    sum as f64 / f64::from(3 * WIDTH * HEIGHT)
}

fn save(name: &str, pixels: &[u8]) {
    let Ok(dir) = std::env::var("VFS_RAIN_SHOTS") else { return };
    let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().and_then(|mut w| w.write_image_data(pixels)).expect("write png");
}

/// Each shot after `frames` frames at this rain; eight frames is one turn of the temporal jitter,
/// so shots a whole number of turns apart share a jitter.
fn shot(capture: &mut Capture, inputs: &FrameInputs, rain: f32, frames: usize) -> Vec<u8> {
    capture.renderer_mut().set_rain(rain);
    for _ in 1..frames {
        let _ = capture.frame(inputs).expect("warm-up");
    }
    capture.frame(inputs).expect("frame")
}

#[test]
fn heavy_rain_streaks_the_view_and_dry_air_leaves_it_alone() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 100.0)),
        forward: north.as_vec3(),
        up: up.as_vec3(),
        fov_y: 60.0f32.to_radians(),
        sun: (up * 0.6 + east * 0.8).normalize().as_vec3(),
        exposure: Exposure::Manual(30.0),
        dt: 1.0 / 60.0,
    };
    // Without clouds, which dither from frame to frame, each frame of a still view is the last.
    let dry = shot(&mut capture, &inputs, 0.0, 2);
    let _ = shot(&mut capture, &inputs, 1.0, 2);
    let dry_again = shot(&mut capture, &inputs, 0.0, 2);
    assert!(dry == dry_again, "dry air after rain is not the dry frame");

    // Rain falls from an overcast: its streaks show grey against the dim ground under it.
    capture.renderer_mut().set_clouds(Some(CloudLayer {
        base_m: 600.0,
        top_m: 1600.0,
        ground_m: 0.0,
        coverage: 1.0,
        visibility_m: 20_000.0,
        wind_ecef: glam::Vec3::ZERO,
    }));
    let dry = shot(&mut capture, &inputs, 0.0, 2);
    let wet = shot(&mut capture, &inputs, 1.0, 2);
    save("dry.png", &dry);
    save("rain.png", &wet);
    let share = changed(&wet, &dry);
    let strength = difference(&wet, &dry);
    eprintln!("heavy rain changes {share:.3} of the pixels, {strength:.3} levels on average");
    assert!(share > SHOWS, "heavy rain changes only {share:.3} of the pixels");

    // The streaks are drawn past the temporal pass, so its history doesn't wash them out: blended
    // into it, each lands somewhere new each frame and keeps only the current frame's share.
    capture.renderer_mut().set_temporal(true);
    let dry = shot(&mut capture, &inputs, 0.0, 16);
    let wet = shot(&mut capture, &inputs, 1.0, 8);
    save("rain-temporal.png", &wet);
    let temporal = difference(&wet, &dry);
    eprintln!("under temporal anti-aliasing, {temporal:.3} levels on average");
    assert!(
        temporal > 0.8 * strength,
        "temporal anti-aliasing washes the rain out: {temporal:.3} levels against {strength:.3}"
    );
}

/// Looking straight down from a hand's breadth above the ground, nearly every drop in the box is
/// under it, and the scene's depth hides them, upscaled or not.
#[test]
fn the_ground_hides_the_drops_beneath_it() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let mut inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 100.0)),
        forward: down.as_vec3(),
        up: north.as_vec3(),
        fov_y: 60.0f32.to_radians(),
        sun: (up * 0.6 + east * 0.8).normalize().as_vec3(),
        exposure: Exposure::Manual(30.0),
        dt: 1.0 / 60.0,
    };
    // From 100 m up, the drops below the eye show against the ground.
    let dry = shot(&mut capture, &inputs, 0.0, 2);
    let wet = shot(&mut capture, &inputs, 1.0, 2);
    let above = changed(&wet, &dry);
    inputs.eye_ecef = DVec3::from(to_ecef(lat, lon, 0.2));
    for scale in [1.0, 0.5] {
        capture.set_render_scale(scale);
        let dry = shot(&mut capture, &inputs, 0.0, 2);
        let wet = shot(&mut capture, &inputs, 1.0, 2);
        let hidden = changed(&wet, &dry);
        eprintln!("at render scale {scale}: {hidden:.4} of the pixels from 0.2 m, {above:.3} from 100 m");
        assert!(hidden < 0.05 * above, "drops under the ground show: {hidden:.4} of the pixels");
    }
}

/// Heavy snow under an overcast shows as flakes, and none after snow is the dry frame.
#[test]
fn heavy_snow_shows_and_none_after_it_is_the_dry_frame() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 100.0)),
        forward: north.as_vec3(),
        up: up.as_vec3(),
        fov_y: 60.0f32.to_radians(),
        sun: (up * 0.6 + east * 0.8).normalize().as_vec3(),
        exposure: Exposure::Manual(30.0),
        dt: 1.0 / 60.0,
    };
    let snow = |capture: &mut Capture, amount: f32, frames: usize| {
        capture.renderer_mut().set_snow(amount);
        for _ in 1..frames {
            let _ = capture.frame(&inputs).expect("warm-up");
        }
        capture.frame(&inputs).expect("frame")
    };
    let dry = snow(&mut capture, 0.0, 2);
    let _ = snow(&mut capture, 1.0, 2);
    let dry_again = snow(&mut capture, 0.0, 2);
    assert!(dry == dry_again, "no snow after snow is not the dry frame");

    capture.renderer_mut().set_clouds(Some(CloudLayer {
        base_m: 600.0,
        top_m: 1600.0,
        ground_m: 0.0,
        coverage: 1.0,
        visibility_m: 20_000.0,
        wind_ecef: glam::Vec3::ZERO,
    }));
    // Carried by a 5 m/s wind from the west.
    capture.renderer_mut().set_surface_wind((east * 5.0).as_vec3());
    let dry = snow(&mut capture, 0.0, 2);
    let snowing = snow(&mut capture, 1.0, 2);
    save("snow.png", &snowing);
    let share = changed(&snowing, &dry);
    let strength = difference(&snowing, &dry);
    eprintln!("heavy snow changes {share:.3} of the pixels, {strength:.3} levels on average");
    assert!(share > SNOW_SHOWS, "heavy snow changes only {share:.3} of the pixels");
}
