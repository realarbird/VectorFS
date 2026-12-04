//! The stars on the GPU. Turned so that Sirius stands overhead, it is the brightest point of a
//! narrow view straight up, at its centre; half a degree more of the Earth's turn moves it; by day
//! the sky hides it.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{Capture, Exposure, FrameInputs};

const SIZE: u32 = 180;
/// Sirius in J2000: right ascension and declination, degrees.
const SIRIUS: (f64, f64) = (101.2871, -16.7161);
/// Where Sirius stands overhead: under its declination, at this longitude.
const LONGITUDE: f64 = 30.0;
/// The exposure an eye adapted to the dark reaches: middle grey (0.18) at the darkest adapted EV,
/// -13 (post.rs).
const NIGHT: Exposure = Exposure::Manual(0.18 * 8192.0);

fn shot(capture: &mut Capture, sidereal: f64, day: bool) -> Vec<u8> {
    let exposure = if day { Exposure::Auto { compensation_ev: 0.0 } } else { NIGHT };
    shot_with(capture, sidereal, day, 4.0, exposure)
}

/// Straight up from where Sirius stands overhead at `sidereal`, by night or by day.
fn shot_with(capture: &mut Capture, sidereal: f64, day: bool, fov_deg: f32, exposure: Exposure) -> Vec<u8> {
    let (lat, lon) = (SIRIUS.1 * DEG, LONGITUDE * DEG);
    let [north, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 10.0)),
        forward: up.as_vec3(),
        up: north.as_vec3(),
        fov_y: fov_deg.to_radians(),
        // By day 60 degrees up, out of a view straight up; by night far below the horizon.
        sun: if day { (up * 0.866 + north * 0.5).as_vec3() } else { (-up).as_vec3() },
        exposure,
        // Long frames, so the exposure adapts to the night in a few dozen.
        dt: 0.5,
    };
    capture.renderer_mut().set_sidereal_angle(sidereal);
    // As the window draws: a two-pixel sprite is sampled at pixel centres, and only the temporal
    // pass's jitter, averaged over frames, gives each its whole light.
    capture.renderer_mut().set_temporal(true);
    // Let the exposure settle.
    for _ in 0..40 {
        capture.frame(&inputs).expect("frame");
    }
    capture.frame(&inputs).expect("frame")
}

/// The brightest pixel, and how much its 5 by 5 neighbourhood rises over the frame's median in
/// all: a star's light, however its sprite falls on the pixels.
fn brightest(pixels: &[u8]) -> ((u32, u32), f64) {
    let luma: Vec<f64> =
        pixels.chunks(4).map(|p| p[..3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0).collect();
    let (index, _) = luma.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
    let mut sorted = luma.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    let (x, y) = (index as u32 % SIZE, index as u32 / SIZE);
    let mut glow = 0.0;
    for v in y.saturating_sub(2)..(y + 3).min(SIZE) {
        for u in x.saturating_sub(2)..(x + 3).min(SIZE) {
            glow += (luma[(v * SIZE + u) as usize] - median).max(0.0);
        }
    }
    ((x, y), glow)
}

#[test]
fn sirius_stands_where_the_catalogue_and_the_sidereal_angle_put_it() {
    let Some(mut capture) = Capture::for_test(SIZE, SIZE) else {
        return;
    };
    // A star at right ascension a stands over longitude a minus the sidereal angle.
    let overhead = (SIRIUS.0 - LONGITUDE) * DEG;
    let night = shot(&mut capture, overhead, false);
    if let Ok(dir) = std::env::var("VFS_STAR_SHOTS") {
        let file = std::fs::File::create(std::path::Path::new(&dir).join("narrow.png")).expect("png");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), SIZE, SIZE);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().and_then(|mut w| w.write_image_data(&night)).expect("write png");
    }
    let ((x, y), above) = brightest(&night);
    eprintln!("night: brightest at ({x}, {y}), {above:.0} over the median");
    assert!(above > 150.0, "the brightest point is only {above:.0} over the sky");
    assert!(x.abs_diff(SIZE / 2) <= 2 && y.abs_diff(SIZE / 2) <= 2, "Sirius at ({x}, {y})");

    // Half a degree more of the Earth's turn carries it some 22 pixels across a 4 degree view.
    let turned = shot(&mut capture, overhead + 0.5 * DEG, false);
    let ((tx, ty), _) = brightest(&turned);
    let moved = f64::from(tx.abs_diff(x)).hypot(f64::from(ty.abs_diff(y)));
    assert!((15.0..30.0).contains(&moved), "turning half a degree moved Sirius {moved:.1} pixels");

    // A full turn brings the same frame back.
    let again = shot(&mut capture, overhead + std::f64::consts::TAU, false);
    let ((ax, ay), _) = brightest(&again);
    assert_eq!((ax, ay), (x, y));

    // By day the sky outshines it: the view with Sirius at its centre is the view with the Earth
    // turned 5 degrees on and Sirius gone from it, to within a level.
    let day = shot(&mut capture, overhead, true);
    let gone = shot(&mut capture, overhead + 5.0 * DEG, true);
    let centre = SIZE / 2;
    let mut most = 0;
    for v in centre - 4..centre + 4 {
        for u in centre - 4..centre + 4 {
            let i = ((v * SIZE + u) * 4) as usize;
            for c in 0..3 {
                most = most.max(day[i + c].abs_diff(gone[i + c]));
            }
        }
    }
    assert!(most <= 1, "Sirius changes the day sky by {most} levels");
}

/// A 10 degree view straight up at night, its pixels about a 1080p window's at 60 degrees, adapting
/// as the window does: Sirius overhead shows, faintly. How bright a night sky's stars read hangs on
/// how dark the eye may adapt (`DARKEST_ADAPTED_EV`, -16 EV since the user's choice).
#[test]
fn sirius_shows_at_a_windows_pixel_size() {
    let Some(mut capture) = Capture::for_test(SIZE, SIZE) else {
        return;
    };
    let auto = Exposure::Auto { compensation_ev: 0.0 };
    let pixels = shot_with(&mut capture, (SIRIUS.0 - LONGITUDE) * DEG, false, 10.0, auto);
    if let Ok(dir) = std::env::var("VFS_STAR_SHOTS") {
        let file = std::fs::File::create(std::path::Path::new(&dir).join("wide.png")).expect("png");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), SIZE, SIZE);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).expect("write png");
    }
    let luma: Vec<f64> =
        pixels.chunks(4).map(|p| p[..3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0).collect();
    let mut sorted = luma.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    let points = luma.iter().filter(|&&l| l > median + 20.0).count();
    eprintln!("wide: median {median:.1}, brightest {:.1}, {points} pixels 20 over", sorted[sorted.len() - 1]);
    assert!(sorted[sorted.len() - 1] > median + 8.0, "Sirius is not visible in a 10 degree view");
}
