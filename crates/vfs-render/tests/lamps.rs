//! A lamp lights the ground under it at night, by the inverse square of its distance, and only
//! within its cone and short of its hood.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{Capture, Exposure, FrameInputs, Hood, Lamp};

const SIZE: u32 = 96;

/// The frame looking straight down from 30 m over the reference ground at night, with a 60 degree
/// field: the ground under the eye is at the middle, and the frame is 34.6 m across there.
fn night_down(lamps: &[Lamp]) -> Option<Vec<u8>> {
    let mut capture = Capture::for_test(SIZE, SIZE)?;
    capture.add_reference_ground();
    capture.renderer_mut().set_lamps(lamps);
    let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
    let [north, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 30.0)),
        forward: down.as_vec3(),
        up: north.as_vec3(),
        fov_y: 60f32.to_radians(),
        // An hour or so after sunset: the sun well below the horizon.
        sun: (down * 0.5 + north).normalize().as_vec3(),
        exposure: Exposure::Manual(600.0),
        dt: 1.0 / 60.0,
    };
    let _ = capture.frame(&inputs).expect("warm-up");
    Some(capture.frame(&inputs).expect("frame"))
}

/// A lamp `height` metres over the ground under the eye, pointing straight down.
fn lamp(height: f64, intensity_cd: f32) -> Lamp {
    let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
    let down = DVec3::from_array(ned_basis(lat, lon)[2]);
    Lamp {
        position_ecef: DVec3::from(to_ecef(lat, lon, height)),
        direction_ecef: down.as_vec3(),
        intensity_cd,
        colour: [1.0, 0.95, 0.85],
        inner: 10f32.to_radians(),
        outer: 20f32.to_radians(),
        hood: None,
    }
}

/// Mean green of a 5 x 5 block centred `dx` pixels right of the middle.
fn green(pixels: &[u8], dx: i32) -> f32 {
    let (cx, cy) = (SIZE as i32 / 2 + dx, SIZE as i32 / 2);
    let mut sum = 0.0;
    for y in cy - 2..=cy + 2 {
        for x in cx - 2..=cx + 2 {
            sum += f32::from(pixels[((y * SIZE as i32 + x) * 4 + 1) as usize]);
        }
    }
    sum / 25.0
}

#[test]
fn a_lamp_lights_the_ground_by_the_inverse_square_and_only_inside_its_cone() {
    let Some(dark) = night_down(&[]) else { return };
    let near = night_down(&[lamp(10.0, 60_000.0)]).unwrap();
    let far = night_down(&[lamp(20.0, 240_000.0)]).unwrap();
    // 12 m out on the ground is 33 pixels from the middle: outside both cones (3.6 m and 7.3 m).
    let outside = (12.0 / 34.64 * SIZE as f32) as i32;
    let (unlit, under_near, under_far) = (green(&dark, 0), green(&near, 0), green(&far, 0));
    eprintln!(
        "unlit {unlit}, under the lamp at 10 m {under_near} and at 20 m {under_far}, \
         outside the cone {} and {}",
        green(&near, outside),
        green(&far, outside)
    );
    assert!(unlit < 8.0, "the night ground is not dark: {unlit}");
    assert!(under_near > unlit + 60.0, "the lamp does not light the ground: {under_near}");
    // Four times the intensity at twice the height lights the ground equally.
    assert!((under_far - under_near).abs() <= 3.0, "{under_near} at 10 m, {under_far} at 20 m");
    for frame in [&near, &far] {
        assert!((green(frame, outside) - unlit).abs() <= 2.0, "light outside the cone");
    }
}

/// A lamp lights nothing behind it, and nothing on a surface facing away from it, even inside
/// its cone: one pointing up from 10 m over the ground, and one 5 m under the ground pointing up
/// at its underside.
#[test]
fn a_lamp_lights_nothing_behind_it_or_facing_away() {
    let Some(dark) = night_down(&[]) else { return };
    let above = lamp(10.0, 60_000.0);
    let pointing_up = Lamp { direction_ecef: -above.direction_ecef, ..above };
    let below = Lamp { position_ecef: lamp(-5.0, 60_000.0).position_ecef, ..pointing_up };
    for lamp in [pointing_up, below] {
        let lit = night_down(&[lamp]).unwrap();
        assert!((green(&lit, 0) - green(&dark, 0)).abs() <= 1.0, "{lamp:?} lit the ground");
    }
}

/// A hood through the lamp, facing east and then west, leaves the ground on its side of the pool
/// as dark as with no lamp and the other side as lit as with no hood.
#[test]
fn a_hood_stops_a_lamps_light_at_its_plane() {
    let Some(dark) = night_down(&[]) else { return };
    let open = lamp(10.0, 60_000.0);
    let lit = night_down(&[open]).unwrap();
    let east = DVec3::from_array(ned_basis(43.6 * DEG, -110.74 * DEG)[1]).as_vec3();
    let hooded =
        |normal_ecef| night_down(&[Lamp { hood: Some(Hood { normal_ecef, distance: 0.0 }), ..open }]);
    let (east_hooded, west_hooded) = (hooded(east).unwrap(), hooded(-east).unwrap());
    // 1.3 to 2.7 m either side of the lamp's foot, inside its cone (3.6 m out).
    let side = 5;
    for dx in [-side, side] {
        assert!(green(&lit, dx) > green(&dark, dx) + 20.0, "the pool does not reach {dx} pixels");
    }
    // Which side of the frame is east is the camera's business: find it from the east hood.
    let east_dx = if green(&east_hooded, side) < green(&east_hooded, -side) { side } else { -side };
    for (frame, gone, kept) in [(&east_hooded, east_dx, -east_dx), (&west_hooded, -east_dx, east_dx)] {
        let (gone_green, kept_green) = (green(frame, gone), green(frame, kept));
        eprintln!(
            "dark side {gone_green} (no lamp {}), lit side {kept_green} (no hood {})",
            green(&dark, gone),
            green(&lit, kept)
        );
        assert!((gone_green - green(&dark, gone)).abs() <= 1.0, "light past the hood: {gone_green}");
        assert!(
            (kept_green - green(&lit, kept)).abs() <= 1.0,
            "the hood darkened its lamp's side: {kept_green}"
        );
    }
}
