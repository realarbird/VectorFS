//! Several cloud layers (docs/design/m8-cloud-drawing.md): the gates its note froze.

use glam::{DVec3, Vec3};
use vfs_core::geodesy::{ned_basis, to_ecef};

use super::tests::forward_and_clear;
use super::{CloudAbove, CloudLayer, Exposure, FrameInputs};
use crate::Capture;

#[path = "finer_cloud_tests.rs"]
mod finer;

const WIDTH: u32 = 160;
const HEIGHT: u32 = 90;
const AT: [f64; 2] = [0.761, -1.932];
/// What the shader adds to the second and the third layer's lookups in the noise (`layer_at`).
const SHIFTS: [DVec3; 2] = [DVec3::splat(23_000.0), DVec3::new(9_700.0, 23_900.0, 33_100.0)];

fn layer(base_m: f32, top_m: f32, coverage: f32) -> CloudLayer {
    CloudLayer {
        base_m,
        top_m,
        ground_m: 0.0,
        coverage,
        visibility_m: 50_000.0,
        wind_ecef: Vec3::ZERO,
        cirrus: 0.0,
        cirrus_m: 0.0,
    }
}

fn above(base_m: f32, top_m: f32, coverage: f32) -> CloudAbove {
    CloudAbove { base_m, top_m, coverage, finer: false }
}

/// North, east and up at the place the views are from.
fn axes() -> [DVec3; 3] {
    axes_at(AT)
}

fn axes_at([lat, lon]: [f64; 2]) -> [DVec3; 3] {
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    [north, east, -down]
}

/// What the views are exposed by. By day that's all the frame's light is multiplied by.
const EXPOSURE: f32 = 10.0;

/// From `height` metres, looking north and `pitch` degrees up, `fov` degrees high, with the sun in
/// the east and `sun` degrees up.
fn view(height: f64, pitch: f64, fov: f32, sun: f64) -> FrameInputs {
    view_from(AT, height, pitch, fov, sun)
}

fn view_from(at: [f64; 2], height: f64, pitch: f64, fov: f32, sun: f64) -> FrameInputs {
    let [north, east, up] = axes_at(at);
    let (pitch, sun) = (pitch.to_radians(), sun.to_radians());
    FrameInputs {
        eye_ecef: DVec3::from(to_ecef(at[0], at[1], height)),
        forward: (north * pitch.cos() + up * pitch.sin()).as_vec3(),
        up: (up * pitch.cos() - north * pitch.sin()).as_vec3(),
        fov_y: fov.to_radians(),
        sun: (east * sun.cos() + up * sun.sin()).normalize().as_vec3(),
        exposure: Exposure::Manual(EXPOSURE),
        dt: 0.0,
    }
}

/// A capture with the ground and no clouds yet, or `None` without an adapter.
fn capture(width: u32, height: u32) -> Option<Capture> {
    let mut capture = Capture::for_test(width, height)?;
    capture.add_reference_ground();
    Some(capture)
}

/// The first frame a renderer with these clouds draws, whatever it drew before.
fn shot(
    capture: &mut Capture,
    inputs: &FrameInputs,
    lowest: Option<CloudLayer>,
    above: &[CloudAbove],
) -> Vec<u8> {
    let renderer = capture.renderer_mut();
    renderer.set_clouds(lowest);
    renderer.set_clouds_above(Some(above), false);
    renderer.restart();
    capture.frame(inputs).expect("frame")
}

/// The largest difference between two pictures in any channel of any pixel.
fn most(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0)
}

/// Mean luminance of `rows` of a picture `WIDTH` across, linear.
fn brightness(pixels: &[u8], rows: std::ops::Range<u32>) -> f64 {
    let linear = |v: u8| (f64::from(v) / 255.0).powf(2.2);
    let part = &pixels[(rows.start * WIDTH * 4) as usize..(rows.end * WIDTH * 4) as usize];
    let sum: f64 =
        part.chunks(4).map(|p| 0.2126 * linear(p[0]) + 0.7152 * linear(p[1]) + 0.0722 * linear(p[2])).sum();
    sum / (part.len() / 4) as f64
}

/// The texels of a half-float texture, row by row.
fn texels(capture: &mut Capture, texture: &wgpu::Texture) -> Vec<[f32; 4]> {
    let (device, queue) = (capture.gpu().device.clone(), capture.gpu().queue.clone());
    let size = texture.size();
    let row = (size.width * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("half floats"),
        size: u64::from(row * size.height),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    readback.slice(..).map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let bytes = readback.slice(..).get_mapped_range().unwrap().to_vec();
    // Normal and subnormal values: none of these textures holds any other.
    let half = |at: usize| {
        let bits = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
        let fraction = f32::from(bits & 0x3ff);
        sign * match i32::from((bits >> 10) & 0x1f) {
            0 => fraction * 2f32.powi(-24),
            exponent => (1.0 + fraction / 1024.0) * 2f32.powi(exponent - 15),
        }
    };
    (0..size.height)
        .flat_map(|y| (0..size.width).map(move |x| (y * row + x * 8) as usize))
        .map(|at| std::array::from_fn(|c| half(at + 2 * c)))
        .collect()
}

fn shadow_map(capture: &mut Capture) -> Vec<[f32; 4]> {
    let map = capture.renderer_mut().cloud_shadow.view.texture().clone();
    texels(capture, &map)
}

fn marched(capture: &mut Capture, i: usize) -> Vec<[f32; 4]> {
    let march = capture.renderer_mut().clouds.marched(i).clone();
    texels(capture, &march)
}

/// Gate 1's own test: with nothing above and a layer as deep as today's, today's pipelines draw it.
/// So do they any layer handed over alone.
#[test]
fn one_layer_as_deep_as_todays_keeps_its_own_pipelines() {
    let Some(mut capture) = Capture::for_test(16, 16) else { return };
    let mut several = |lowest: Option<CloudLayer>, above: Option<&[CloudAbove]>| {
        let renderer = capture.renderer_mut();
        renderer.set_clouds(lowest);
        renderer.set_clouds_above(above, false);
        renderer.clouds.several()
    };
    let today = Some(layer(2_900.3, 4_400.3, 0.5));
    let thin = Some(layer(600.0, 900.0, 0.5));
    assert!(!several(today, None), "one layer");
    assert!(!several(thin, None), "one thin layer handed over as today's are");
    assert!(!several(today, Some(&[])), "one layer with nothing above it");
    assert!(!several(today, Some(&[above(6_000.0, 7_500.0, 0.0)])), "a layer above with no cover");
    assert!(!several(None, Some(&[above(6_000.0, 7_500.0, 0.5)])), "nothing under it");
    assert!(several(thin, Some(&[])), "one thin layer");
    assert!(several(today, Some(&[above(6_000.0, 7_500.0, 0.5)])), "two layers");
}

/// Gate 2: one layer as deep as today's comes out of several layers' pipelines as out of its own,
/// from under, in and over it.
#[test]
fn the_new_pipelines_draw_one_layer_as_its_own_do() {
    let Some(mut capture) = capture(WIDTH, HEIGHT) else { return };
    capture.renderer_mut().clouds.shortest_step_m = 0.0;
    for cover in [0.45, 1.0] {
        for (height, pitch) in [(300.0, 20.0), (300.0, 0.0), (1_800.0, 5.0), (4_000.0, -15.0)] {
            let inputs = view(height, pitch, 60.0, 35.0);
            let one = Some(layer(1_000.0, 2_500.0, cover));
            let mut draw = |always| {
                capture.renderer_mut().clouds.always_several = always;
                shot(&mut capture, &inputs, one, &[])
            };
            let (own, new) = (draw(false), draw(true));
            let differ = own.iter().zip(&new).filter(|(a, b)| a != b).count();
            println!(
                "cover {cover}, from {height} m, {pitch} degrees up: {differ} of {} values differ, by {} at most",
                own.len(),
                most(&own, &new)
            );
            assert!(most(&own, &new) <= 1);
        }
    }
}

/// For each pixel of the picture, the most and the least `march` hides at any texel it's filtered from.
fn hides(march: &[[f32; 4]]) -> Vec<[f32; 2]> {
    let (across, down) = ((WIDTH / 2) as i32, (HEIGHT / 2) as i32);
    let pixels = (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| (x / 2, y / 2)));
    pixels
        .map(|(x, y)| {
            (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy)))
                .filter(|(u, v)| (0..across).contains(u) && (0..down).contains(v))
                .map(|(u, v)| march[(v * across + u) as usize][3])
                .fold([0.0, 1.0], |[most, least], a| [a.max(most), a.min(least)])
        })
        .collect()
}

/// Frames a still view is averaged over, as the temporal pass averages them.
const FRAMES: usize = 32;

/// A still view's first frame, or its first [`FRAMES`] averaged.
#[derive(Clone)]
struct Seen {
    /// The picture, levels.
    picture: Vec<[f32; 3]>,
    /// The frame before the tone curve, and the share of it that's the layer asked about: its own
    /// light, less what it hides.
    light: Vec<[f32; 3]>,
    own: Vec<[f32; 3]>,
    /// How much that layer hides at each pixel.
    opacity: Vec<f32>,
}

/// What a view is seen as with these clouds, in the first frame a renderer draws with them and
/// averaged; and for each pixel the most and least layer `of` hides, in any of the frames, at any
/// march texel the pixel is filtered from. The lowest is drawn from `shift` along in the noise: one
/// of `SHIFTS` for a layer that's elsewhere drawn above another.
fn seen(
    capture: &mut Capture,
    inputs: &FrameInputs,
    (lowest, above): (CloudLayer, &[CloudAbove]),
    shift: DVec3,
    of: usize,
    frames: usize,
) -> ([Seen; 2], Vec<[f32; 2]>) {
    capture.renderer_mut().clouds.shift_noise(shift);
    let mut all: Option<([Seen; 2], Vec<[f32; 2]>)> = None;
    for n in 0..frames {
        let pixels = match n {
            0 => shot(capture, inputs, Some(lowest), above),
            _ => capture.frame(inputs).expect("frame"),
        };
        let hdr = capture.renderer_mut().targets.hdr_texture.clone();
        let march = marched(capture, of);
        let own = filtered(&march);
        let now = Seen {
            picture: pixels.chunks(4).map(|p| std::array::from_fn(|c| f32::from(p[c]))).collect(),
            light: texels(capture, &hdr).iter().map(|p| [p[0], p[1], p[2]]).collect(),
            own: own.iter().map(|p| [p[0], p[1], p[2]]).collect(),
            opacity: own.iter().map(|p| p[3]).collect(),
        };
        let hidden = hides(&march);
        let Some(([_, sum], most)) = &mut all else {
            all = Some(([now.clone(), now], hidden));
            continue;
        };
        let add = |to: &mut Vec<[f32; 3]>, from: &[[f32; 3]]| {
            to.iter_mut().flatten().zip(from.iter().flatten()).for_each(|(to, v)| *to += v);
        };
        add(&mut sum.picture, &now.picture);
        add(&mut sum.light, &now.light);
        add(&mut sum.own, &now.own);
        sum.opacity.iter_mut().zip(&now.opacity).for_each(|(to, v)| *to += v);
        most.iter_mut().zip(hidden).for_each(|(m, h)| *m = [m[0].max(h[0]), m[1].min(h[1])]);
    }
    capture.renderer_mut().clouds.shift_noise(DVec3::ZERO);
    let ([first, mut mean], hidden) = all.expect("frames");
    let part = 1.0 / frames as f32;
    [&mut mean.picture, &mut mean.light, &mut mean.own]
        .into_iter()
        .for_each(|v| v.iter_mut().flatten().for_each(|v| *v *= part));
    mean.opacity.iter_mut().for_each(|v| *v *= part);
    ([first, mean], hidden)
}

/// A march at each of the picture's pixels, filtered as the sampler does.
fn filtered(march: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let (across, down) = ((WIDTH / 2) as i32, (HEIGHT / 2) as i32);
    let at = |x: i32, y: i32| march[(y.clamp(0, down - 1) * across + x.clamp(0, across - 1)) as usize];
    // Two pixels a texel each way: a pixel's centre is a quarter of a texel off its own texel's.
    let near = |p: i32| if p % 2 == 0 { (p / 2, -1) } else { (p / 2, 1) };
    (0..HEIGHT as i32)
        .flat_map(|y| (0..WIDTH as i32).map(move |x| (near(x), near(y))))
        .map(|((x, dx), (y, dy))| {
            let [a, b, c, d] = [at(x, y), at(x + dx, y), at(x, y + dy), at(x + dx, y + dy)];
            std::array::from_fn(|i| 0.75 * (0.75 * a[i] + 0.25 * b[i]) + 0.25 * (0.75 * c[i] + 0.25 * d[i]))
        })
        .collect()
}

/// The level each channel of a pixel gets for its light before the tone curve: tonemap.wgsl's, less
/// its dither, and with the glow an even picture has: 3% of it six blurs, each 0.55 of the last.
fn levels(light: [f32; 3]) -> [f32; 3] {
    const INSET: glam::Mat3 = glam::Mat3::from_cols_array(&[
        0.842_479, 0.042_328, 0.042_376, 0.078_434, 0.878_469, 0.078_434, 0.079_224, 0.079_166, 0.879_143,
    ]);
    const OUTSET: glam::Mat3 = glam::Mat3::from_cols_array(&[
        1.196_879, -0.052_897, -0.052_972, -0.098_021, 1.151_903, -0.098_043, -0.099_030, -0.098_961,
        1.151_074,
    ]);
    const GLOW: f32 = 0.97 + 0.03 * 2.16;
    let v = INSET * (EXPOSURE * GLOW * Vec3::from(light)).max(Vec3::splat(1e-10));
    let v = v.to_array().map(|v| {
        let x = (v.log2().clamp(-12.473_93, 4.026_069) + 12.473_93) / (4.026_069 + 12.473_93);
        let curve = [-0.002_32, 0.119_1, 0.429_8, -6.868, 31.96, -40.14, 15.5];
        curve.iter().rev().fold(0.0, |sum, c| sum * x + c)
    });
    let luma = 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
    let graded = v.map(|v| luma + 1.25 * (v.max(0.0).powf(1.2) - luma));
    (OUTSET * Vec3::from(graded)).to_array().map(|v| {
        let linear = v.max(0.0).powf(2.2).min(1.0);
        255.0 * if linear <= 0.003_130_8 { 12.92 * linear } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 }
    })
}

/// The most two pixels differ in any channel.
fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

/// What a change in a pixel's light before the tone curve is worth, levels: the change times the
/// curve's slope at that light, so what the curve here is off by doesn't come in.
fn worth(light: [f32; 3], change: [f32; 3]) -> f32 {
    let most = change.iter().fold(0.0_f32, |m, c| m.max(c.abs()));
    if most == 0.0 {
        return 0.0;
    }
    // A hundredth of the light each way.
    let step = 0.01 * light.iter().fold(0.0_f32, |m, c| m.max(*c)) / most;
    let at = |by: f32| levels(std::array::from_fn(|c| light[c] + by * change[c]));
    apart(at(step), at(-step)) / (2.0 * step)
}

/// How a pixel's light changes from `a` to `b`, and how the asked-about layer's own does.
fn changes(a: &Seen, b: &Seen, i: usize) -> ([f32; 3], [f32; 3]) {
    let by = |a: &[[f32; 3]], b: &[[f32; 3]]| std::array::from_fn(|c| b[i][c] - a[i][c]);
    (by(&a.light, &b.light), by(&a.own, &b.own))
}

const TURNED_DOWN: f64 = -40.0;

/// Gate 3a, b and c, in the lead's words after four changes. Moving the farther of two overcasts 500 m doesn't
/// show where the nearer hides 98.5%, which is where a march stops. Where it's thinner, the light
/// changes by what the nearer lets through of the same change without it, to within what 3 levels
/// are at that pixel. From between them the one behind isn't marched. Where the layer that moves is
/// above the one in front its shadow moves on that one, so there the change in the nearer's own light
/// is taken away first (gate 4 checks it), and what the nearer hides may not change. From over, the
/// farther one without the nearer is also without its shadow, so there b is only printed.
#[test]
fn an_overcast_hides_what_is_behind_it() {
    let Some(mut capture) = capture(WIDTH, HEIGHT) else { return };
    let low = |base| layer(base, base + 1_500.0, 1.0);
    let high = |base| above(base, base + 1_500.0, 1.0);
    // From under, over and between them, and which layer is in front.
    for (height, pitch, nearer) in
        [(300.0, 40.0, 0), (8_000.0, TURNED_DOWN, 1), (3_800.0, 40.0, 1), (3_800.0, TURNED_DOWN, 0)]
    {
        let inputs = view(height, pitch, 50.0, 40.0);
        let between = height == 3_800.0;
        let frames = if between { 1 } else { FRAMES };
        // The other one where it is, then 500 m off: with the nearer one, and alone.
        let shadowed = nearer == 0;
        let [(as_is, hidden), (moved, _)] = [0.0, 500.0].map(|by| {
            let clouds = if shadowed {
                (low(1_500.0), high(4_500.0 + by))
            } else {
                (low(1_500.0 - by), high(4_500.0))
            };
            let seen = seen(&mut capture, &inputs, (clouds.0, &[clouds.1]), DVec3::ZERO, nearer, frames);
            if between {
                let drawn = marched(&mut capture, 1 - nearer).iter().filter(|m| m[3] > 0.0).count();
                assert_eq!(drawn, 0, "layer {} drawn {pitch} degrees up from between them", 1 - nearer);
            }
            seen
        });
        println!("from {height} m, {pitch} degrees up:");
        let pixels = 0..as_is[0].opacity.len();
        let most = |of: &dyn Fn(usize) -> f32| pixels.clone().map(of).fold(0.0, f32::max);
        // The curve here is the shader's.
        let off = |i: usize| apart(levels(as_is[0].light[i]), as_is[0].picture[i]);
        let curve = pixels.clone().map(off).sum::<f32>() / pixels.len() as f32;
        println!("  the tone curve here is {curve:.2} levels off on average, {:.1} at most", most(&off));
        assert!(curve <= 1.0, "the tone curve is {curve} levels off");
        let change = |a: &Seen, b: &Seen, i: usize| match shadowed {
            true => {
                let (all, own) = changes(a, b, i);
                worth(a.light[i], std::array::from_fn(|c| all[c] - own[c]))
            }
            false => apart(a.picture[i], b.picture[i]),
        };
        if shadowed {
            let hides = most(&|i| {
                (0..2).map(|k| (as_is[k].opacity[i] - moved[k].opacity[i]).abs()).fold(0.0, f32::max)
            });
            let own = most(&|i| worth(as_is[0].light[i], changes(&as_is[0], &moved[0], i).1));
            println!(
                "  the nearer's own light changes by {own:.1} levels at most, what it hides by {hides:.6}"
            );
            assert!(hides <= 0.001, "what the nearer hides changes by {hides}");
        }
        let dense: Vec<usize> = pixels.clone().filter(|i| hidden[*i][1] >= 0.985).collect();
        let worst = dense.iter().map(|i| change(&as_is[0], &moved[0], *i)).fold(0.0, f32::max);
        println!("  a: {} pixels it's all hidden at change by {worst:.2} levels at most", dense.len());
        assert!(dense.len() > pixels.len() / 4, "only {} pixels hidden", dense.len());
        assert!(worst <= 2.0, "{worst} levels where it's hidden");
        if between {
            continue;
        }
        let shift = if shadowed { SHIFTS[0] } else { DVec3::ZERO };
        let [alone, alone_moved] = [0.0, 500.0].map(|by| {
            let only = if shadowed { low(4_500.0 + by) } else { low(1_500.0 - by) };
            let ([_, mean], _) = seen(&mut capture, &inputs, (only, &[]), shift, 0, FRAMES);
            mean
        });
        let thin: Vec<usize> = pixels.filter(|i| as_is[1].opacity[*i] < 0.985).collect();
        let off = |i: usize| {
            let (all, own) = changes(&as_is[1], &moved[1], i);
            let (without, _) = changes(&alone, &alone_moved, i);
            let through = 1.0 - as_is[1].opacity[i];
            let own = if shadowed { own } else { [0.0; 3] };
            worth(as_is[1].light[i], std::array::from_fn(|c| all[c] - own[c] - through * without[c]))
        };
        let worst = thin.iter().map(|i| off(*i)).fold(0.0, f32::max);
        let over = thin.iter().filter(|i| off(**i) > 3.0).count();
        println!("  b: {} thinner ones within {worst:.2} levels of their share, {over} over 3", thin.len());
        assert!(thin.len() > 200, "only {} thinner pixels", thin.len());
        assert!(worst <= 3.0 || !shadowed, "{worst} levels from its share");
    }
}

/// Gate 3e, the lead's: from over, through a broken layer that hides a tenth to nine tenths, the
/// frame's light is what the two layers' own targets give over the frame with no clouds, to within
/// what 3 levels are at each pixel. The layers share their dither, so it's put together frame by
/// frame and then averaged. Only where the lower one hides 98.5% in every frame: elsewhere the ground
/// shows, in the clouds' shade, which the frame with no clouds doesn't have.
#[test]
fn from_over_a_broken_layer_lets_through_its_share_of_the_one_below() {
    let Some(mut capture) = capture(WIDTH, HEIGHT) else { return };
    let inputs = view(8_000.0, TURNED_DOWN, 50.0, 40.0);
    let frame = |capture: &mut Capture| {
        let hdr = capture.renderer_mut().targets.hdr_texture.clone();
        texels(capture, &hdr)
    };
    shot(&mut capture, &inputs, None, &[]);
    let clear = frame(&mut capture);
    let lower = layer(1_500.0, 3_000.0, 1.0);
    let upper = [above(4_500.0, 6_000.0, 0.5)];
    let mut drawn = vec![[0.0_f32; 3]; clear.len()];
    let mut given = drawn.clone();
    let mut hidden = vec![0.0_f32; clear.len()];
    let mut least = vec![1.0_f32; clear.len()];
    let part = 1.0 / FRAMES as f32;
    for n in 0..FRAMES {
        match n {
            0 => shot(&mut capture, &inputs, Some(lower), &upper),
            _ => capture.frame(&inputs).expect("frame"),
        };
        let light = frame(&mut capture);
        let marches = [0, 1].map(|i| marched(&mut capture, i));
        least.iter_mut().zip(hides(&marches[0])).for_each(|(l, h)| *l = l.min(h[1]));
        let [far, near] = marches.map(|march| filtered(&march));
        for i in 0..clear.len() {
            hidden[i] += part * near[i][3];
            for c in 0..3 {
                let behind = far[i][c] + (1.0 - far[i][3]) * clear[i][c];
                drawn[i][c] += part * light[i][c];
                given[i][c] += part * (near[i][c] + (1.0 - near[i][3]) * behind);
            }
        }
    }
    let partly = (0..hidden.len()).filter(|i| (0.1..=0.9).contains(&hidden[*i]));
    let (kept, ground): (Vec<usize>, Vec<usize>) = partly.partition(|i| least[*i] >= 0.985);
    let off = |i: usize| worth(drawn[i], std::array::from_fn(|c| drawn[i][c] - given[i][c]));
    let worst = |of: &[usize]| of.iter().map(|i| off(*i)).fold(0.0, f32::max);
    let over = |of: &[usize]| of.iter().filter(|i| off(**i) > 3.0).count();
    println!(
        "{} pixels partly hidden over a whole deck: {:.2} levels off at most, {} over 3",
        kept.len(),
        worst(&kept),
        over(&kept)
    );
    println!(
        "{} more where the ground shows, not judged: {:.2} at most, {} over 3",
        ground.len(),
        worst(&ground),
        over(&ground)
    );
    assert!(
        kept.len() >= ground.len().max(200),
        "only {} pixels judged, and {} left out",
        kept.len(),
        ground.len()
    );
    let worst = worst(&kept);
    assert!(worst <= 3.0, "{worst} levels from what the layers' own light gives");
}

/// Gate 3d: through the gaps of the nearer layer the farther one is as it is alone, once the march's
/// grain has averaged out, as the temporal pass does. Two layers share their steps, so the farther
/// has fewer than alone, and one frame's grain is coarser.
#[test]
fn a_gap_shows_the_farther_layer_as_it_is_alone() {
    let Some(mut capture) = capture(WIDTH, HEIGHT) else { return };
    let inputs = view(300.0, 60.0, 50.0, 40.0);
    let upper = [above(4_000.0, 5_500.0, 0.5)];
    let lower = layer(1_000.0, 2_500.0, 0.5);
    let ([first, both], hidden) = seen(&mut capture, &inputs, (lower, &upper), DVec3::ZERO, 0, FRAMES);
    // The upper one alone: drawn as the lowest, from as far along in the noise as above another.
    let only = layer(4_000.0, 5_500.0, 0.5);
    let ([first_alone, alone], _) = seen(&mut capture, &inputs, (only, &[]), SHIFTS[0], 0, FRAMES);
    let gaps: Vec<usize> = (0..hidden.len()).filter(|i| hidden[*i][0] < 0.02).collect();
    let off: Vec<f32> = gaps.iter().map(|i| apart(both.picture[*i], alone.picture[*i])).collect();
    let one_frame: Vec<f32> =
        gaps.iter().map(|i| apart(first.picture[*i], first_alone.picture[*i])).collect();
    let over = off.iter().filter(|v| **v > 3.0).count();
    let worst = off.iter().copied().fold(0.0, f32::max);
    println!(
        "{} pixels in the gaps: {over} over 3 levels off, {worst:.1} at most; in one frame {}, {} at most",
        gaps.len(),
        one_frame.iter().filter(|v| **v > 3.0).count(),
        one_frame.iter().copied().fold(0.0, f32::max)
    );
    assert!(gaps.len() > 2_000, "only {} pixels in the gaps", gaps.len());
    assert!(over * 200 <= gaps.len(), "{over} pixels over 3 levels");
    assert!(worst <= 6.0, "{worst} levels");
}

/// Gate 3's mountain: a layer behind a surface doesn't show over it. The ground stands in for the
/// mountain, with the lower layer just under it, and the horizon in view: there the march's texels
/// hold sky and ground both, and only the composite can keep the layer off the ground's pixels.
/// Over the sky beside them the layer's own soft edge shows, as it does for one layer.
#[test]
fn a_surface_between_two_layers_hides_the_farther() {
    let Some(mut capture) = capture(WIDTH, HEIGHT) else { return };
    let height = 4_000.0;
    let inputs = view(height, -5.0, 50.0, 40.0);
    let buried = CloudLayer { ground_m: -6_000.0, ..layer(-1_510.0, -10.0, 1.0) };
    let upper = above(1_000.0, 2_500.0, 0.4);
    let both = shot(&mut capture, &inputs, Some(buried), &[upper]);
    let faint = CloudLayer { coverage: 1e-3, ..buried };
    let alone = shot(&mut capture, &inputs, Some(faint), &[upper]);
    let (forward, up) = (inputs.forward.as_dvec3(), inputs.up.as_dvec3());
    let half = (f64::from(inputs.fov_y) / 2.0).tan();
    let radius = 6_371_000.0;
    let horizon = -(radius / (radius + height)).acos();
    let ground = |n: usize| {
        let (x, y) = (n as u32 % WIDTH, n as u32 / WIDTH);
        let across = (2.0 * f64::from(x) + 1.0 - f64::from(WIDTH)) / f64::from(HEIGHT) * half;
        let down = (2.0 * f64::from(y) + 1.0 - f64::from(HEIGHT)) / f64::from(HEIGHT) * half;
        let ray = (forward + forward.cross(up) * across - up * down).normalize();
        ray.dot(axes()[2]).asin() < horizon
    };
    let (mut pixels, mut worst) = (0, 0);
    for (n, (a, b)) in both.chunks(4).zip(alone.chunks(4)).enumerate().filter(|(n, _)| ground(*n)) {
        pixels += 1;
        worst = worst.max(most(a, b));
        assert!(worst <= 2, "{worst} levels at {}, {}", n as u32 % WIDTH, n as u32 / WIDTH);
    }
    println!("a layer under the ground changes its {pixels} pixels by {worst} levels at most");
    assert!(pixels > (WIDTH * HEIGHT / 3) as usize, "{pixels}");
}

/// Gate 4: each channel of the shadow map is that layer's own map.
#[test]
fn each_channel_is_its_own_layers_shadow() {
    let Some(mut capture) = Capture::for_test(16, 16) else { return };
    let inputs = view(300.0, 10.0, 50.0, 35.0);
    let layers = [(1_000.0, 0.5), (3_500.0, 0.6), (6_000.0, 0.4)];
    let deck = |i: usize| above(layers[i].0, layers[i].0 + 1_500.0, layers[i].1);
    let _ = shot(&mut capture, &inputs, Some(layer(1_000.0, 2_500.0, 0.5)), &[deck(1), deck(2)]);
    let all = shadow_map(&mut capture);
    for (i, (base, cover)) in layers.into_iter().enumerate() {
        let shift = if i == 0 { DVec3::ZERO } else { SHIFTS[i - 1] };
        capture.renderer_mut().clouds.shift_noise(shift);
        let _ = shot(&mut capture, &inputs, Some(layer(base, base + 1_500.0, cover)), &[]);
        assert!(!capture.renderer_mut().clouds.several(), "alone, through its own pipelines");
        let own = shadow_map(&mut capture);
        let worst = all.iter().zip(&own).map(|(a, o)| (a[i] - o[0]).abs()).fold(0.0, f32::max);
        let shaded = own.iter().filter(|o| o[0] < 0.5).count();
        println!("layer {i}: {worst} off at most, {shaded} of {} texels shaded", own.len());
        assert!(worst < 1e-3, "layer {i}: {worst}");
        assert!(shaded > own.len() / 20 && shaded < own.len() * 19 / 20, "layer {i}: {shaded} shaded");
    }
}

/// Gate 4: the sun's light under two layers is what each lets through times the other.
#[test]
fn the_sun_comes_through_both_layers() {
    let Some(mut capture) = Capture::for_test(16, 16) else { return };
    let [north, east, _] = axes();
    let (low, high) = (layer(1_000.0, 2_500.0, 0.5), layer(4_000.0, 5_500.0, 0.5));
    let mut worst = 0.0f32;
    let mut seen = [0.0f32; 3];
    let places: Vec<DVec3> =
        (0..40).map(|i| north * (f64::from(i % 8) * 900.0) + east * (f64::from(i / 8) * 1_300.0)).collect();
    // The shadow map's plane is fixed at the first place, for them all.
    for place in &places {
        let mut inputs = view(100.0, 10.0, 50.0, 35.0);
        inputs.eye_ecef += *place;
        let mut through = |lowest, above: &[CloudAbove], shift| {
            capture.renderer_mut().clouds.shift_noise(shift);
            let _ = shot(&mut capture, &inputs, Some(lowest), above);
            let ([_, sun], [_, clear]) = forward_and_clear(&mut capture);
            sun[1] / clear[1]
        };
        let one = through(low, &[], DVec3::ZERO);
        let other = through(high, &[], SHIFTS[0]);
        let both = through(low, &[above(4_000.0, 5_500.0, 0.5)], DVec3::ZERO);
        worst = worst.max((both - one * other).abs());
        for (sum, value) in seen.iter_mut().zip([one, other, both]) {
            *sum += value / places.len() as f32;
        }
    }
    println!(
        "sunlight through the lower {:.3}, the upper {:.3}, both {:.3}; {worst:.4} off at most",
        seen[0], seen[1], seen[2]
    );
    assert!(seen[0] > 0.1 && seen[0] < 0.9 && seen[1] > 0.1 && seen[1] < 0.9, "{seen:?}");
    assert!(worst < 0.03, "{worst} off the product");
}

/// Gate 4: a layer under an overcast is at most half as bright as in the open, seen from between them.
#[test]
fn a_layer_is_dark_under_another() {
    let Some(mut capture) = capture(WIDTH, HEIGHT) else { return };
    let inputs = view(3_500.0, -35.0, 40.0, 40.0);
    let low = Some(layer(1_000.0, 2_500.0, 1.0));
    let open = shot(&mut capture, &inputs, low, &[]);
    let under = shot(&mut capture, &inputs, low, &[above(5_000.0, 6_500.0, 1.0)]);
    let ratio = brightness(&under, 0..HEIGHT) / brightness(&open, 0..HEIGHT);
    println!("a deck under an overcast is {ratio:.3} as bright as in the open");
    assert!(ratio < 0.5, "{ratio:.3}");
}

/// Gate 6: a thin overcast hides the sky and stops the sun.
#[test]
fn a_thin_overcast_is_not_see_through() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else { return };
    let inputs = view(300.0, 90.0, 60.0, 60.0);
    let _ = shot(&mut capture, &inputs, Some(layer(2_000.0, 2_300.0, 1.0)), &[]);
    let march = marched(&mut capture, 0);
    let hidden = march.iter().map(|m| f64::from(m[3])).sum::<f64>() / march.len() as f64;
    let map = shadow_map(&mut capture);
    let through = map.iter().map(|m| f64::from(m[0])).sum::<f64>() / map.len() as f64;
    println!("an overcast 300 m deep hides {hidden:.3} of the sky and lets {through:.4} of the sun through");
    assert!(hidden > 0.9, "hides {hidden:.3}");
    assert!(through < 0.03, "lets {through:.4} through");
}

/// Gate 7: seen from between two overcasts, the lower one doesn't brighten past the shadow map's
/// edge, 24 km out. What's seen of it lies somewhere under its top, so the edge is looked for all
/// down the picture, from 1.5 to 7.5 degrees down: from some 15 km out to over 75.
#[test]
fn a_deck_under_a_deck_has_no_bright_edge() {
    let Some(mut capture) = capture(WIDTH, HEIGHT) else { return };
    let [_, _, up] = axes();
    let mut rows = vec![0.0; HEIGHT as usize];
    // Each way the map has an edge straight across the view.
    for quarter in 0..4 {
        let mut inputs = view(4_000.0, -4.5, 6.0, 50.0);
        let turn = glam::DQuat::from_axis_angle(up, f64::from(quarter) * std::f64::consts::FRAC_PI_2);
        inputs.forward = (turn * inputs.forward.as_dvec3()).as_vec3();
        inputs.up = (turn * inputs.up.as_dvec3()).as_vec3();
        let low = Some(layer(1_000.0, 2_500.0, 1.0));
        let picture = shot(&mut capture, &inputs, low, &[above(5_000.0, 6_500.0, 1.0)]);
        rows.iter_mut().zip(0..).for_each(|(sum, y)| *sum += brightness(&picture, y..y + 1));
    }
    // Bands half a degree high and as far apart, over which the map's last tenth fades out.
    let band = |from: usize| rows[from..from + 8].iter().sum::<f64>();
    let (step, at) = (0..rows.len() - 24)
        .map(|y| ((band(y) / band(y + 16) - 1.0).abs(), y))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .expect("rows");
    println!("the lower deck changes {:.1}% at most across half a degree, at row {at}", 100.0 * step);
    assert!(step < 0.05, "{step:.3} at row {at}");
}

/// The most any pixel changes in 1 m as the eye climbs through each of `heights` a metre a frame,
/// and the height it does it at.
fn climb(
    capture: &mut Capture,
    heights: &[std::ops::Range<i32>],
    lowest: CloudLayer,
    above: &[CloudAbove],
) -> (u8, i32) {
    let mut worst = (0, 0);
    for pitch in [0.0, 25.0, -25.0] {
        for range in heights {
            let mut last: Option<Vec<u8>> = None;
            for height in range.clone() {
                let inputs = view(f64::from(height), pitch, 60.0, 35.0);
                let next = shot(capture, &inputs, Some(lowest), above);
                if let Some(last) = &last {
                    worst = worst.max((most(last, &next), height));
                }
                last = Some(next);
            }
        }
    }
    worst
}

const THREE: [(f32, f32, f32); 3] =
    [(1_000.0, 2_500.0, 0.5), (3_000.0, 4_500.0, 0.5), (5_000.0, 6_500.0, 0.5)];

fn three() -> (CloudLayer, [CloudAbove; 2]) {
    let [low, middle, high] = THREE;
    (layer(low.0, low.1, low.2), [above(middle.0, middle.1, middle.2), above(high.0, high.1, high.2)])
}

/// The most that one of the three gives alone, through its own pipelines, as the eye climbs through
/// `heights` round it.
fn climb_alone(capture: &mut Capture, heights: impl Fn(f32, f32) -> Vec<std::ops::Range<i32>>) -> (u8, i32) {
    let mut worst = (0, 0);
    for (i, (base, top, cover)) in THREE.into_iter().enumerate() {
        let shift = if i == 0 { DVec3::ZERO } else { SHIFTS[i - 1] };
        capture.renderer_mut().clouds.shift_noise(shift);
        let alone = climb(capture, &heights(base, top), layer(base, top, cover), &[]);
        println!("layer {i} alone: a pixel changes {} levels at most in 1 m, at {} m", alone.0, alone.1);
        worst = worst.max(alone);
    }
    capture.renderer_mut().clouds.shift_noise(DVec3::ZERO);
    worst
}

/// Gate 5: nothing jumps as the eye passes each layer's base and top: no more than a tenth over
/// the most one of them alone gives on the same climb, past all six edges.
#[test]
fn climbing_through_three_layers_nothing_jumps() {
    let Some(mut capture) = capture(96, 54) else { return };
    let edges: Vec<_> =
        THREE.iter().flat_map(|l| [l.0, l.1]).map(|h| (h as i32 - 8)..(h as i32 + 8)).collect();
    let one = climb_alone(&mut capture, |_, _| edges.clone());
    let (low, more) = three();
    let all = climb(&mut capture, &edges, low, &more);
    println!("all three: {} levels at most, at {} m", all.0, all.1);
    assert!(f64::from(all.0) <= 1.1 * f64::from(one.0), "{all:?} against {one:?}");
}

/// The same over the whole climb, a metre out of every ten: some 7,000 frames, so it's run by hand.
/// Each layer alone is climbed past only from 150 m under it to 150 m over, which can only make
/// what's allowed smaller.
#[test]
#[ignore = "measured by hand"]
fn climbing_all_the_way_through_three_layers_nothing_jumps() {
    let Some(mut capture) = capture(96, 54) else { return };
    let sampled = |from: f32, to: f32| {
        (from as i32 / 10 - 15..to as i32 / 10 + 15).map(|h| h * 10..h * 10 + 2).collect::<Vec<_>>()
    };
    let one = climb_alone(&mut capture, sampled);
    let (low, more) = three();
    let all = climb(&mut capture, &sampled(THREE[0].0, THREE[2].1), low, &more);
    println!("all three: {} levels at most, at {} m", all.0, all.1);
    assert!(f64::from(all.0) <= 1.1 * f64::from(one.0), "{all:?} against {one:?}");
}

/// The grain near the horizon, a number and no gate: how much a pixel changes from one frame to the
/// next in a still view 2 to 5 degrees up with the temporal pass on, and what the picture is.
#[test]
#[ignore = "measured by hand"]
fn measure_the_grain_near_the_horizon() {
    let (width, height) = (960, 108);
    let Some(mut capture) = capture(width, height) else { return };
    let inputs = FrameInputs { dt: 1.0 / 60.0, ..view(300.0, 3.5, 3.0, 35.0) };
    let (low, more) = three();
    for cover in [0.25, 0.5] {
        let low = CloudLayer { coverage: cover, ..low };
        let more = more.map(|l| CloudAbove { coverage: cover, ..l });
        for (name, above) in [("one layer", &more[..0]), ("two", &more[..1]), ("three", &more[..])] {
            capture.renderer_mut().set_temporal(true);
            let mut last = shot(&mut capture, &inputs, Some(low), above);
            for _ in 0..40 {
                last = capture.frame(&inputs).expect("frame");
            }
            let mut changes = Vec::new();
            for _ in 0..16 {
                let next = capture.frame(&inputs).expect("frame");
                changes.extend(
                    last.chunks(4)
                        .zip(next.chunks(4))
                        .map(|(a, b)| (0..3).map(|c| f64::from(a[c].abs_diff(b[c]))).sum::<f64>() / 3.0),
                );
                last = next;
            }
            changes.sort_by(f64::total_cmp);
            println!(
                "cover {cover}, {name}: {:.2} levels a frame on average, 99% under {:.1}, {:.0} at most",
                changes.iter().sum::<f64>() / changes.len() as f64,
                changes[changes.len() * 99 / 100],
                changes[changes.len() - 1]
            );
        }
    }
}
