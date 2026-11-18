//! Temporal upscaling on the GPU: a scene rendered at half size and upscaled over a few frames
//! comes closer to the full-size frame than one frame's samples can, and settles on a still view.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{Capture, Exposure, FrameInputs, MIN_RENDER_SCALE};

const WIDTH: u32 = 192;
const HEIGHT: u32 = 96;

/// A rolled view across the horizon, so its edge crosses pixel rows as a staircase.
fn view() -> FrameInputs {
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let eye = DVec3::from(to_ecef(lat, lon, 300.0));
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let roll = 8.0 * DEG;
    let up = (-down * roll.cos() + east * roll.sin()).as_vec3();
    FrameInputs {
        eye_ecef: eye,
        forward: north.as_vec3(),
        up,
        fov_y: 30.0f32.to_radians(),
        sun: (-down * 0.6 + east * 0.8).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    }
}

/// Mean absolute Laplacian of luma: how much fine detail a frame holds.
fn detail(pixels: &[u8]) -> f64 {
    let luma = |x: u32, y: u32| {
        let i = ((y * WIDTH + x) * 4) as usize;
        0.2126 * f64::from(pixels[i]) + 0.7152 * f64::from(pixels[i + 1]) + 0.0722 * f64::from(pixels[i + 2])
    };
    let mut sum = 0.0;
    for y in 1..HEIGHT - 1 {
        for x in 1..WIDTH - 1 {
            sum +=
                (4.0 * luma(x, y) - luma(x - 1, y) - luma(x + 1, y) - luma(x, y - 1) - luma(x, y + 1)).abs();
        }
    }
    sum / f64::from((WIDTH - 2) * (HEIGHT - 2))
}

/// Mean absolute difference per channel.
fn difference(a: &[u8], b: &[u8]) -> f32 {
    a.iter().zip(b).map(|(x, y)| f32::from(x.abs_diff(*y))).sum::<f32>() / a.len() as f32
}

/// The last of `frames` frames with temporal anti-aliasing `temporal` at render `scale`.
fn settled(scale: f32, temporal: bool, frames: usize) -> Option<Vec<u8>> {
    settled_sharpened(scale, temporal, frames, true)
}

fn settled_sharpened(scale: f32, temporal: bool, frames: usize, sharpen: bool) -> Option<Vec<u8>> {
    let mut capture = Capture::for_test(WIDTH, HEIGHT)?;
    capture.add_reference_ground();
    capture.set_render_scale(scale);
    capture.renderer_mut().set_temporal(temporal);
    capture.renderer_mut().set_upscale_sharpening(sharpen);
    let mut last = Vec::new();
    for _ in 0..frames {
        last = capture.frame(&view()).expect("frame");
    }
    Some(last)
}

#[test]
fn half_size_upscaled_over_frames_comes_closer_to_full_size_than_one_frame_can() {
    let Some(reference) = settled(1.0, true, 24) else { return };
    let upscaled = settled(0.5, true, 24).expect("a second capture");
    let spatial = settled(0.5, false, 2).expect("a third capture");
    assert_eq!(upscaled.len(), (WIDTH * HEIGHT * 4) as usize);
    let (temporal_error, spatial_error) =
        (difference(&upscaled, &reference), difference(&spatial, &reference));
    assert!(temporal_error < 4.0, "upscaled frame is {temporal_error} per channel from full size");
    assert!(
        temporal_error < spatial_error,
        "temporal upscaling ({temporal_error}) is no closer to full size than one frame ({spatial_error})"
    );
}

#[test]
fn an_upscaled_still_view_settles() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else { return };
    capture.add_reference_ground();
    capture.set_render_scale(0.5);
    capture.renderer_mut().set_temporal(true);
    let mut last = Vec::new();
    for _ in 0..24 {
        last = capture.frame(&view()).expect("frame");
    }
    let next = capture.frame(&view()).expect("one more");
    let change = difference(&last, &next);
    assert!(change < 1.5, "a still upscaled view keeps changing by {change} per channel");
}

#[test]
fn the_render_scale_is_clamped_and_sets_the_render_size() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else { return };
    capture.set_render_scale(0.5);
    assert_eq!(capture.renderer_mut().render_size(), (WIDTH / 2, HEIGHT / 2));
    capture.set_render_scale(0.1);
    assert_eq!(capture.renderer_mut().render_scale(), MIN_RENDER_SCALE);
    capture.set_render_scale(f32::NAN);
    assert_eq!(capture.renderer_mut().render_scale(), 1.0);
    assert_eq!(capture.renderer_mut().render_size(), (WIDTH, HEIGHT));
    // A frame at each size draws without validation errors.
    capture.add_reference_ground();
    capture.frame(&view()).expect("full size");
    capture.set_render_scale(0.75);
    assert_eq!(capture.renderer_mut().render_size(), (144, 72));
    capture.frame(&view()).expect("three quarters");
    // The upscaler's shader is where hot reload looks for it, as embedded.
    let reloads = capture.reload();
    assert!(reloads.rebuilt.is_empty() && reloads.failed.is_empty(), "{reloads:?}");
}

#[test]
fn sharpening_restores_detail_to_an_upscaled_frame_without_moving_it_from_full_size() {
    let Some(reference) = settled(1.0, true, 24) else { return };
    let sharp = settled_sharpened(0.5, true, 24, true).expect("a second capture");
    let soft = settled_sharpened(0.5, true, 24, false).expect("a third capture");
    let (sharp_detail, soft_detail, full_detail) = (detail(&sharp), detail(&soft), detail(&reference));
    assert!(
        sharp_detail > soft_detail,
        "sharpening added no detail: {sharp_detail:.3} sharpened, {soft_detail:.3} not, {full_detail:.3} at full size"
    );
    // Not past what full size holds, by more than the dither's noise.
    assert!(
        sharp_detail < 1.15 * full_detail,
        "oversharpened: {sharp_detail:.3} sharpened, {full_detail:.3} at full size"
    );
    let (sharp_error, soft_error) = (difference(&sharp, &reference), difference(&soft, &reference));
    assert!(
        sharp_error < 1.25 * soft_error + 0.05,
        "sharpening moved the frame from full size: {sharp_error:.3} sharpened, {soft_error:.3} not"
    );
}
