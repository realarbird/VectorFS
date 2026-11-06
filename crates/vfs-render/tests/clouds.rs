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
    let Ok(mut capture) = Capture::new(WIDTH, HEIGHT) else {
        eprintln!("Skipping cloud test: no GPU adapter");
        return;
    };
    if capture.gpu().is_software_adapter() {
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
