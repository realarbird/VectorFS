//! GPU time per pass: each pass the renderer records is timed under its name, and timing changes
//! nothing in the frame.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{Capture, CloudLayer, Exposure, FrameInputs};

const WIDTH: u32 = 96;
const HEIGHT: u32 = 64;

fn view() -> FrameInputs {
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let eye = DVec3::from(to_ecef(lat, lon, 300.0));
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    FrameInputs {
        eye_ecef: eye,
        forward: (north * 0.97 + down * 0.24).normalize().as_vec3(),
        up: (-down).as_vec3(),
        fov_y: 40.0f32.to_radians(),
        sun: (-down * 0.6 + east * 0.8).normalize().as_vec3(),
        exposure: Exposure::Auto { compensation_ev: 0.0 },
        dt: 1.0 / 60.0,
    }
}

/// A capture of the reference ground with every optional pass on: clouds, occlusion, temporal.
fn scene() -> Option<Capture> {
    let mut capture = Capture::for_test(WIDTH, HEIGHT)?;
    capture.add_reference_ground();
    let renderer = capture.renderer_mut();
    renderer.set_clouds(Some(CloudLayer {
        base_m: 1500.0,
        top_m: 2500.0,
        ground_m: 0.0,
        coverage: 0.5,
        visibility_m: 30_000.0,
        wind_ecef: glam::Vec3::ZERO,
    }));
    renderer.set_occlusion(true);
    renderer.set_temporal(true);
    Some(capture)
}

#[test]
fn every_pass_is_timed_under_its_name() {
    let Some(mut capture) = scene() else { return };
    if !capture.set_gpu_timing(true) {
        eprintln!("Skipping: {} has no timestamp queries", capture.adapter());
        assert!(capture.gpu_times().is_none());
        return;
    }
    // A frame recorded before timing went on has nothing to read; time two to be sure the second
    // reads its own.
    for _ in 0..2 {
        capture.time_frame(&view()).unwrap();
    }
    let times = capture.gpu_times().expect("timing is on");
    let names: Vec<_> = times.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        [
            "sky view",
            "aerial perspective",
            "sky irradiance",
            "terrain shadow",
            "gbuffer",
            "occlusion",
            "lighting",
            "clouds",
            "transparent",
            "temporal",
            "exposure",
            "bloom",
            "tonemap",
        ]
    );
    for (name, ms) in &times {
        assert!(ms.is_finite() && *ms >= 0.0 && *ms < 10_000.0, "{name}: {ms} ms");
    }
    assert!(times.iter().map(|(_, ms)| ms).sum::<f64>() > 0.0, "{times:?}");

    capture.set_gpu_timing(false);
    assert!(capture.gpu_times().is_none());
}

#[test]
fn timing_changes_nothing_in_the_frame() {
    let (Some(mut plain), Some(mut timed)) = (scene(), scene()) else { return };
    if !timed.set_gpu_timing(true) {
        eprintln!("Skipping: {} has no timestamp queries", timed.adapter());
        return;
    }
    for _ in 0..3 {
        let a = plain.frame(&view()).unwrap();
        let b = timed.frame(&view()).unwrap();
        assert!(a == b, "a timed frame differs from the same frame untimed");
    }
}

/// The window's way: frames are not waited for, and each look takes the newest that has finished.
#[test]
fn finished_frames_are_taken_without_waiting() {
    let Some(mut capture) = scene() else { return };
    if !capture.set_gpu_timing(true) {
        eprintln!("Skipping: {} has no timestamp queries", capture.adapter());
        return;
    }
    // More frames than readbacks, none read: the frames past them go untimed, without errors.
    for _ in 0..6 {
        capture.time_frame(&view()).unwrap();
    }
    let times = capture.poll_gpu_times().expect("a finished frame");
    assert!(times.iter().any(|(name, _)| *name == "gbuffer"), "{times:?}");
    assert!(capture.poll_gpu_times().is_none(), "nothing has finished since");
    capture.time_frame(&view()).unwrap();
    assert!(capture.poll_gpu_times().is_some(), "a readback was free again");
}
