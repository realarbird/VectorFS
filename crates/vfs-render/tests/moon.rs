//! The moon on the GPU: a disc lit by the sun from where the sun is, so its phase follows. Full
//! with the sun behind the eye, half lit on the sun's side at a quarter.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{Capture, Exposure, FrameInputs};

const SIZE: u32 = 160;

/// The disc's mean brightness on its eastern and western halves, looking north at the moon 30
/// degrees up with the sun towards `sun` (east, north, up).
fn halves(capture: &mut Capture, sun: [f64; 3]) -> (f64, f64) {
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let eye = DVec3::from(to_ecef(lat, lon, 2_000.0));
    let towards = (north * 30f64.to_radians().cos() + up * 30f64.to_radians().sin()).normalize();
    capture.renderer_mut().set_moon(Some(eye + towards * 384_400e3));
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: towards.as_vec3(),
        up: (up - towards * towards.dot(up)).normalize().as_vec3(),
        // The disc is about half a degree across: some 40 pixels of a 2 degree view.
        fov_y: 2.0f32.to_radians(),
        sun: (east * sun[0] + north * sun[1] + up * sun[2]).normalize().as_vec3(),
        exposure: Exposure::Manual(13.0),
        dt: 1.0 / 60.0,
    };
    capture.frame(&inputs).expect("frame");
    let pixels = capture.frame(&inputs).expect("frame");
    let (mut e, mut w) = ((0.0, 0), (0.0, 0));
    let centre = SIZE as i32 / 2;
    for y in centre - 12..centre + 12 {
        for x in centre - 12..centre + 12 {
            let i = ((y as u32 * SIZE + x as u32) * 4) as usize;
            let luma = pixels[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0;
            // Looking north, east is to the right.
            let half = if x >= centre { &mut e } else { &mut w };
            half.0 += luma;
            half.1 += 1;
        }
    }
    (e.0 / f64::from(e.1), w.0 / f64::from(w.1))
}

#[test]
fn the_moon_is_lit_on_the_suns_side() {
    let Some(mut capture) = Capture::for_test(SIZE, SIZE) else {
        return;
    };
    // Full: the sun opposite the moon, 30 degrees under the southern horizon.
    let (east, west) = halves(&mut capture, [0.0, -0.866, -0.5]);
    eprintln!("full: east {east:.1}, west {west:.1}");
    assert!(
        east > 60.0 && west > 60.0 && (east - west).abs() < 0.15 * east,
        "full moon {east:.1} / {west:.1}"
    );
    // A quarter: the sun at right angles to the moon, east of it and under the horizon.
    let (east, west) = halves(&mut capture, [0.8, 0.3, -0.52]);
    eprintln!("quarter: east {east:.1}, west {west:.1}");
    assert!(east > 3.0 * west + 10.0, "a quarter moon lit {east:.1} east against {west:.1} west");
}
