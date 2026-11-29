//! A town's streetlamps under a night overcast: the deck's base glows over it, warm with the
//! lamps' colour, and gives some of that light back to the ground. A clear night, a day and a
//! night with no lamps are the frames they were.

use std::sync::Arc;

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{
    Capture, CloudLayer, Exposure, FrameInputs, FrameView, GeometryPass, Gpu, PoolLamp, Uplight,
};

const WIDTH: u32 = 160;
const HEIGHT: u32 = 120;
const LAT: f64 = 43.6 * DEG;
const LON: f64 = -110.7 * DEG;

/// Lamps the renderer is told of, drawing nothing themselves.
struct Town {
    lamps: Arc<[Uplight]>,
}

impl GeometryPass for Town {
    fn prepare(&mut self, _gpu: &Gpu, _view: &FrameView) {}
    fn draw(&self, _pass: &mut wgpu::RenderPass<'_>) {}
    fn uplight(&self) -> Option<(u64, Arc<[Uplight]>)> {
        Some((1, Arc::clone(&self.lamps)))
    }
}

/// A town 4 km square round the point under the eye: sodium lamps of 12 000 lm every 90 m each
/// way, about a residential street grid's, lit from 3 degrees under the horizon: 0.2 lux going up.
/// The deck over it gives off about 0.05 cd/m², and the ground under it a few thousandths: below
/// the least half float of a frame not pre-exposed.
fn town() -> Arc<[Uplight]> {
    let [north, east, _] = ned_basis(LAT, LON).map(DVec3::from_array);
    let centre = DVec3::from(to_ecef(LAT, LON, 0.0));
    let mut lamps = Vec::new();
    for i in -22..=22 {
        for j in -22..=22 {
            let lamp = PoolLamp::new([0.0; 3], 9.0, [1.0, 0.6, 0.2], 12_000.0, -3.0, 0.5);
            lamps.push(lamp.uplight(centre + north * (f64::from(i) * 90.0) + east * (f64::from(j) * 90.0)));
        }
    }
    lamps.into()
}

/// The frame from 300 m over the town's middle, under a deck from 600 to 2 100 m or none, looking
/// north 20 degrees up (`down` false) or 30 degrees down, the sun `sun_deg` above the horizon, at
/// an eye adapted to the dark (-20 EV), or by day to the day: the top and bottom thirds' mean red,
/// green and blue.
fn shot(capture: &mut Capture, deck: bool, down: bool, sun_deg: f64) -> ([f64; 3], [f64; 3]) {
    let [north, east, d] = ned_basis(LAT, LON).map(DVec3::from_array);
    let up = -d;
    capture.renderer_mut().set_clouds(deck.then_some(CloudLayer {
        base_m: 600.0,
        top_m: 2_100.0,
        ground_m: 0.0,
        coverage: 1.0,
        visibility_m: 20_000.0,
        wind_ecef: glam::Vec3::ZERO,
        cirrus: 0.0,
        cirrus_m: 0.0,
    }));
    let pitch = if down { -30f64 } else { 20.0 }.to_radians();
    let forward = north * pitch.cos() + up * pitch.sin();
    let sun = sun_deg.to_radians();
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(LAT, LON, 300.0)),
        forward: forward.as_vec3(),
        up: (up - forward * forward.dot(up)).normalize().as_vec3(),
        fov_y: 40.0f32.to_radians(),
        sun: (up * sun.sin() + (east * 0.6 - north * 0.8) * sun.cos()).normalize().as_vec3(),
        exposure: Exposure::Manual(if sun_deg > 0.0 { 8.0 } else { 0.18 * 1_048_576.0 }),
        dt: 1.0 / 60.0,
    };
    let _ = capture.frame(&inputs).expect("warm-up");
    let pixels = capture.frame(&inputs).expect("frame");
    if let Ok(dir) = std::env::var("VFS_CLOUD_SHOTS") {
        static SHOT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = SHOT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name =
            format!("glow-{n}-{}-{}-{}.png", u8::from(deck), if down { "down" } else { "up" }, sun_deg);
        let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).expect("write png");
    }
    let third = (WIDTH * HEIGHT / 3 * 4) as usize;
    let mean = |rows: &[u8]| -> [f64; 3] {
        let n = (rows.len() / 4) as f64;
        std::array::from_fn(|c| rows.chunks(4).map(|p| f64::from(p[c])).sum::<f64>() / n)
    };
    (mean(&pixels[..third]), mean(&pixels[pixels.len() - third..]))
}

#[test]
fn a_towns_lamps_light_an_overcasts_base_and_the_ground_under_it() {
    let Some(mut dark) = Capture::for_test(WIDTH, HEIGHT) else { return };
    dark.add_reference_ground();
    let mut lit = Capture::for_test(WIDTH, HEIGHT).unwrap();
    lit.add_reference_ground();
    let lamps = town();
    lit.add_pass_with(|_, _| Box::new(Town { lamps }));

    let (deck, _) = shot(&mut lit, true, false, -20.0);
    let (unlit_deck, _) = shot(&mut dark, true, false, -20.0);
    let (_, ground) = shot(&mut lit, true, true, -20.0);
    let (_, unlit_ground) = shot(&mut dark, true, true, -20.0);
    eprintln!(
        "deck {deck:.1?} over the town, {unlit_deck:.1?} without; ground {ground:.1?}, {unlit_ground:.1?}"
    );
    let luma = |c: [f64; 3]| c.iter().sum::<f64>() / 3.0;
    assert!(luma(deck) > luma(unlit_deck) + 15.0, "the deck over the town is dark: {deck:?}");
    assert!(deck[0] > deck[2] + 10.0, "the deck's glow isn't the lamps' warm colour: {deck:?}");
    // A few thousandths of a cd/m²: in a frame not pre-exposed (renderer.rs's pre_exposure), none.
    assert!(luma(ground) > luma(unlit_ground) + 2.0, "the deck lights no ground: {ground:?}");

    // No deck, nothing to glow; by day, the lamps are off.
    assert_eq!(shot(&mut lit, false, false, -20.0), shot(&mut dark, false, false, -20.0));
    assert_eq!(shot(&mut lit, true, false, 30.0), shot(&mut dark, true, false, 30.0));
}

/// With no cloud layer, in 1 500 m haze the town's lamps light the haze over it from below: the
/// sky looking 20 degrees up glows warm where it is black without them. By day, nothing changes.
#[test]
fn a_towns_lamps_light_the_haze_over_it() {
    let Some(mut dark) = Capture::for_test(WIDTH, HEIGHT) else { return };
    dark.add_reference_ground();
    let mut lit = Capture::for_test(WIDTH, HEIGHT).unwrap();
    lit.add_reference_ground();
    let lamps = town();
    lit.add_pass_with(|_, _| Box::new(Town { lamps }));
    for capture in [&mut dark, &mut lit] {
        capture.renderer_mut().set_visibility(1_500.0, 400.0);
    }
    let (haze, _) = shot(&mut lit, false, false, -20.0);
    let (unlit, _) = shot(&mut dark, false, false, -20.0);
    eprintln!("haze {haze:.1?} over the town, {unlit:.1?} without");
    let luma = |c: [f64; 3]| c.iter().sum::<f64>() / 3.0;
    assert!(luma(haze) > luma(unlit) + 10.0, "the haze over the town is dark: {haze:?}");
    assert!(haze[0] > haze[2] + 10.0, "the haze's glow isn't the lamps' warm colour: {haze:?}");
    assert_eq!(shot(&mut lit, false, false, 30.0), shot(&mut dark, false, false, 30.0));
}
