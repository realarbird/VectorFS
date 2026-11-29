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
        cirrus: 0.0,
        cirrus_m: 0.0,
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
        cirrus: 0.0,
        cirrus_m: 0.0,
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

/// Counts pixels brightened or darkened by at least 3 display levels (mean RGB) from `dry` to
/// `wet`, skipping a small radius around the centre when the solar disc sits there.
fn luminance_shifts(dry: &[u8], wet: &[u8], skip_sun_centre: bool) -> (usize, usize, i32, i32) {
    let mut brighter = 0;
    let mut darker = 0;
    let mut max_pos = 0;
    let mut max_neg = 0;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if skip_sun_centre {
                let dx = x as f32 - WIDTH as f32 * 0.5;
                let dy = y as f32 - HEIGHT as f32 * 0.5;
                if dx * dx + dy * dy < 10.0 * 10.0 {
                    continue;
                }
            }
            let i = ((y * WIDTH + x) * 4) as usize;
            let d = (i32::from(dry[i]) + i32::from(dry[i + 1]) + i32::from(dry[i + 2])) / 3;
            let w = (i32::from(wet[i]) + i32::from(wet[i + 1]) + i32::from(wet[i + 2])) / 3;
            let delta = w - d;
            if delta >= 3 {
                brighter += 1;
                max_pos = max_pos.max(delta);
            } else if delta <= -3 {
                darker += 1;
                max_neg = max_neg.min(delta);
            }
        }
    }
    (brighter, darker, max_pos, max_neg)
}

/// Looking into or away from a low sun through sunlit haze, snow and rain scatter the sun forward
/// and diffusely rather than showing darker than the haze behind them; under overcast or at night
/// they dim with the scene.
#[test]
fn backlit_snow_and_rain_do_not_darken_sunlit_haze() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let eye = DVec3::from(to_ecef(lat, lon, 100.0));
    let el = 15.0f64.to_radians();
    let low_sun = (east * el.cos() + up * el.sin()).normalize();
    let capture_pair = |capture: &mut Capture,
                        inputs: &FrameInputs,
                        vis_m: f32,
                        clouds: Option<CloudLayer>,
                        snow: f32,
                        rain: f32| {
        capture.renderer_mut().set_clouds(clouds);
        capture.renderer_mut().set_visibility(vis_m, 1000.0);
        capture.renderer_mut().set_surface_wind((north * 3.0).as_vec3());
        capture.renderer_mut().set_snow(0.0);
        capture.renderer_mut().set_rain(0.0);
        let _ = capture.frame(inputs).expect("dry warm-up");
        let dry = capture.frame(inputs).expect("dry");
        capture.renderer_mut().set_snow(snow);
        capture.renderer_mut().set_rain(rain);
        let _ = capture.frame(inputs).expect("wet warm-up");
        let wet = capture.frame(inputs).expect("wet");
        (dry, wet)
    };

    // 1. Backlit snow looking straight into a 15° sun through 5 km sunlit haze.
    let backlit_sun = FrameInputs {
        eye_ecef: eye,
        forward: low_sun.as_vec3(),
        up: up.as_vec3(),
        fov_y: 50.0f32.to_radians(),
        sun: low_sun.as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let (dry, wet) = capture_pair(&mut capture, &backlit_sun, 5_000.0, None, 1.0, 0.0);
    save("snow-backlit-5km.png", &wet);
    let (brighter, darker, max_pos, max_neg) = luminance_shifts(&dry, &wet, true);
    eprintln!(
        "backlit snow 5 km haze: brighter={brighter} (max +{max_pos}), darker={darker} (max {max_neg})"
    );
    assert!(brighter > 30, "backlit snow barely shows in 5 km haze: only {brighter} brighter pixels");
    assert_eq!(darker, 0, "backlit snow darkens sunlit 5 km haze: {darker} pixels (max {max_neg})");

    // 2. Backlit snow looking level towards the 15° sun in thick 2 km haze.
    let backlit_horizon = FrameInputs { forward: east.as_vec3(), ..backlit_sun };
    let (dry, wet) = capture_pair(&mut capture, &backlit_horizon, 2_000.0, None, 1.0, 0.0);
    save("snow-backlit-2km.png", &wet);
    let (brighter, darker, max_pos, max_neg) = luminance_shifts(&dry, &wet, false);
    eprintln!(
        "backlit snow 2 km haze: brighter={brighter} (max +{max_pos}), darker={darker} (max {max_neg})"
    );
    assert!(brighter > 30, "backlit snow barely shows in 2 km haze: only {brighter} brighter pixels");
    assert_eq!(darker, 0, "backlit snow darkens sunlit 2 km haze: {darker} pixels (max {max_neg})");

    // 3. Front-lit snow looking away from the 15° sun in 2 km haze (without sin(elev) dimming).
    let frontlit = FrameInputs { forward: (-east + up * 0.15).normalize().as_vec3(), ..backlit_sun };
    let (dry, wet) = capture_pair(&mut capture, &frontlit, 2_000.0, None, 1.0, 0.0);
    let (brighter, darker, max_pos, max_neg) = luminance_shifts(&dry, &wet, false);
    eprintln!(
        "frontlit snow 2 km haze: brighter={brighter} (max +{max_pos}), darker={darker} (max {max_neg})"
    );
    assert!(brighter > 20, "frontlit snow barely shows in 2 km haze: only {brighter} brighter pixels");
    assert_eq!(darker, 0, "frontlit snow darkens sunlit 2 km haze: {darker} pixels (max {max_neg})");

    // 4. Backlit rain looking into the 15° sun through 5 km sunlit haze.
    let (dry, wet) = capture_pair(&mut capture, &backlit_sun, 5_000.0, None, 0.0, 1.0);
    save("rain-backlit-5km.png", &wet);
    let (brighter, darker, max_pos, max_neg) = luminance_shifts(&dry, &wet, true);
    eprintln!(
        "backlit rain 5 km haze: brighter={brighter} (max +{max_pos}), darker={darker} (max {max_neg})"
    );
    assert!(brighter > 30, "backlit rain barely shows in 5 km haze: only {brighter} brighter pixels");
    assert_eq!(darker, 0, "backlit rain darkens sunlit 5 km haze: {darker} pixels (max {max_neg})");

    // 5. Under an overcast the cloud shadow dims backlit snow with the rest of the air.
    let clear_mean: f64 = {
        let (_, wet) = capture_pair(&mut capture, &backlit_sun, 5_000.0, None, 1.0, 0.0);
        wet.chunks(4).map(|p| f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])).sum::<f64>()
            / f64::from(3 * WIDTH * HEIGHT)
    };
    let ovc = CloudLayer {
        base_m: 600.0,
        top_m: 1600.0,
        ground_m: 0.0,
        coverage: 1.0,
        visibility_m: 20_000.0,
        wind_ecef: glam::Vec3::ZERO,
        cirrus: 0.0,
        cirrus_m: 0.0,
    };
    let (ovc_dry, ovc_wet) = capture_pair(&mut capture, &backlit_sun, 5_000.0, Some(ovc), 1.0, 0.0);
    let ovc_mean: f64 =
        ovc_wet.chunks(4).map(|p| f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])).sum::<f64>()
            / f64::from(3 * WIDTH * HEIGHT);
    let (_, _, ovc_max_pos, _) = luminance_shifts(&ovc_dry, &ovc_wet, false);
    eprintln!(
        "overcast backlit snow: clear mean {clear_mean:.1}, ovc mean {ovc_mean:.1}, max delta +{ovc_max_pos}"
    );
    assert!(
        ovc_mean < 0.7 * clear_mean,
        "overcast did not dim backlit scene: {ovc_mean:.1} vs {clear_mean:.1}"
    );
    assert!(ovc_max_pos < 40, "overcast snow stayed sunlit-bright (+{ovc_max_pos} over overcast haze)");

    // 6. Night snow stays dark.
    let night = FrameInputs {
        forward: east.as_vec3(),
        sun: (east * el.cos() - up * el.sin()).normalize().as_vec3(),
        exposure: Exposure::Manual(8192.0),
        ..backlit_sun
    };
    let (dry, wet) = capture_pair(&mut capture, &night, 2_000.0, None, 1.0, 0.0);
    let (brighter, darker, max_pos, max_neg) = luminance_shifts(&dry, &wet, false);
    eprintln!("night snow 2 km haze: brighter={brighter} (+{max_pos}), darker={darker} ({max_neg})");
    assert_eq!(brighter, 0, "night snow glowed: {brighter} pixels (max +{max_pos})");
    assert_eq!(darker, 0, "night snow darkened: {darker} pixels (max {max_neg})");
}
