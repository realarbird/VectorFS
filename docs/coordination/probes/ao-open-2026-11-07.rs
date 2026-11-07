use glam::DVec3;
use vfs_core::{
    geodesy::{ned_basis, to_ecef},
    math::DEG,
};
use vfs_render::{Capture, Exposure, FrameInputs};

#[test]
fn unoccluded_ground_keeps_its_light_at_grazing_views() {
    let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let (width, height) = (320, 240);
    let mut capture = Capture::new(width, height).expect("review requires a working adapter");
    eprintln!("independent AO adapter: {}", capture.adapter());
    capture.add_reference_ground();
    let mean = |pixels: &[u8]| {
        let mut sum = 0.0;
        for y in 110..130 {
            for x in 120..200 {
                let i = ((y * width + x) * 4) as usize;
                sum += f64::from(pixels[i]) * 0.2126
                    + f64::from(pixels[i + 1]) * 0.7152
                    + f64::from(pixels[i + 2]) * 0.0722;
            }
        }
        sum / 1600.0
    };
    let mut failures = Vec::new();
    for altitude in [1.0, 10.0] {
        for degrees in [5.0f64, 15.0, 30.0, 60.0, 85.0] {
            let a = degrees * DEG;
            let input = FrameInputs {
                eye_ecef: DVec3::from(to_ecef(lat, lon, altitude)),
                forward: (north * a.cos() - up * a.sin()).as_vec3(),
                up: up.as_vec3(),
                fov_y: 30.0f32.to_radians(),
                sun: (-north * 0.7 + east * 0.6 + up * 0.38).normalize().as_vec3(),
                exposure: Exposure::Manual(10.0),
                dt: 1.0 / 60.0,
            };
            capture.renderer_mut().set_occlusion(false);
            capture.frame(&input).unwrap();
            let off = capture.frame(&input).unwrap();
            capture.renderer_mut().set_occlusion(true);
            capture.frame(&input).unwrap();
            let on = capture.frame(&input).unwrap();
            let (on, off) = (mean(&on), mean(&off));
            eprintln!(
                "independent AO open altitude={altitude} angle={degrees}: on={on:.4} off={off:.4} loss={:.3}%",
                100.0 * (off - on) / off
            );
            if off - on > 0.5 + 0.01 * off {
                failures.push((altitude, degrees, on, off));
            }
        }
    }
    assert!(failures.is_empty(), "unoccluded ground lost sky light: {failures:?}");
}
