//! Compresses the ground's pictures to BC7, a quarter of their size (docs/design/m8-ground-pictures.md).
//!
//! Only mode 6 is written: a block of 4 by 4 dots gets one line of 16 colors between two ends. That
//! suits photographs. All of it is counted in whole numbers, so a picture compresses to the same bytes
//! on every machine.

/// Bytes in a block of 4 by 4 dots.
pub(crate) const BLOCK: usize = 16;

/// Red, green and blue of a block's 16 dots, row by row. In 16 bits the compiler does eight dots at once.
type Dots = [[i16; 16]; 3];
/// A block's two ends in 7 bits. The eighth and lowest is always 1, so opaque stays 255.
type Ends = [[i32; 3]; 2];

/// Compresses a square opaque RGBA picture, `side` dots across, into rows of blocks. A picture under 4
/// dots across fills one block with its last row and column repeated.
pub(crate) fn compress(rgba: &[u8], side: usize) -> Vec<u8> {
    let blocks = side.div_ceil(4);
    let mut out = Vec::with_capacity(blocks * blocks * BLOCK);
    for top in 0..blocks {
        for left in 0..blocks {
            let mut dots = [[0; 16]; 3];
            for (color, dots) in dots.iter_mut().enumerate() {
                for (i, dot) in dots.iter_mut().enumerate() {
                    let x = (left * 4 + i % 4).min(side - 1);
                    let y = (top * 4 + i / 4).min(side - 1);
                    *dot = rgba[(y * side + x) * 4 + color].into();
                }
            }
            out.extend_from_slice(&block(&dots));
        }
    }
    out
}

fn block(dots: &Dots) -> [u8; BLOCK] {
    if dots.iter().all(|color| color.iter().all(|v| *v == color[0])) {
        // An even value is halfway between two odd ones.
        let first = dots.map(|color| i32::from(color[0]));
        return pack(&[first.map(|v| (v - 1).max(0) / 2), first.map(|v| v / 2)], [7; 16]);
    }
    let mut ends = along_the_spread(dots);
    let (mut order, error) = choose(dots, &ends);
    if let Some(better) = fitted(dots, &order) {
        let (new_order, new_error) = choose(dots, &better);
        if new_error < error {
            (ends, order) = (better, new_order);
        }
    }
    pack(&ends, order)
}

/// The products of two rows of numbers, added up.
fn dot(a: &[i16; 16], b: &[i16; 16]) -> i32 {
    (0..16).map(|i| i32::from(a[i]) * i32::from(b[i])).sum()
}

/// For each of the 16, its three colors times `by`, added up.
fn along(colors: &Dots, by: [i16; 3]) -> [i32; 16] {
    let [by0, by1, by2] = by.map(i32::from);
    std::array::from_fn(|i| {
        i32::from(colors[0][i]) * by0 + i32::from(colors[1][i]) * by1 + i32::from(colors[2][i]) * by2
    })
}

/// Divides by the same number again and again, to an end's 7 bits: one division, and then products.
fn share(by: i64) -> impl Fn(i64) -> i32 {
    let part = i128::from((1_i64 << 62) / by + 1);
    move |v| (((i128::from(v) * part) >> 62) as i64).clamp(0, 127) as i32
}

/// The ends of the line through the middle of the dots, along which they spread the most.
fn along_the_spread(dots: &Dots) -> Ends {
    let mut sum = [0_i16; 3];
    // Sixteen times each dot's distance from the middle.
    let mut away = *dots;
    for (sum, away) in sum.iter_mut().zip(&mut away) {
        *sum = away.iter().sum();
        for v in away {
            *v = 16 * *v - *sum;
        }
    }
    let [rr, gg, bb] = [0, 1, 2].map(|c| i64::from(dot(&away[c], &away[c])));
    let [rg, rb, gb] = [(0, 1), (0, 2), (1, 2)].map(|(a, b)| i64::from(dot(&away[a], &away[b])));
    let mut line = [922_i64, 1024, 717];
    for _ in 0..4 {
        let [r, g, b] = line;
        let next = [rr * r + rg * g + rb * b, rg * r + gg * g + gb * b, rb * r + gb * g + bb * b];
        let most = next.iter().map(|v| v.abs()).max().unwrap_or(0);
        if most == 0 {
            break;
        }
        // Back to 11 bits.
        let over = 53_u32.saturating_sub(most.leading_zeros());
        line = next.map(|v| v >> over);
    }
    let length = line.iter().map(|v| v * v).sum::<i64>();
    let along = along(&away, line.map(|v| v as i16));
    let low = along.iter().copied().fold(i32::MAX, i32::min);
    let high = along.iter().copied().fold(i32::MIN, i32::max);
    let end = share(32 * length);
    [low, high].map(|t| [0, 1, 2].map(|c| end(i64::from(sum[c]) * length + line[c] * i64::from(t))))
}

/// How far along the line each dot's color is, in 64ths: 0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51,
/// 55, 60 and 64 for the 16 of them.
fn weights(order: &[i16; 16]) -> [i16; 16] {
    order.map(|i| ((i32::from(64 * i + 7) * 4370) >> 16) as i16)
}

/// The nearest of the 16 colors for each dot, and how far off they are in all.
fn choose(dots: &Dots, ends: &Ends) -> ([i16; 16], i32) {
    let [a, b] = ends.map(|end| end.map(|v| (2 * v + 1) as i16));
    let line = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let length = line.iter().map(|v| i32::from(*v) * i32::from(*v)).sum::<i32>().max(1);
    // Fifteen steps to the line's length, in 27 bits below the point.
    let step = ((15 << 27) + i64::from(length) / 2) / i64::from(length);
    let step = step as i32;
    let start = (0..3).map(|c| i32::from(a[c]) * i32::from(line[c])).sum::<i32>();
    let order = along(dots, line).map(|v| (((v - start).clamp(0, length) * step + (1 << 26)) >> 27) as i16);
    let to = weights(&order);
    let error = (0..3)
        .map(|c| {
            let off: [i16; 16] =
                std::array::from_fn(|i| (((64 - to[i]) * a[c] + to[i] * b[c] + 32) >> 6) - dots[c][i]);
            dot(&off, &off)
        })
        .sum();
    (order, error)
}

/// The ends that suit this order of colors best, by least squares. None if the dots don't settle it.
fn fitted(dots: &Dots, order: &[i16; 16]) -> Option<Ends> {
    let to = weights(order);
    let from = to.map(|v| 64 - v);
    let [aa, ab, bb] = [dot(&from, &from), dot(&from, &to), dot(&to, &to)].map(i64::from);
    let whole = aa * bb - ab * ab;
    if whole == 0 {
        return None;
    }
    let nearest = share(whole);
    let mut ends = [[0; 3]; 2];
    for (c, color) in dots.iter().enumerate() {
        let [a, b] = [dot(color, &from), dot(color, &to)].map(i64::from);
        for (end, v) in ends.iter_mut().zip([a * bb - b * ab, b * aa - a * ab]) {
            end[c] = nearest(32 * v);
        }
    }
    Some(ends)
}

/// Writes a mode 6 block. The first dot's color has only 3 bits, so it must be in the line's first half.
fn pack(ends: &Ends, mut order: [i16; 16]) -> [u8; BLOCK] {
    let [mut a, mut b] = *ends;
    if order[0] >= 8 {
        std::mem::swap(&mut a, &mut b);
        order = order.map(|i| 15 - i);
    }
    let mut bits = 1_u128 << 6;
    let mut at = 7;
    let mut put = |value: u128, count: u32| {
        bits |= value << at;
        at += count;
    };
    for c in 0..3 {
        put(a[c] as u128, 7);
        put(b[c] as u128, 7);
    }
    // Alpha's ends, and the lowest bit of each end: 255.
    put((1 << 16) - 1, 16);
    put(order[0] as u128, 3);
    for &i in &order[1..] {
        put(i as u128, 4);
    }
    bits.to_le_bytes()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// How far along the line each of the 16 colors is, in 64ths, from the format's description.
    const WEIGHTS: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

    #[test]
    fn the_colors_lie_where_the_format_says() {
        assert_eq!(weights(&std::array::from_fn(|i| i as i16)).map(i32::from), WEIGHTS);
    }

    /// A mode 6 block's dots, from the format's description and not from the code above.
    fn read(block: &[u8]) -> [[u8; 4]; 16] {
        let bits = u128::from_le_bytes(block.try_into().unwrap());
        assert_eq!(bits & 0x7f, 0x40, "mode 6");
        let take = |at: u32, count: u32| ((bits >> at) & ((1 << count) - 1)) as i32;
        // Red, green, blue and alpha, each with its first end and its second. Then the lowest bits.
        let end = |c: u32, k: u32| 2 * take(7 + 14 * c + 7 * k, 7) + take(63 + k, 1);
        std::array::from_fn(|i| {
            let i = i as u32;
            let w = WEIGHTS[if i == 0 { take(65, 3) } else { take(64 + 4 * i, 4) } as usize];
            std::array::from_fn(|c| (((64 - w) * end(c as u32, 0) + w * end(c as u32, 1) + 32) >> 6) as u8)
        })
    }

    /// The RGBA dots of a compressed square picture, `side` across.
    pub(crate) fn decompress(blocks: &[u8], side: usize) -> Vec<u8> {
        let across = side.div_ceil(4);
        assert_eq!(blocks.len(), across * across * BLOCK);
        let read: Vec<_> = blocks.chunks(BLOCK).map(read).collect();
        (0..side * side)
            .flat_map(|i| {
                let (x, y) = (i % side, i / side);
                read[y / 4 * across + x / 4][y % 4 * 4 + x % 4]
            })
            .collect()
    }

    /// How near `b` is to `a` in decibels, and the most any value is off.
    fn nearness(a: &[u8], b: &[u8]) -> (f64, u8) {
        assert_eq!(a.len(), b.len());
        let off =
            || a.iter().zip(b).enumerate().filter(|(i, _)| i % 4 != 3).map(|(_, (a, b))| a.abs_diff(*b));
        let squares: f64 = off().map(|d| f64::from(d).powi(2)).sum();
        let mean = squares / off().count() as f64;
        (10.0 * (255.0 * 255.0 / mean.max(1e-9)).log10(), off().max().unwrap_or(0))
    }

    /// Something like ground from above: smooth shades with grain in it, all channels nearly together.
    pub(crate) fn ground(side: usize) -> Vec<u8> {
        let mut grain = 12_345_u32;
        (0..side * side)
            .flat_map(|i| {
                let (x, y) = ((i % side) as f32, (i / side) as f32);
                grain = grain.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let shade = 110.0
                    + 45.0 * (x * 0.071).sin() * (y * 0.053).cos()
                    + 20.0 * (x * 0.31 + y * 0.27).sin()
                    + (grain >> 24) as f32 / 255.0 * 14.0;
                let dry = 12.0 * (x * 0.02 - y * 0.03).sin();
                [shade + dry, shade, shade * 0.7 - dry * 0.5, 255.0].map(|v| v.clamp(0.0, 255.0) as u8)
            })
            .collect()
    }

    /// Gate GP5 of docs/design/m8-ground-pictures.md, for blocks that are hard and for something like ground.
    #[test]
    fn a_compressed_picture_is_near_the_plain_one() {
        let plain = ground(64);
        let (near, _) = nearness(&plain, &decompress(&compress(&plain, 64), 64));
        assert!(near >= 42.0, "{near:.1} dB");
        // One color.
        for v in 0..=255_u8 {
            for dot in [[v, v, v, 255], [v, 255 - v, 40, 255], [v / 2, 0, 255, 255]] {
                let plain = dot.repeat(16);
                let (_, most) = nearness(&plain, &decompress(&compress(&plain, 4), 4));
                assert!(most <= u8::from(dot.contains(&0)), "{dot:?} is {most} off");
            }
        }
        // Black and white, as a runway's edge and as dots.
        for white in [|x: usize, _| x >= 3, |x, y| x > y, |x, y| (x + y) % 2 == 0, |x, y| x == 2 && y == 1] {
            let plain: Vec<u8> =
                (0..16).flat_map(|i| if white(i % 4, i / 4) { [255; 4] } else { [0, 0, 0, 255] }).collect();
            let (_, most) = nearness(&plain, &decompress(&compress(&plain, 4), 4));
            assert!(most <= 1, "{most} off");
        }
    }

    #[test]
    fn a_compressed_picture_is_opaque() {
        let dots = decompress(&compress(&ground(32), 32), 32);
        assert!(dots.chunks(4).all(|dot| dot[3] == 255));
    }

    /// The smallest copies are smaller than a block and still take a whole one.
    #[test]
    fn a_picture_smaller_than_a_block_fills_one() {
        for side in [1, 2] {
            let plain: Vec<u8> =
                (0..side * side).flat_map(|i| [40 + 60 * i as u8, 90 + 20 * i as u8, 30, 255]).collect();
            let blocks = compress(&plain, side);
            assert_eq!(blocks.len(), BLOCK);
            let (_, most) = nearness(&plain, &decompress(&blocks, side));
            assert!(most <= 2, "{side} across: {most} off");
            // The rest of the block repeats the edge, so nothing dark shows where it's drawn small.
            let all = decompress(&blocks, 4);
            assert_eq!(all[15 * 4..], all[((side - 1) * 4 + side - 1) * 4..][..4]);
        }
    }

    /// The same bytes on every machine: these were written down on one.
    #[test]
    fn a_block_compresses_to_the_same_bytes_everywhere() {
        let first = |rgba: &[u8]| u128::from_le_bytes(compress(rgba, 4).try_into().unwrap());
        let ramp: Vec<u8> = (0..16).flat_map(|i| [i * 9, 200 - i * 5, 30 + i * 3, 255]).collect();
        let edge: Vec<u8> =
            (0..16).flat_map(|i| if i % 4 > 1 { [230, 228, 220, 255] } else { [60, 80, 40, 255] }).collect();
        let grain: Vec<u8> = (0..16_u32)
            .flat_map(|i| {
                [80 + i * i * 7 % 64, 90 + i * i * 7 % 61, 60 + i * i * 5 % 53, 255].map(|v| v as u8)
            })
            .collect();
        let blocks = [first(&[100, 121, 0, 255].repeat(16)), first(&ramp), first(&edge), first(&grain)];
        let written = [
            0x7777_7777_7777_777f_fffe_0003_c78c_98c0,
            0xfedc_ba98_7654_3211_fffe_947b_ec90_c040,
            0xff00_ff00_ff00_ff01_ffff_b4a7_24fc_cec0,
            0xa8bd_7ee1_9dcd_f821_fffe_bcfb_d6d1_52c0,
        ];
        assert_eq!(blocks, written, "{blocks:032x?}");
    }
}
