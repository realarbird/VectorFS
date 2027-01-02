//! The small cells of middle cloud ("Finer puffs in the middle clouds" in
//! docs/design/m8-cloud-drawing.md): gates F2 to F6. F1 is a script's, `scripts/clouds/compare_frames.sh`.

use super::*;

/// A layer's base, top and cover, and whether its cells are a middle cloud's.
type Deck = (f32, f32, f32, bool);

/// Based as high as `base`, a middle layer as it's drawn now, and as one was before: today's cells.
fn middle(base: f32, cover: f32) -> Deck {
    (base, base + 500.0, cover, true)
}
fn todays(base: f32, cover: f32) -> Deck {
    (base, base + 1_500.0, cover, false)
}

/// Hands these over, the lowest first.
fn set(capture: &mut Capture, decks: &[Deck]) {
    let ((base, top, cover, finer), more) = (decks[0], &decks[1..]);
    let more: Vec<CloudAbove> = more
        .iter()
        .map(|&(base_m, top_m, coverage, finer)| CloudAbove { base_m, top_m, coverage, finer })
        .collect();
    capture.renderer_mut().set_clouds(Some(layer(base, top, cover)));
    capture.renderer_mut().set_clouds_above(Some(&more), finer);
}

/// The first frame a renderer with these draws.
fn draw(capture: &mut Capture, inputs: &FrameInputs, decks: &[Deck]) -> Vec<u8> {
    set(capture, decks);
    capture.renderer_mut().restart();
    capture.frame(inputs).expect("frame")
}

/// What a lone layer hides at each texel of its march, over `frames` of a still view.
fn hidden(capture: &mut Capture, inputs: &FrameInputs, deck: Deck, frames: usize) -> Vec<f32> {
    let mut sum = Vec::new();
    for n in 0..frames {
        match n {
            0 => draw(capture, inputs, &[deck]),
            _ => capture.frame(inputs).expect("frame"),
        };
        let march = marched(capture, 0);
        sum.resize(march.len(), 0.0);
        sum.iter_mut().zip(march).for_each(|(sum, m)| *sum += m[3] / frames as f32);
    }
    sum
}

/// How often neighbors along the rows of a map `across` wide lie either side of a half.
fn edges(map: &[f32], across: usize) -> usize {
    map.chunks(across).flat_map(|row| row.windows(2)).filter(|w| (w[0] > 0.5) != (w[1] > 0.5)).count()
}

/// The equator, Jackson Hole and 69 degrees north, where the noise's axes lie three ways.
const PLACES: [[f64; 2]; 3] = [[0.0, 0.0], AT, [1.2077, -0.8919]];

/// The `n`th of the spots round a place, some 30 km from the one before and from each other.
fn spot([lat, lon]: [f64; 2], n: usize) -> [f64; 2] {
    let n = n as f64;
    [lat + 0.0041 * (n * 0.618_034).fract() * 4.0, lon + 0.0047 * (n * 0.754_878).fract() * 5.0]
}

/// Gate F2: from straight below, a middle layer has 1.8 to 3.4 times the edges a kilometre of one with
/// today's cells, and hides as much of the sky.
fn cells_are_smaller_and_hide_as_much(spots: usize, frames: usize) {
    let Some(mut capture) = capture(WIDTH, HEIGHT) else { return };
    let mut seen = [(0, 0.0); 2];
    let mut texels = 0;
    for place in PLACES {
        for n in 0..spots {
            let inputs = view_from(spot(place, n), 100.0, 90.0, 40.0, 40.0);
            for (seen, deck) in seen.iter_mut().zip([todays(3_100.0, 0.4), middle(3_100.0, 0.4)]) {
                let map = hidden(&mut capture, &inputs, deck, frames);
                seen.0 += edges(&map, (WIDTH / 2) as usize);
                seen.1 += map.iter().sum::<f32>();
                texels += map.len() / 2;
            }
        }
    }
    // Along the layer's base, 3 km over the eye.
    let texel = 2.0 * 3.0 * 20.0_f64.to_radians().tan() / f64::from(HEIGHT / 2);
    let [(before, sky), (now, finer_sky)] =
        seen.map(|(edges, sky)| (edges as f64 / (texels as f64 * texel), f64::from(sky) / texels as f64));
    println!("{before:.2} edges a kilometre and {sky:.3} of the sky hidden, now {now:.2} and {finer_sky:.3}");
    let times = now / before;
    assert!((1.8..=3.4).contains(&times), "{times:.2} times the edges");
    assert!((sky - finer_sky).abs() <= 0.05, "{sky:.3} of the sky hidden, now {finer_sky:.3}");
}

#[test]
fn a_middle_layer_s_cells_are_smaller_and_hide_as_much() {
    cells_are_smaller_and_hide_as_much(6, 2);
}

#[test]
#[ignore = "gate F2 in full, 576 frames"]
fn a_middle_layer_s_cells_are_smaller_and_hide_as_much_at_36_spots() {
    cells_are_smaller_and_hide_as_much(12, 8);
}

/// The most a layer is like itself a kilometre or more on, seen from 3 km over it at four spots round a
/// place, and how far on that is, metres.
fn repeats(capture: &mut Capture, place: [f64; 2], deck: Deck) -> (f64, f64) {
    const ACROSS: i32 = 160;
    const DOWN: i32 = 90;
    // 45 degrees either way of straight down.
    let texel = 2.0 * 3_000.0 / f64::from(DOWN);
    let maps: Vec<Vec<f32>> = (0..4)
        .map(|n| {
            let inputs = view_from(spot(place, n), f64::from(deck.1) + 3_000.0, -90.0, 90.0, 40.0);
            let mut map = hidden(capture, &inputs, deck, 4);
            assert_eq!(map.len(), (ACROSS * DOWN) as usize);
            let mean = map.iter().sum::<f32>() / map.len() as f32;
            map.iter_mut().for_each(|v| *v -= mean);
            map
        })
        .collect();
    let like = |dx: i32, dy: i32| {
        let (mut sum, mut count) = (0.0, 0);
        for map in &maps {
            for y in dy.max(0)..(DOWN + dy).min(DOWN) {
                let (row, other) = ((y * ACROSS) as usize, ((y - dy) * ACROSS) as usize);
                let (from, to) = (dx as usize, ACROSS as usize);
                let pairs = map[row + from..row + to].iter().zip(&map[other..other + to - from]);
                sum += f64::from(pairs.map(|(a, b)| a * b).sum::<f32>());
                count += to - from;
            }
        }
        sum / count as f64
    };
    let itself = like(0, 0);
    let mut worst = (-1.0, 0.0);
    // Up to half the picture on each way.
    for dy in (-DOWN / 2..=DOWN / 2).step_by(2) {
        for dx in (0..=ACROSS / 2).step_by(2) {
            let on = texel * f64::from(dx).hypot(f64::from(dy));
            let r = like(dx, dy) / itself;
            if on >= 1_000.0 && r > worst.0 {
                worst = (r, on);
            }
        }
    }
    worst
}

/// Gate F3: no wallpaper from above.
#[test]
fn a_middle_layer_doesn_t_repeat() {
    let Some(mut capture) = capture(320, 180) else { return };
    let found = PLACES.map(|place| {
        let [before, now] =
            [todays(3_000.0, 0.45), middle(3_000.0, 0.45)].map(|deck| repeats(&mut capture, place, deck));
        println!(
            "at {:.1} degrees north {:.2} like itself {:.0} m on, today's cells {:.2} {:.0} m on",
            place[0].to_degrees(),
            now.0,
            now.1,
            before.0,
            before.1
        );
        now
    });
    assert!(found.iter().all(|(r, _)| *r <= 0.5), "{found:?}");
}

/// How much a pixel changes from one frame to the next in a still view with the temporal pass on, on
/// average, and what 99% of them stay under, levels.
fn grain(capture: &mut Capture, inputs: &FrameInputs, decks: &[Deck], settle: usize) -> (f64, f64) {
    capture.renderer_mut().set_temporal(true);
    let mut last = draw(capture, inputs, decks);
    for _ in 0..settle {
        last = capture.frame(inputs).expect("frame");
    }
    let mut changes = Vec::new();
    for _ in 0..12 {
        let next = capture.frame(inputs).expect("frame");
        let apart =
            |(a, b): (&[u8], &[u8])| (0..3).map(|c| f64::from(a[c].abs_diff(b[c]))).sum::<f64>() / 3.0;
        changes.extend(last.chunks(4).zip(next.chunks(4)).map(apart));
        last = next;
    }
    changes.sort_by(f64::total_cmp);
    (changes.iter().sum::<f64>() / changes.len() as f64, changes[changes.len() * 99 / 100])
}

/// Gate F4 for skies of these covers: the grain 2 to 5 degrees up at most half as much again as the same
/// sky's with today's cells, and at 15 and at 60 degrees as what that has at 2 to 5.
fn the_grain_is_no_coarser(across: u32, covers: &[f32], stacks: &[usize]) {
    let Some(mut capture) = capture(across, 108) else { return };
    let mut worst = 0.0_f64;
    for &cover in covers {
        for &layers in stacks {
            // Middle cloud by itself, over a low layer, and two of it over one.
            let sky = |middle: fn(f32, f32) -> Deck| match layers {
                1 => vec![middle(3_000.0, cover)],
                2 => vec![todays(1_000.0, cover), middle(3_000.0, cover)],
                _ => vec![todays(1_000.0, cover), middle(3_000.0, cover), middle(5_000.0, cover)],
            };
            let mut at = |pitch, middle| {
                let inputs = FrameInputs { dt: 1.0 / 60.0, ..view(300.0, pitch, 3.0, 35.0) };
                grain(&mut capture, &inputs, &sky(middle), 40)
            };
            let before = at(3.5, todays);
            for pitch in [3.5, 15.0, 60.0] {
                let now = at(pitch, middle);
                let then = at(pitch, todays);
                worst = worst.max(now.0 / before.0);
                println!(
                    "cover {cover}, {layers} layers, {pitch} degrees up: {:.2} levels a frame, 99% under {:.1}; \
                     today's {:.2} and {:.1}, and near the horizon {:.2} and {:.1}: {:.2} times",
                    now.0,
                    now.1,
                    then.0,
                    then.1,
                    before.0,
                    before.1,
                    now.0 / before.0
                );
            }
        }
    }
    assert!(worst <= 1.5, "{worst:.2} times");
}

#[test]
fn the_grain_of_middle_cloud_is_no_coarser() {
    the_grain_is_no_coarser(240, &[0.45], &[1]);
}

#[test]
#[ignore = "measured by hand"]
fn the_grain_of_middle_cloud_is_no_coarser_in_nine_skies() {
    the_grain_is_no_coarser(960, &[0.25, 0.45, 0.75], &[1, 2, 3]);
}

/// The most any pixel changes from each of these views to the next, and what they all do on average.
fn steps(capture: &mut Capture, views: impl Iterator<Item = FrameInputs>, decks: &[Deck]) -> Vec<(u8, f64)> {
    let mut last: Option<Vec<u8>> = None;
    let mut found = Vec::new();
    for inputs in views {
        let next = draw(capture, &inputs, decks);
        if let Some(last) = last {
            let sum: u64 = last.iter().zip(&next).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
            found.push((most(&last, &next), sum as f64 / next.len() as f64));
        }
        last = Some(next);
    }
    found
}

/// Gate F5: gate 5 again, with two middle layers over a low one: no more than a tenth over the most one
/// of them alone gives on the same climb, past all six edges.
fn climbing_nothing_jumps(pitches: &[f64], metres: i32) {
    let Some(mut capture) = capture(96, 54) else { return };
    let decks = [todays(1_000.0, 0.5), middle(3_000.0, 0.5), middle(5_000.0, 0.5)];
    let mut climb = |decks: &[Deck]| {
        let mut worst = 0;
        for pitch in pitches {
            for edge in [1_000, 2_500, 3_000, 3_500, 5_000, 5_500] {
                let views = (edge - metres..edge + metres).map(|h| view(f64::from(h), *pitch, 60.0, 35.0));
                worst = steps(&mut capture, views, decks).into_iter().map(|s| s.0).fold(worst, u8::max);
            }
        }
        worst
    };
    let alone = decks.map(|deck| climb(&[deck]));
    let all = climb(&decks);
    println!("a pixel changes {alone:?} levels at most in 1 m with each alone, {all} with all three");
    let one = alone.into_iter().max().expect("three");
    assert!(f64::from(all) <= 1.1 * f64::from(one), "{all}, alone {alone:?}");
}

#[test]
fn climbing_through_middle_layers_nothing_jumps() {
    climbing_nothing_jumps(&[0.0], 4);
}

#[test]
#[ignore = "gate F5 in full, 1,152 frames"]
fn climbing_through_middle_layers_nothing_jumps_up_level_or_down() {
    climbing_nothing_jumps(&[0.0, 25.0, -25.0], 8);
}

/// Gate F5: flying 6 km level under two middle layers, along each of the noise's axes, the metre across the
/// edge of a tile changes the picture as the two on either side of it do.
#[test]
fn flying_under_a_middle_layer_nothing_jumps() {
    let Some(mut capture) = capture(96, 54) else { return };
    let decks = [middle(3_000.0, 0.5), middle(5_000.0, 0.5)];
    let start = view(1_500.0, 30.0, 60.0, 35.0);
    let up = axes()[2];
    let mut crossed = [0; 3];
    let (mut across, mut beside) = (vec![], vec![]);
    for (axis, count) in DVec3::AXES.into_iter().zip(&mut crossed) {
        let along = (axis - up * axis.dot(up)).normalize();
        let eye = |s: f64| start.eye_ecef + along * s;
        // Whether the metre from `s` on crosses an edge of one of either layer's tiles, on any axis.
        let edge = |s: f64| {
            [DVec3::ZERO, SHIFTS[0]].iter().any(|shift| {
                [5_200.0, 5_200.0 / 2.5].iter().any(|tile| {
                    let cell = |s: f64| ((eye(s) + *shift) / *tile).floor();
                    cell(s) != cell(s + 1.0)
                })
            })
        };
        for s in (0..6_000).map(f64::from).filter(|s| edge(*s)) {
            *count += 1;
            let views = (-2..=3).map(|k| FrameInputs { eye_ecef: eye(s + f64::from(k)), ..start });
            let [a, b, at, c, d] = steps(&mut capture, views, &decks)[..] else { panic!("five metres") };
            across.push(at);
            beside.extend([a, b, c, d]);
            let most = a.1.max(b.1).max(c.1).max(d.1);
            assert!(at.1 <= 2.0 * most, "{:.2} levels on average across an edge, {most:.2} beside it", at.1);
        }
    }
    let most = |steps: &[(u8, f64)]| steps.iter().map(|s| s.0).max().expect("steps");
    let mean = |steps: &[(u8, f64)]| steps.iter().map(|s| s.1).sum::<f64>() / steps.len() as f64;
    let (most, mean) = ([most(&across), most(&beside)], [mean(&across), mean(&beside)]);
    println!(
        "{crossed:?} edges: a pixel changes {mean:.3?} levels on average across and beside, {most:?} at most"
    );
    assert!(crossed.iter().all(|n| *n >= 8), "{crossed:?}");
    assert!(f64::from(most[0]) <= 1.1 * f64::from(most[1]), "{most:?}");
    assert!(mean[0] <= 1.1 * mean[1], "{mean:?}");
}

/// Gate F6: gate 4 again, with middle layers over a low one. Each channel of the shadow map is that layer's
/// own map.
#[test]
fn each_channel_is_its_own_middle_layer_s_shadow() {
    let Some(mut capture) = Capture::for_test(16, 16) else { return };
    let inputs = view(300.0, 10.0, 50.0, 35.0);
    let decks = [todays(1_000.0, 0.5), middle(3_500.0, 0.6), middle(6_000.0, 0.4)];
    draw(&mut capture, &inputs, &decks);
    let all = shadow_map(&mut capture);
    for (i, deck) in decks.into_iter().enumerate() {
        capture.renderer_mut().clouds.shift_noise(if i == 0 { DVec3::ZERO } else { SHIFTS[i - 1] });
        draw(&mut capture, &inputs, &[deck]);
        let own = shadow_map(&mut capture);
        let worst = all.iter().zip(&own).map(|(a, o)| (a[i] - o[0]).abs()).fold(0.0, f32::max);
        let shaded = own.iter().filter(|o| o[0] < 0.5).count();
        println!("layer {i}: {worst} off at most, {shaded} of {} texels shaded", own.len());
        assert!(worst < 1e-3, "layer {i}: {worst}");
        assert!(shaded > own.len() / 20 && shaded < own.len() * 19 / 20, "layer {i}: {shaded} shaded");
    }
}

/// Gate F6: the shadow has the cells the layer's drawn with. Its edges are half as many again as today's
/// cells', at the least.
#[test]
fn a_middle_layer_s_shadow_has_its_small_cells() {
    let Some(mut capture) = Capture::for_test(16, 16) else { return };
    let inputs = view(300.0, 10.0, 50.0, 60.0);
    let [before, now] = [todays(3_000.0, 0.45), middle(3_000.0, 0.45)].map(|deck| {
        draw(&mut capture, &inputs, &[deck]);
        let map: Vec<f32> = shadow_map(&mut capture).iter().map(|t| t[0]).collect();
        edges(&map, 512)
    });
    println!("the shadow map has {now} edges, {before} with today's cells");
    assert!(2 * now >= 3 * before, "{now} edges, {before} with today's cells");
}

/// Gate F6: the sun's light under a low and a middle layer is what each lets through times the other.
#[test]
fn the_sun_comes_through_a_middle_layer_and_a_low_one() {
    let Some(mut capture) = Capture::for_test(16, 16) else { return };
    let [north, east, _] = axes();
    let (low, high) = (todays(1_000.0, 0.5), middle(4_000.0, 0.5));
    let mut worst = 0.0f32;
    let mut mean = [0.0f32; 3];
    for i in 0..40 {
        let mut inputs = view(100.0, 10.0, 50.0, 35.0);
        inputs.eye_ecef += north * (f64::from(i % 8) * 900.0) + east * (f64::from(i / 8) * 1_300.0);
        let mut through = |decks: &[Deck], shift| {
            capture.renderer_mut().clouds.shift_noise(shift);
            draw(&mut capture, &inputs, decks);
            let ([_, sun], [_, clear]) = forward_and_clear(&mut capture);
            sun[1] / clear[1]
        };
        let one = through(&[low], DVec3::ZERO);
        let other = through(&[high], SHIFTS[0]);
        let both = through(&[low, high], DVec3::ZERO);
        worst = worst.max((both - one * other).abs());
        mean.iter_mut().zip([one, other, both]).for_each(|(sum, v)| *sum += v / 40.0);
    }
    println!(
        "sunlight through the lower {:.3}, the middle one {:.3}, both {:.3}; {worst:.4} off at most",
        mean[0], mean[1], mean[2]
    );
    assert!(mean[0] > 0.1 && mean[0] < 0.9 && mean[1] > 0.1 && mean[1] < 0.9, "{mean:?}");
    assert!(worst < 0.03, "{worst} off the product");
}

/// Gate F6: a layer under a middle overcast is at most half as bright as in the open, seen from between them.
#[test]
fn a_layer_is_dark_under_a_middle_overcast() {
    let Some(mut capture) = capture(WIDTH, HEIGHT) else { return };
    let inputs = view(3_500.0, -35.0, 40.0, 40.0);
    let low = todays(1_000.0, 1.0);
    let open = draw(&mut capture, &inputs, &[low]);
    let under = draw(&mut capture, &inputs, &[low, middle(5_000.0, 1.0)]);
    let ratio = brightness(&under, 0..HEIGHT) / brightness(&open, 0..HEIGHT);
    println!("a deck under a middle overcast is {ratio:.3} as bright as in the open");
    assert!(ratio < 0.5, "{ratio:.3}");
}
