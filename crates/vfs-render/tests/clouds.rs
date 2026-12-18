//! The cloud layer on the GPU: it shows above the eye, shades the view where it is, and leaves a
//! clear sky alone.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{Capture, CloudLayer, Exposure, FrameInputs};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

fn shot(capture: &mut Capture, layer: Option<CloudLayer>) -> Vec<u8> {
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let eye = DVec3::from(to_ecef(lat, lon, 2_000.0));
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let inputs = FrameInputs {
        eye_ecef: eye,
        // Looking north and 12 degrees up, at a layer from 2 900 to 4 400 m.
        forward: (north * 0.978 + up * 0.208).normalize().as_vec3(),
        up: (up * 0.978 - north * 0.208).normalize().as_vec3(),
        fov_y: 60.0f32.to_radians(),
        sun: (up * 0.7 + east * 0.5 - north * 0.5).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    capture.renderer_mut().set_clouds(layer);
    let _ = capture.frame(&inputs).expect("warm-up");
    let pixels = capture.frame(&inputs).expect("frame");
    if let Ok(dir) = std::env::var("VFS_CLOUD_SHOTS") {
        let name = if layer.is_some() { "clouds.png" } else { "clear.png" };
        let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).expect("write png");
    }
    pixels
}

#[test]
fn a_cloud_layer_shows_above_and_a_clear_sky_stays_clear() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    if !capture.gpu().runs_capture_checks() {
        eprintln!("Skipping cloud test on software adapter ({})", capture.adapter());
        return;
    }
    capture.add_reference_ground();
    let clear = shot(&mut capture, None);
    let layer = CloudLayer {
        base_m: 2_900.0,
        top_m: 4_400.0,
        ground_m: 0.0,
        coverage: 0.55,
        visibility_m: 50_000.0,
        wind_ecef: glam::Vec3::ZERO,
        cirrus: 0.0,
        cirrus_m: 0.0,
    };
    let cloudy = shot(&mut capture, Some(layer));
    // The top half looks into the layer; the bottom half sees mostly ground below it.
    let changed = |rows: std::ops::Range<u32>| {
        let mut sum = 0.0;
        let mut count = 0.0;
        for y in rows {
            for x in 0..WIDTH {
                let i = ((y * WIDTH + x) * 4) as usize;
                sum += (0..3).map(|c| f64::from(clear[i + c].abs_diff(cloudy[i + c]))).sum::<f64>();
                count += 3.0;
            }
        }
        sum / count
    };
    let top = changed(0..HEIGHT / 3);
    assert!(top > 8.0, "the sky above changed by only {top} per channel");
    assert!(
        cloudy.iter().all(|v| *v < 255)
            || cloudy.chunks(4).filter(|p| p[0] == 255 && p[1] == 255).count() < cloudy.len() / 40
    );
    let again = shot(&mut capture, None);
    let still_clear = again.iter().zip(&clear).all(|(a, b)| a.abs_diff(*b) <= 1);
    assert!(still_clear, "turning the layer off leaves the frame as it was");
}

/// One frame of a fresh renderer after `frames` steps of `dt`, so the wind's drift is exact.
fn anchored_shot(eye_offset: DVec3, wind: glam::Vec3, frames: u32, dt: f32) -> Option<Vec<u8>> {
    let mut capture = Capture::for_test(WIDTH, HEIGHT)?;
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let eye = DVec3::from(to_ecef(lat, lon, 2_000.0)) + eye_offset;
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let inputs = FrameInputs {
        eye_ecef: eye,
        // Looking up into a layer from 2 900 to 4 400 m, with no ground in view.
        forward: (north * 0.8 + up * 0.6).normalize().as_vec3(),
        up: (up * 0.8 - north * 0.6).normalize().as_vec3(),
        fov_y: 60.0f32.to_radians(),
        sun: (up * 0.7 + east * 0.5 - north * 0.5).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt,
    };
    capture.renderer_mut().set_clouds(Some(CloudLayer {
        base_m: 2_900.0,
        top_m: 4_400.0,
        ground_m: 0.0,
        coverage: 0.55,
        visibility_m: 50_000.0,
        wind_ecef: wind,
        cirrus: 0.0,
        cirrus_m: 0.0,
    }));
    let mut pixels = Vec::new();
    for _ in 0..frames {
        pixels = capture.frame(&inputs).expect("frame");
    }
    Some(pixels)
}

fn mean_difference(a: &[u8], b: &[u8]) -> f64 {
    let sum: f64 = a
        .chunks(4)
        .zip(b.chunks(4))
        .flat_map(|(p, q)| (0..3).map(move |c| f64::from(p[c].abs_diff(q[c]))))
        .sum();
    sum / (a.len() / 4 * 3) as f64
}

/// The layer is a fixed field the wind carries: moving the eye 1 km east looks the same as the
/// wind carrying the layer 1 km west past a still eye, and different from either alone.
#[test]
fn moving_the_eye_matches_the_wind_carrying_the_layer_the_other_way() {
    let east = DVec3::from(ned_basis(43.6 * DEG, -110.7 * DEG)[1]);
    let d = east * 1_000.0;
    // Two half-second frames: the second frame's drift is the wind's speed in metres.
    let (frames, dt) = (2, 0.5);
    let Some(still) = anchored_shot(DVec3::ZERO, glam::Vec3::ZERO, frames, dt) else {
        eprintln!("Skipping cloud anchoring test: no GPU adapter");
        return;
    };
    let moved = anchored_shot(d, glam::Vec3::ZERO, frames, dt).expect("adapter");
    let blown = anchored_shot(DVec3::ZERO, (-d).as_vec3(), frames, dt).expect("adapter");
    let downwind = anchored_shot(DVec3::ZERO, d.as_vec3(), frames, dt).expect("adapter");
    let camera_change = mean_difference(&still, &moved);
    let wind_change = mean_difference(&still, &blown);
    let mismatch = mean_difference(&moved, &blown);
    let wrong_way = mean_difference(&moved, &downwind);
    eprintln!(
        "camera {camera_change:.3}, wind {wind_change:.3}, mismatch {mismatch:.3}, wrong way {wrong_way:.3}"
    );
    assert!(camera_change > 4.0, "moving the eye 1 km barely changed the clouds: {camera_change}");
    assert!(wind_change > 4.0, "the wind barely moved the clouds: {wind_change}");
    assert!(mismatch < camera_change * 0.1, "the eye and the wind disagree: {mismatch} vs {camera_change}");
    assert!(wrong_way > camera_change * 0.5, "the wind carried the layer upwind: {wrong_way}");
}

/// Clouds shade the ground below them. From 1 000 m, under a layer from 2 900 to 4 400 m, looking
/// down so that no ray reaches the layer itself, the only change clouds can make is the shadow
/// they cast: overcast, the ground is lit only by the light the layer scatters down, grey rather
/// than the clear sky's blue; broken, it is patched with shadow; a clear sky leaves it as it was.
#[test]
fn clouds_shade_the_ground_below_them() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 1_000.0)),
        // Looking north and 40 degrees down: the top of the frame is still below the horizon.
        forward: (north * 0.766 + down * 0.643).normalize().as_vec3(),
        up: (up * 0.766 + north * 0.643).normalize().as_vec3(),
        fov_y: 60.0f32.to_radians(),
        sun: (up * 0.8 + east * 0.6).normalize().as_vec3(),
        exposure: Exposure::Manual(10.0),
        dt: 1.0 / 60.0,
    };
    let layer = |coverage| CloudLayer {
        base_m: 2_900.0,
        top_m: 4_400.0,
        ground_m: 0.0,
        coverage,
        visibility_m: 50_000.0,
        wind_ecef: glam::Vec3::ZERO,
        cirrus: 0.0,
        cirrus_m: 0.0,
    };
    let mut shot = |layer: Option<CloudLayer>, name: &str| {
        capture.renderer_mut().set_clouds(layer);
        let _ = capture.frame(&inputs).expect("warm-up");
        let pixels = capture.frame(&inputs).expect("frame");
        if let Ok(dir) = std::env::var("VFS_CLOUD_SHOTS") {
            let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).expect("write png");
        }
        pixels
    };
    let clear = shot(None, "shade-clear.png");
    let overcast = shot(Some(layer(1.0)), "shade-overcast.png");
    let broken = shot(Some(layer(0.45)), "shade-broken.png");
    let clear_again = shot(None, "shade-clear-again.png");
    assert!(clear == clear_again, "a clear sky after clouds is not the clear sky");
    // Each pixel's brightness under cloud against under a clear sky.
    let ratios = |cloudy: &[u8]| -> Vec<f64> {
        cloudy
            .chunks(4)
            .zip(clear.chunks(4))
            .map(|(a, b)| {
                let luma = |p: &[u8]| p[..3].iter().map(|&c| f64::from(c)).sum::<f64>();
                luma(a) / luma(b).max(1.0)
            })
            .collect()
    };
    let below = |r: &[f64], under: f64| r.iter().filter(|&&r| r < under).count() as f64 / r.len() as f64;
    let mean = |r: &[f64]| r.iter().sum::<f64>() / r.len() as f64;
    let (overcast_ratios, broken_ratios) = (ratios(&overcast), ratios(&broken));
    let (dimmer, dim) = (below(&overcast_ratios, 0.9), mean(&overcast_ratios));
    let patched = below(&broken_ratios, 0.7);
    eprintln!("overcast: {dimmer:.3} dimmer, {dim:.2} of clear; broken shades {patched:.3}");
    assert!(dimmer > 0.95 && dim < 0.75, "overcast dims {dimmer:.3} of the ground, to {dim:.2} of clear");
    assert!(patched > 0.1 && patched < 0.9, "broken cloud shades {patched:.3} of the ground");
    // Overcast light is the sun's, diffused through the layer: grey, not the clear sky's blue.
    let tint = |pixels: &[u8]| {
        let sum = |c: usize| pixels.chunks(4).map(|p| f64::from(p[c])).sum::<f64>();
        sum(2) / sum(0).max(1.0)
    };
    let (grey, sunny) = (tint(&overcast), tint(&clear));
    eprintln!("blue over red: overcast {grey:.2}, clear {sunny:.2}");
    assert!(grey < 1.5 * sunny, "overcast ground is blue: {grey:.2} blue to red against {sunny:.2} in sun");
}

/// A cloud layer dims the haze beneath it: the air under an overcast is lit only by what comes
/// through the cloud. From 1 000 m looking at ground 5 to 30 km off, under a layer no ray reaches,
/// the distant ground's brightness, mostly the haze in front of it, drops under overcast.
#[test]
fn a_cloud_layer_dims_the_haze_beneath_it() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let pitch = 12.0f64.to_radians();
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 1_000.0)),
        // Looking north and 12 degrees down with a 20 degree view: the top edge is 2 degrees
        // below the horizon, so every pixel is distant ground and its haze.
        forward: (north * pitch.cos() + down * pitch.sin()).as_vec3(),
        up: (up * pitch.cos() + north * pitch.sin()).as_vec3(),
        fov_y: 20.0f32.to_radians(),
        sun: (up * 0.8 + east * 0.6).normalize().as_vec3(),
        exposure: Exposure::Manual(10.0),
        dt: 1.0 / 60.0,
    };
    let mut shot = |layer: Option<CloudLayer>| {
        capture.renderer_mut().set_clouds(layer);
        let _ = capture.frame(&inputs).expect("warm-up");
        capture.frame(&inputs).expect("frame")
    };
    let clear = shot(None);
    let overcast = shot(Some(CloudLayer {
        base_m: 2_900.0,
        top_m: 4_400.0,
        ground_m: 0.0,
        coverage: 1.0,
        visibility_m: 50_000.0,
        wind_ecef: glam::Vec3::ZERO,
        cirrus: 0.0,
        cirrus_m: 0.0,
    }));
    let mean = |pixels: &[u8]| {
        pixels.chunks(4).map(|p| p[..3].iter().map(|&c| f64::from(c)).sum::<f64>()).sum::<f64>()
    };
    let dimmed = mean(&overcast) / mean(&clear);
    eprintln!("distant ground under overcast: {dimmed:.2} of clear");
    // With the haze still sunlit it kept 0.75 of its brightness.
    assert!(dimmed < 0.6, "distant ground under overcast keeps {dimmed:.2} of its clear brightness");
}

/// Blue over red of the upper third of a frame looking `pitch` degrees up from 300 m under an
/// overcast whose base is 600 m up, in `haze` (visibility and the haze layer's top, metres) if any.
fn deck_tint(capture: &mut Capture, pitch: f64, haze: Option<(f32, f32)>) -> f64 {
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let renderer = capture.renderer_mut();
    renderer.set_clouds(Some(CloudLayer {
        base_m: 600.0,
        top_m: 2_100.0,
        ground_m: 0.0,
        coverage: 1.0,
        visibility_m: 20_000.0,
        wind_ecef: glam::Vec3::ZERO,
        cirrus: 0.0,
        cirrus_m: 0.0,
    }));
    let (visibility, top) = haze.unwrap_or((50_000.0, 0.0));
    renderer.set_visibility(visibility, top);
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 300.0)),
        forward: (north * pitch.to_radians().cos() + up * pitch.to_radians().sin()).normalize().as_vec3(),
        up: up.as_vec3(),
        fov_y: 40.0f32.to_radians(),
        sun: (up * 0.5 + east * 0.6 - north * 0.62).normalize().as_vec3(),
        exposure: Exposure::Manual(20.0),
        dt: 1.0 / 60.0,
    };
    let _ = capture.frame(&inputs).expect("warm-up");
    let pixels = capture.frame(&inputs).expect("frame");
    let rows = (WIDTH * HEIGHT / 3 * 4) as usize;
    let sum = |c: usize| pixels[..rows].chunks(4).map(|p| f64::from(p[c])).sum::<f64>();
    sum(2) / sum(0).max(1.0)
}

/// An overcast seen from below is grey, as the light it sheds on the ground is, not the clear
/// sky's blue; seen through haze below it, the haze's light lies over it rather than the clear
/// sky showing through it.
#[test]
fn an_overcast_is_grey_from_below_in_clear_air_and_through_haze() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let clear = deck_tint(&mut capture, 20.0, None);
    // Looking 50 degrees up, about half the deck's light gets through the haze: where a clear sky
    // showing through it would be bluest.
    let hazy = deck_tint(&mut capture, 50.0, Some((2_000.0, 600.0)));
    eprintln!("blue over red under an overcast: {clear:.3} in clear air, {hazy:.3} through haze");
    assert!(clear < 1.08, "an overcast from below is blue: {clear:.3}");
    assert!(hazy < 1.03, "an overcast through haze is blue: {hazy:.3}");
}

/// Luminance of each band of three rows, top to bottom, looking just above the horizon from
/// 300 m under a deck of `coverage` whose base is 600 m up, in 6.4 km visibility.
fn horizon_profile(capture: &mut Capture, coverage: f32) -> Vec<f64> {
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    capture.renderer_mut().set_clouds(Some(CloudLayer {
        base_m: 600.0,
        top_m: 2_100.0,
        ground_m: 0.0,
        coverage,
        visibility_m: 6_437.0,
        wind_ecef: glam::Vec3::ZERO,
        cirrus: 0.0,
        cirrus_m: 0.0,
    }));
    capture.renderer_mut().set_visibility(50_000.0, 0.0);
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 300.0)),
        forward: (north + up * 0.05).normalize().as_vec3(),
        up: up.as_vec3(),
        fov_y: 20.0f32.to_radians(),
        sun: (up * 0.5 + east * 0.6 - north * 0.62).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let _ = capture.frame(&inputs).expect("warm-up");
    let pixels = capture.frame(&inputs).expect("frame");
    let band = 3;
    (0..HEIGHT / band)
        .map(|b| {
            let rows = &pixels[(b * band * WIDTH * 4) as usize..((b + 1) * band * WIDTH * 4) as usize];
            let lum =
                |p: &[u8]| 0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2]);
            rows.chunks(4).map(lum).sum::<f64>() / f64::from(band * WIDTH)
        })
        .collect()
}

/// Under an overcast in 6.4 km visibility the deck runs on to the horizon: the strip just above
/// it is no brighter than the deck a few degrees up. Fading distant cloud by distance whatever the
/// coverage opened a band of clear sky there (19% brighter in this view).
#[test]
fn an_overcast_runs_on_to_the_horizon() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let profile = horizon_profile(&mut capture, 1.0);
    // The horizon is the first band much darker than the one above it: the ground.
    let horizon = (1..profile.len()).find(|&i| profile[i] < 0.85 * profile[i - 1]).expect("a horizon");
    let deck = profile[10..20].iter().sum::<f64>() / 10.0;
    let strip = profile[horizon - 5..horizon].iter().copied().fold(0.0, f64::max);
    eprintln!("overcast: the deck a few degrees up {deck:.1}, just above the horizon {strip:.1}");
    assert!(horizon > 25, "the horizon at band {horizon}");
    assert!(strip < 1.08 * deck, "a bright band at the horizon: {strip:.1} against {deck:.1}");
}

/// Looking at a sun 8 degrees up from 300 m under an overcast whose base is 600 m up: the
/// brightest pixel, the deck's median above the horizon, the brightest band of rows just above
/// the horizon, and the brightest band of the distant ground just below it, by luminance.
/// From 300 m under an overcast 600 to 2 100 m, looking north at a sun 8 degrees up behind it,
/// the view rolled `roll` radians to the right.
fn low_sun_frame(capture: &mut Capture, roll: f64, name: &str) -> Vec<u8> {
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    capture.renderer_mut().set_clouds(Some(CloudLayer {
        base_m: 600.0,
        top_m: 2_100.0,
        ground_m: 0.0,
        coverage: 1.0,
        visibility_m: 20_000.0,
        wind_ecef: glam::Vec3::ZERO,
        cirrus: 0.0,
        cirrus_m: 0.0,
    }));
    capture.renderer_mut().set_visibility(50_000.0, 0.0);
    let sun_up = 8.0f64.to_radians();
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 300.0)),
        forward: (north + up * 0.07).normalize().as_vec3(),
        up: (up * roll.cos() + east * roll.sin()).as_vec3(),
        fov_y: 30.0f32.to_radians(),
        sun: (north * sun_up.cos() + up * sun_up.sin()).normalize().as_vec3(),
        exposure: Exposure::Manual(6.0),
        dt: 1.0 / 60.0,
    };
    let _ = capture.frame(&inputs).expect("warm-up");
    let pixels = capture.frame(&inputs).expect("frame");
    if let Ok(dir) = std::env::var("VFS_CLOUD_SHOTS") {
        let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).expect("write png");
    }
    pixels
}

fn luminance(p: &[u8]) -> f64 {
    0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])
}

fn low_sun_under_overcast(capture: &mut Capture) -> (f64, f64, f64, f64) {
    let pixels = low_sun_frame(capture, 0.0, "low-sun.png");
    let lum = luminance;
    let rows: Vec<f64> = (0..HEIGHT)
        .map(|y| {
            let row = &pixels[(y * WIDTH * 4) as usize..((y + 1) * WIDTH * 4) as usize];
            row.chunks(4).map(lum).sum::<f64>() / f64::from(WIDTH)
        })
        .collect();
    // The horizon, from the view: 4 degrees of pitch and the dip from 300 m (0.56 degrees) below
    // the centre, at 6 rows a degree. Two rows short of it, so no ground counts as deck.
    let pitch = 0.07f64.atan().to_degrees() + (2.0 * 300.0 / 6_371_000.0f64).sqrt().to_degrees();
    let horizon = (f64::from(HEIGHT) / 2.0 + pitch * f64::from(HEIGHT) / 30.0) as usize - 2;
    let mut deck: Vec<f64> = pixels[..(horizon as u32 * WIDTH * 4) as usize].chunks(4).map(lum).collect();
    let brightest = deck.iter().copied().fold(0.0, f64::max);
    deck.sort_by(f64::total_cmp);
    let median = deck[deck.len() / 2];
    let band = rows[horizon.saturating_sub(12)..horizon].iter().copied().fold(0.0, f64::max);
    let ground = rows[horizon + 3..horizon + 10].iter().copied().fold(0.0, f64::max);
    (brightest, median, band, ground)
}

/// A low sun behind an overcast shows neither its disc nor a bright band along the horizon: the
/// deck is opaque to the sun, and the sun lights it only from above. Nor does the air over the
/// distant ground glow towards the sun, which it can't see.
#[test]
fn a_low_sun_does_not_shine_through_an_overcast() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let (brightest, median, band, ground) = low_sun_under_overcast(&mut capture);
    eprintln!(
        "low sun under an overcast: brightest {brightest:.1}, deck median {median:.1}, horizon band {band:.1}, \
         ground below it {ground:.1}"
    );
    assert!(brightest < 1.3 * median, "the sun shows through the deck: {brightest:.1} against {median:.1}");
    assert!(band < 1.15 * median, "a bright band along the horizon: {band:.1} against {median:.1}");
    assert!(ground < median, "the distant ground glows towards the sun: {ground:.1} against {median:.1}");
}

/// Rolled, the horizon crosses the reduced march's rows on odd and even ones alike. Where a
/// reduced texel holds only ground, the sky pixel beside it takes none of that texel's empty
/// march: no rim of the bright clear sky behind the deck runs along the horizon.
#[test]
fn no_rim_of_clear_sky_runs_along_a_tilted_horizon() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let pixels = low_sun_frame(&mut capture, 12f64.to_radians(), "low-sun-rolled.png");
    let at = |x: u32, y: u32| luminance(&pixels[((y * WIDTH + x) * 4) as usize..]);
    // Down each column to where the ground starts, much darker than the deck; the sky just above
    // it against the deck a few rows higher.
    let mut worst = 0.0f64;
    let mut columns = 0;
    for x in 0..WIDTH {
        let deck = at(x, 0);
        let Some(ground) = (1..HEIGHT).find(|&y| at(x, y) < 0.6 * deck) else { continue };
        if ground < 12 {
            continue;
        }
        let reference = at(x, ground - 8);
        let rim = (ground - 2..ground).map(|y| at(x, y)).fold(0.0, f64::max);
        worst = worst.max(rim / reference);
        columns += 1;
    }
    eprintln!("over {columns} columns, the sky just above the horizon at most {worst:.3} of the deck above");
    assert!(columns > WIDTH / 2, "the horizon shows in only {columns} columns");
    assert!(worst < 1.12, "a rim of clear sky along the horizon: {worst:.3} of the deck");
}

/// Cirrus: a thin sheet of ice streaks at 9 km. Looking up into a clear sky it breaks the sky's
/// smooth gradient into streaks; with no cumulus cover the layer draws it alone, and the ground
/// stays as under a clear sky, with no shadow nor dimmed sky light.
#[test]
fn cirrus_streaks_a_clear_sky_and_leaves_the_ground_alone() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let cirrus = CloudLayer {
        base_m: 2_900.0,
        top_m: 4_400.0,
        ground_m: 0.0,
        coverage: 0.0,
        visibility_m: 50_000.0,
        wind_ecef: glam::Vec3::ZERO,
        cirrus: 0.6,
        cirrus_m: 9_000.0,
    };
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let mut look_up = |layer: Option<CloudLayer>, sun: DVec3, name: &str| {
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, 2_000.0)),
            forward: (north * 0.8 + up * 0.6).normalize().as_vec3(),
            up: (up * 0.8 - north * 0.6).normalize().as_vec3(),
            fov_y: 60.0f32.to_radians(),
            sun: sun.normalize().as_vec3(),
            exposure: Exposure::Manual(8.0),
            dt: 1.0 / 60.0,
        };
        capture.renderer_mut().set_clouds(layer);
        let _ = capture.frame(&inputs).expect("warm-up");
        let pixels = capture.frame(&inputs).expect("frame");
        if let Ok(dir) = std::env::var("VFS_CLOUD_SHOTS") {
            let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).expect("write png");
        }
        pixels
    };
    let ahead = up * 0.5 + east * 0.3 + north * 0.8;
    let clear = look_up(None, ahead, "cirrus-none.png");
    let streaked = look_up(Some(cirrus), ahead, "cirrus.png");
    // How much neighbouring pixels differ, along rows and down columns: a clear sky's gradient
    // barely changes from one to the next.
    let texture = |p: &[u8]| {
        let luma = |x: u32, y: u32| {
            let i = ((y * WIDTH + x) * 4) as usize;
            (0..3).map(|c| f64::from(p[i + c])).sum::<f64>() / 3.0
        };
        let mut sum = 0.0;
        for y in 0..HEIGHT - 1 {
            for x in 0..WIDTH - 1 {
                sum += (luma(x + 1, y) - luma(x, y)).abs() + (luma(x, y + 1) - luma(x, y)).abs();
            }
        }
        sum / f64::from((WIDTH - 1) * (HEIGHT - 1))
    };
    let (smooth, streaks) = (texture(&clear), texture(&streaked));
    eprintln!("neighbouring pixels differ by {smooth:.2} under a clear sky, {streaks:.2} under cirrus");
    assert!(streaks > 2.0 * smooth + 0.3, "{streaks:.2} against {smooth:.2}");
    assert!(mean_difference(&clear, &streaked) > 2.0);
    // With the sun behind, the sheet is no darker than the blue sky it covers: ice scatters at
    // every angle and many times over.
    let behind = up * 0.5 - north * 0.8;
    let mean = |p: &[u8]| {
        p.chunks(4).map(|q| (0..3).map(|c| f64::from(q[c])).sum::<f64>() / 3.0).sum::<f64>()
            / f64::from(WIDTH * HEIGHT)
    };
    let (blue, veiled) = (
        mean(&look_up(None, behind, "cirrus-none-away.png")),
        mean(&look_up(Some(cirrus), behind, "cirrus-away.png")),
    );
    eprintln!("away from the sun: clear sky {blue:.1}, under cirrus {veiled:.1}");
    assert!(veiled >= blue, "{veiled:.1} against {blue:.1}");
    // Looking out with ground in view: the sky above changes, the ground under it not at all.
    let plain = shot(&mut capture, None);
    let high = shot(&mut capture, Some(cirrus));
    let rows = |p: &[u8], rows: std::ops::Range<u32>| -> Vec<u8> {
        p[(rows.start * WIDTH * 4) as usize..(rows.end * WIDTH * 4) as usize].to_vec()
    };
    let ground = rows(&plain, HEIGHT * 3 / 4..HEIGHT)
        .iter()
        .zip(rows(&high, HEIGHT * 3 / 4..HEIGHT))
        .all(|(a, b)| a.abs_diff(b) <= 1);
    assert!(ground, "cirrus alone changed the ground");
    assert!(mean_difference(&rows(&plain, 0..HEIGHT / 4), &rows(&high, 0..HEIGHT / 4)) > 1.0);
}
