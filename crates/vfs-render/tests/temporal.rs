//! Temporal anti-aliasing on the GPU: a still view settles instead of crawling, without losing
//! the horizon.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{Capture, Exposure, FrameInputs};

const WIDTH: u32 = 256;
const HEIGHT: u32 = 128;

fn view() -> FrameInputs {
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let eye = DVec3::from(to_ecef(lat, lon, 300.0));
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    // A rolled view, so the horizon crosses pixel rows as a staircase.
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

fn luma(pixels: &[u8], x: u32, y: u32) -> f32 {
    let i = ((y * WIDTH + x) * 4) as usize;
    0.2126 * f32::from(pixels[i]) + 0.7152 * f32::from(pixels[i + 1]) + 0.0722 * f32::from(pixels[i + 2])
}

/// Pixels in the middle columns that sit clearly between the sky and ground levels.
fn intermediate(pixels: &[u8]) -> usize {
    let sky = luma(pixels, WIDTH / 2, 4);
    let ground = luma(pixels, WIDTH / 2, HEIGHT - 4);
    let (low, high) = (sky.min(ground), sky.max(ground));
    let margin = 0.15 * (high - low);
    let mut count = 0;
    for y in 0..HEIGHT {
        for x in WIDTH / 4..WIDTH * 3 / 4 {
            let l = luma(pixels, x, y);
            if l > low + margin && l < high - margin {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn temporal_antialiasing_settles_on_a_still_view() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    if !capture.gpu().runs_capture_checks() {
        eprintln!("Skipping temporal test on software adapter ({})", capture.adapter());
        return;
    }
    capture.add_reference_ground();
    let inputs = view();
    let _ = capture.frame(&inputs).expect("warm-up");
    let hard = intermediate(&capture.frame(&inputs).expect("one frame"));

    capture.renderer_mut().set_temporal(true);
    let mut last = Vec::new();
    for _ in 0..24 {
        last = capture.frame(&inputs).expect("temporal frame");
    }
    // The hazy horizon is soft either way; the hard edges are checked with a model in vfs-model.
    let soft = intermediate(&last);
    assert!(soft + soft / 4 >= hard, "temporal blending lost edge detail: {hard} without, {soft} with");

    let next = capture.frame(&inputs).expect("one more");
    let change: f32 =
        last.iter().zip(&next).map(|(a, b)| f32::from(a.abs_diff(*b))).sum::<f32>() / last.len() as f32;
    assert!(change < 1.5, "a still view keeps changing by {change} per channel");
}

/// After [`vfs_render::Renderer::restart`], frames don't depend on how many frames with no time
/// step came before it: not the jitter phase, the temporal history, the clouds' march or drift, or
/// the exposure. The bench restarts each shot after its streaming frames, whose number depends on
/// how fast the build renders. Without the restart, the same frames differ.
#[test]
fn a_restart_forgets_how_many_still_frames_came_before() {
    use vfs_render::CloudLayer;
    let shot = |still: usize, restart: bool| -> Option<Vec<u8>> {
        let mut capture = Capture::for_test(WIDTH, HEIGHT)?;
        capture.add_reference_ground();
        let renderer = capture.renderer_mut();
        renderer.set_temporal(true);
        renderer.set_clouds(Some(CloudLayer {
            base_m: 1_500.0,
            top_m: 3_000.0,
            ground_m: 0.0,
            coverage: 0.55,
            visibility_m: 50_000.0,
            wind_ecef: glam::Vec3::new(8.0, 3.0, 0.0),
            cirrus: 0.0,
            cirrus_m: 0.0,
        }));
        let moving = FrameInputs { exposure: Exposure::Auto { compensation_ev: 0.0 }, dt: 0.5, ..view() };
        let still_inputs = FrameInputs { dt: 0.0, ..moving };
        for _ in 0..still {
            capture.frame(&still_inputs).expect("still frame");
        }
        if restart {
            capture.renderer_mut().restart();
        }
        let mut last = Vec::new();
        for _ in 0..4 {
            last = capture.frame(&moving).expect("frame");
        }
        Some(last)
    };
    let Some(after_three) = shot(3, true) else { return };
    assert!(shot(6, true).unwrap() == after_three, "restarted after 3 and after 6 still frames");
    assert!(shot(3, false).unwrap() != shot(6, false).unwrap(), "without a restart, the frames differ");
}

/// After a restart a view's frames don't depend on the view drawn before it: the exposure adapts
/// from the restarted view's own light, as a new renderer's does, rather than easing from the last
/// view's. The bench takes its shots one after another in one renderer, and a change to one shot
/// had shown, by a level, in the next.
#[test]
fn a_restart_forgets_the_exposure_of_the_view_before() {
    let target = FrameInputs { exposure: Exposure::Auto { compensation_ev: 0.0 }, dt: 0.5, ..view() };
    // The same place at dusk: a far darker frame for the exposure to adapt to first.
    let dusk = FrameInputs { sun: (target.sun - target.up * 1.2).normalize(), ..target };
    let shot = |before: Option<&FrameInputs>| -> Option<Vec<u8>> {
        let mut capture = Capture::for_test(WIDTH, HEIGHT)?;
        capture.add_reference_ground();
        if let Some(before) = before {
            for _ in 0..8 {
                capture.frame(before).expect("frame before");
            }
        }
        capture.renderer_mut().restart();
        let mut last = Vec::new();
        for _ in 0..4 {
            last = capture.frame(&target).expect("frame");
        }
        Some(last)
    };
    let Some(fresh) = shot(None) else { return };
    assert!(shot(Some(&dusk)).unwrap() == fresh, "the exposure remembered the darker view");
}
