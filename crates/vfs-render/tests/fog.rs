//! Low visibility on the GPU: in 2 km haze the ground's contrast washes out to the haze's own
//! light; back at the clear atmosphere's visibility the frame is the clear frame, byte for byte.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{Capture, Exposure, FrameInputs};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

/// The spread of brightness across the frame.
fn spread(pixels: &[u8]) -> f64 {
    let luma: Vec<f64> =
        pixels.chunks(4).map(|p| p[..3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0).collect();
    let mean = luma.iter().sum::<f64>() / luma.len() as f64;
    (luma.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / luma.len() as f64).sqrt()
}

#[test]
fn haze_washes_out_the_distance_and_clear_air_leaves_the_frame_alone() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let pitch = 4.0f64.to_radians();
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 300.0)),
        // Looking north, 4 degrees down: ground from 1 km out to the horizon, a strip of sky.
        forward: (north * pitch.cos() + down * pitch.sin()).as_vec3(),
        up: (up * pitch.cos() + north * pitch.sin()).as_vec3(),
        fov_y: 30.0f32.to_radians(),
        sun: (up * 0.6 + east * 0.8).normalize().as_vec3(),
        exposure: Exposure::Manual(10.0),
        dt: 1.0 / 60.0,
    };
    let mut shot = |visibility: f32| {
        // A hazy layer up to 1 000 m over the ground.
        capture.renderer_mut().set_visibility(visibility, 1_000.0);
        let _ = capture.frame(&inputs).expect("warm-up");
        capture.frame(&inputs).expect("frame")
    };
    let clear = shot(50_000.0);
    let hazy = shot(2_000.0);
    let again = shot(50_000.0);
    assert!(clear == again, "clear air after haze is not the clear frame");
    let (sharp, washed) = (spread(&clear), spread(&hazy));
    eprintln!("brightness spread: {sharp:.1} clear, {washed:.1} in 2 km haze");
    assert!(washed < 0.5 * sharp, "2 km haze leaves {washed:.1} of {sharp:.1} spread");
    if let Ok(dir) = std::env::var("VFS_FOG_SHOTS") {
        for (name, pixels) in [("clear.png", &clear), ("hazy.png", &hazy)] {
            let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header().and_then(|mut w| w.write_image_data(pixels)).expect("write png");
        }
    }
}
