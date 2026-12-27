//! Terrarium pixels and immutable tile identities. Decode is outside sampling.
use crate::error::WorldError;
use sha2::{Digest, Sha256};
use std::io::Cursor;
use vfs_core::{fdlibm::oracle as math, math::clamp};
pub const TILE_SIZE: usize = 256;
pub const CONTACT_ZOOM: u8 = 14;
pub const MAX_MERCATOR_LAT: f64 = 1.4844222297453324;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub struct TileKey {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}
impl TileKey {
    pub fn new(z: u8, x: u32, y: u32) -> Result<Self, WorldError> {
        if z > 22 || x >= (1 << z) || y >= (1 << z) {
            return Err(WorldError::Tile("invalid tile coordinates"));
        }
        Ok(Self { z, x, y })
    }
    pub fn at(lat: f64, lon: f64, z: u8) -> Result<Self, WorldError> {
        if z > 22 || !lat.is_finite() || !lon.is_finite() || lat.abs() > std::f64::consts::FRAC_PI_2 {
            return Err(WorldError::Tile("invalid lookup coordinates or zoom"));
        }
        let n = 1_u32 << z;
        Ok(Self {
            z,
            x: (mercator_u(lon) * f64::from(n)).floor() as u32,
            y: ((mercator_v(lat) * f64::from(n)).floor() as u32).min(n - 1),
        })
    }
    pub fn name(self) -> String {
        format!("{}/{}/{}", self.z, self.x, self.y)
    }
    /// The eight tiles round this one at its zoom, west to east and north to south, wrapping
    /// across the antimeridian; none past the poles, and each once where a zoom is too coarse to
    /// have three columns.
    pub fn neighbours(self) -> impl Iterator<Item = TileKey> {
        let n = 1_i64 << self.z;
        let columns: &'static [i64] = match n {
            1 => &[0],
            2 => &[-1, 0],
            _ => &[-1, 0, 1],
        };
        (-1_i64..=1).flat_map(move |dy| columns.iter().map(move |&dx| (dx, dy))).filter_map(
            move |(dx, dy)| {
                let y = i64::from(self.y) + dy;
                ((dx, dy) != (0, 0) && (0..n).contains(&y)).then(|| TileKey {
                    z: self.z,
                    x: (i64::from(self.x) + dx).rem_euclid(n) as u32,
                    y: y as u32,
                })
            },
        )
    }
}
pub fn mercator_u(lon: f64) -> f64 {
    ((((lon + std::f64::consts::PI) / (2.0 * std::f64::consts::PI)) % 1.0) + 1.0) % 1.0
}
pub fn mercator_v(lat: f64) -> f64 {
    clamp(
        0.5 - math::asinh(math::tan(clamp(lat, -MAX_MERCATOR_LAT, MAX_MERCATOR_LAT)))
            / (2.0 * std::f64::consts::PI),
        0.0,
        1.0,
    )
}
pub fn inverse_mercator_v(v: f64) -> f64 {
    math::atan(math::sinh(std::f64::consts::PI * (1.0 - 2.0 * v)))
}
#[derive(Debug)]
pub struct TerrainTile {
    pub key: TileKey,
    pub name: String,
    content_hash: String,
    source_hash: Option<String>,
    pub(crate) heights: Box<[f32]>,
}
impl TerrainTile {
    pub fn heights(&self) -> &[f32] {
        &self.heights
    }
    pub fn content_hash(&self) -> &str {
        &self.content_hash
    }
    pub fn source_hash(&self) -> Option<&str> {
        self.source_hash.as_deref()
    }
    pub fn from_heights(key: TileKey, heights: Vec<f32>) -> Result<Self, WorldError> {
        TileKey::new(key.z, key.x, key.y)?;
        if heights.len() != TILE_SIZE * TILE_SIZE || !heights.iter().all(|v| v.is_finite()) {
            return Err(WorldError::Tile("invalid decoded heights"));
        }
        let mut digest = Sha256::new();
        for h in &heights {
            digest.update(h.to_bits().to_le_bytes());
        }
        Ok(Self {
            key,
            name: key.name(),
            content_hash: format!("{:x}", digest.finalize()),
            source_hash: None,
            heights: heights.into_boxed_slice(),
        })
    }
    /// A Terrarium PNG's heights as they are, bit for bit: the fixtures pin these.
    pub fn from_png(key: TileKey, bytes: &[u8]) -> Result<Self, WorldError> {
        let mut tile = Self::from_heights(key, decode_png(bytes)?)?;
        tile.source_hash = Some(format!("{:x}", Sha256::digest(bytes)));
        Ok(tile)
    }
    /// What the elevation stream loads: [`Self::from_png`]'s heights mended ([`mend`]), so a pixel
    /// no ground has, or a needle, neither stands in the terrain drawn nor in the ground flown
    /// over. A tile without either is [`Self::from_png`]'s, its hash too.
    pub fn from_png_mended(key: TileKey, bytes: &[u8]) -> Result<Self, WorldError> {
        Self::made_from(key, Self::decode_mended(key, bytes)?, bytes)
    }
    /// [`Self::from_png_mended`]'s heights alone.
    pub(crate) fn decode_mended(key: TileKey, bytes: &[u8]) -> Result<Vec<f32>, WorldError> {
        let mut heights = decode_png(bytes)?;
        let mended = mend(key, &mut heights)?;
        if mended > 0 {
            log::debug!("elevation {}: {mended} pixels mended", key.name());
        }
        Ok(heights)
    }
    /// A tile of `heights` that came from `bytes`.
    pub(crate) fn made_from(key: TileKey, heights: Vec<f32>, bytes: &[u8]) -> Result<Self, WorldError> {
        let mut tile = Self::from_heights(key, heights)?;
        tile.source_hash = Some(format!("{:x}", Sha256::digest(bytes)));
        Ok(tile)
    }
    /// The tile `key` from the quarter of `over`, the tile over it, that it covers: its heights read
    /// straight between `over`'s posts, as the sampler reads them where `key` isn't here.
    pub(crate) fn quarter(key: TileKey, over: &Self) -> Result<Self, WorldError> {
        if over.key != (TileKey { z: key.z.wrapping_sub(1), x: key.x / 2, y: key.y / 2 }) {
            return Err(WorldError::Tile("not the tile over it"));
        }
        // The posts of `over` before and after one of this tile's, and how far it is between them.
        let between = |tile: u32, post: usize| {
            let at = (f64::from(tile % 2) * TILE_SIZE as f64 + post as f64 + 0.5) / 2.0 - 0.5;
            let near = at.floor();
            let inside = |post: f64| post.clamp(0.0, (TILE_SIZE - 1) as f64) as usize;
            (inside(near), inside(near + 1.0), at - near)
        };
        let columns: Vec<_> = (0..TILE_SIZE).map(|q| between(key.x, q)).collect();
        let mut heights = Vec::with_capacity(TILE_SIZE * TILE_SIZE);
        for r in 0..TILE_SIZE {
            let (above, below, t) = between(key.y, r);
            heights.extend(columns.iter().map(|&(west, east, s)| {
                let height = |row: usize, column: usize| f64::from(over.heights[row * TILE_SIZE + column]);
                let row = |row: usize| height(row, west) * (1.0 - s) + height(row, east) * s;
                (row(above) * (1.0 - t) + row(below) * t) as f32
            }));
        }
        let mut tile = Self::from_heights(key, heights)?;
        tile.source_hash = over.source_hash.clone();
        Ok(tile)
    }
}
/// A Terrarium PNG's heights, row by row.
fn decode_png(bytes: &[u8]) -> Result<Vec<f32>, WorldError> {
    if bytes.len() > 1024 * 1024 {
        return Err(WorldError::Tile("encoded tile exceeds 1MiB"));
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info()?;
    if reader.info().width != 256
        || reader.info().height != 256
        || reader.info().bit_depth != png::BitDepth::Eight
    {
        return Err(WorldError::Tile("expected 256x256 8-bit Terrarium PNG"));
    }
    let mut buffer = vec![0; reader.output_buffer_size().ok_or(WorldError::Tile("invalid PNG output size"))?];
    let info = reader.next_frame(&mut buffer)?;
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        _ => return Err(WorldError::Tile("expected RGB/RGBA or expanded indexed PNG")),
    };
    Ok(buffer[..info.buffer_size()]
        .chunks_exact(channels)
        .map(|p| (f64::from(p[0]) * 256.0 + f64::from(p[1]) + f64::from(p[2]) / 256.0 - 32768.0) as f32)
        .collect())
}

/// Heights no ground has: under the deepest sea floor or over the highest peak, Terrarium's black
/// and white pixels (-32 768 and 32 767 m) among them. A zoom-12 tile near 43.05 N, 71.13 W came
/// with its top row alternating between the two, which stood a 32 km column on KBOS's horizon.
pub const LOWEST_M: f32 = -11_500.0;
pub const HIGHEST_M: f32 = 9_000.0;
/// A needle: a pixel further from the median of its neighbours than `NEEDLE_M`, or `NEEDLE_SLOPE`
/// times the pixel's width where that is more. No ground rises so steeply on every side of a
/// pixel; zoom-10 tiles round Boston hold one- and two-pixel needles of 600 to 1 700 m over
/// ground some 260 m up, and the fixtures' zoom-8 tiles three, one of 6 512 m in Wyoming, whose
/// highest peak is 4 209 m. Where a pixel is a few kilometres wide, from zoom 6 or so, a mountain
/// fits in it and nothing is taken for a needle.
pub const NEEDLE_M: f64 = 300.0;
pub const NEEDLE_SLOPE: f64 = 3.0;

/// The zooms whose holes are mended: the one the wheels touch, and the one drawn where that isn't at
/// hand. Coarser pixels are wide enough for real ground to look the same.
const HOLE_ZOOMS: std::ops::RangeInclusive<u8> = 13..=14;
/// Ground under this height, metres, may be a hole; dry land hardly goes there, and the sea is drawn
/// over it.
const HOLE_M: f32 = -50.0;
/// How far under the ground either side of it a trench's floor lies at least, metres.
const TRENCH_M: f32 = 45.0;
/// Neighbouring pixels further apart in height than this, metres, aren't one piece of ground.
const PIECE_STEP_M: f32 = 100.0;
/// A piece of ground this many pixels wide or more isn't a hole: coarse surveys of real sea floors step
/// as steeply, in bigger pieces.
const PIECE_PIXELS: usize = 512;
/// A hole's edges: the pixels beside it under the first height and over the second down a trench, metres.
const EDGE_M: f32 = -5.0;
const EDGE_TRENCH_M: f32 = 10.0;

/// The pixels beside one more than `TRENCH_M` higher or lower, or beside one dropped.
fn steep(heights: &[f32], dropped: &[bool]) -> Vec<usize> {
    const N: usize = TILE_SIZE;
    // A dropped pixel is a step from any kept one.
    let kept: Vec<f32> =
        heights.iter().zip(dropped).map(|(&h, &d)| if d { f32::INFINITY } else { h }).collect();
    let mut steep = vec![false; N * N];
    // Each pixel against the ones right of it, below it and below it to either side.
    for (across, down) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
        let (from, to) = (usize::from(across < 0), N - usize::from(across > 0));
        for y in 0..N - down {
            let row = y * N + from;
            let other = ((y + down) * N + from).strict_add_signed(across);
            let mut step = [false; N];
            let step = &mut step[..to - from];
            for ((s, a), b) in step.iter_mut().zip(&kept[row..]).zip(&kept[other..]) {
                *s = (a - b).abs() > TRENCH_M;
            }
            for at in [row, other] {
                steep[at..].iter_mut().zip(&*step).for_each(|(here, &s)| *here |= s);
            }
        }
    }
    (0..N * N).filter(|&i| steep[i]).collect()
}

/// Drops the holes that aren't needles, of a tile's kept pixels: trenches a pixel wide, less deep than a
/// needle is high, and pits whose sides fall as a ramp does, where each pixel is its neighbours' median.
/// Both are in Terrarium where a survey's missing heights were blended into the ground beside them
/// (docs/design/m8-broken-elevation.md).
fn drop_holes(heights: &[f32], dropped: &mut [bool]) {
    const N: usize = TILE_SIZE;
    // Whether nothing here can be one, as in nearly every tile.
    if heights.iter().zip(dropped.iter()).all(|(&h, &d)| d || h >= HOLE_M) {
        return;
    }
    let beside = |i: usize| {
        let (x, y) = (i % N, i / N);
        (y.saturating_sub(1)..=(y + 1).min(N - 1))
            .flat_map(move |b| (x.saturating_sub(1)..=(x + 1).min(N - 1)).map(move |a| b * N + a))
            .filter(move |&j| j != i)
    };
    // Whether pixel `i` lies over `deep` down a trench a pixel wide: under the kept pixels either side of
    // it, up to three away, along the row, the column or a diagonal. Off the tile's edge, or with all three
    // dropped, a side says nothing, and along the row or the column the other is enough.
    let in_trench = |dropped: &[bool], i: usize, deep: f32| {
        let (x, y) = ((i % N) as isize, (i / N) as isize);
        let at = |dx: isize, dy: isize| {
            let (a, b) = (x + dx, y + dy);
            let inside = (0..N as isize).contains(&a) && (0..N as isize).contains(&b);
            inside.then(|| b as usize * N + a as usize)
        };
        let side = |dx: isize, dy: isize| {
            (1..=3)
                .map_while(|r| at(r * dx, r * dy))
                .find(|&j| !dropped[j])
                .map_or(f32::INFINITY, |j| heights[j])
        };
        let over = |h: f32| h - heights[i] > deep;
        // One of the four pixels of a low square is a wide low place's corner, and no trench.
        let low = |dx: isize, dy: isize| at(dx, dy).is_some_and(|j| !dropped[j] && !over(heights[j]));
        let square = |dx: isize, dy: isize| low(dx, 0) && low(0, dy) && low(dx, dy);
        [(1, 0), (0, 1)].into_iter().any(|(dx, dy)| {
            let (a, b) = (side(dx, dy), side(-dx, -dy));
            over(a) && over(b) && a.min(b).is_finite()
        }) || [(1, 1), (1, -1)].into_iter().any(|(dx, dy)| {
            let (a, b) = (side(dx, dy), side(-dx, -dy));
            over(a) && over(b) && a.max(b).is_finite() && !square(dx, -dy) && !square(-dx, dy)
        })
    };
    // A trench's pixels and a pit's outer ones each lie beside a step or a pixel dropped, so those alone are
    // looked at: most low ground has none.
    let mut steep = steep(heights, dropped);
    let mut holes: Vec<usize> = steep
        .iter()
        .copied()
        .filter(|&i| !dropped[i] && heights[i] < HOLE_M && in_trench(dropped, i, TRENCH_M))
        .collect();
    for &i in &holes {
        dropped[i] = true;
    }
    steep.extend(holes.iter().flat_map(|&i| beside(i)));
    // The pieces of ground wholly that low, each from one of those out.
    let kept = dropped.iter().filter(|&&d| !d).count();
    let mut seen = vec![false; N * N];
    let mut pits = Vec::new();
    for first in steep {
        if seen[first] || dropped[first] || heights[first] >= HOLE_M {
            continue;
        }
        seen[first] = true;
        let (mut piece, mut next, mut higher) = (vec![first], 0, false);
        while let Some(&i) = piece.get(next) {
            next += 1;
            for j in beside(i).filter(|&j| !dropped[j] && (heights[i] - heights[j]).abs() <= PIECE_STEP_M) {
                if heights[j] >= HOLE_M {
                    higher = true;
                } else if !seen[j] {
                    seen[j] = true;
                    piece.push(j);
                }
            }
        }
        if !higher && piece.len() < PIECE_PIXELS {
            pits.extend(piece);
        }
    }
    if pits.len() < kept {
        for &i in &pits {
            dropped[i] = true;
        }
        holes.extend(pits);
    }
    // Their edges, pass by pass, each against the pixels kept as it began.
    while !holes.is_empty() {
        let mut edge: Vec<usize> = holes.iter().flat_map(|&i| beside(i)).filter(|&j| !dropped[j]).collect();
        edge.sort_unstable();
        edge.dedup();
        edge.retain(|&j| heights[j] < EDGE_M && in_trench(dropped, j, EDGE_TRENCH_M));
        for &j in &edge {
            dropped[j] = true;
        }
        holes = edge;
    }
}

/// Mends `heights`, a tile's pixels row by row: heights no ground has and needles are dropped,
/// and each dropped pixel takes the mean of its kept neighbours, ring by ring from the kept ground
/// in. A pixel is judged against the median of its kept neighbours, or where fewer than three are
/// kept, of the kept pixels two or three away: so a cluster of bad pixels (a zoom-14 tile in
/// Boston Harbor holds pits of 5 500 to 10 850 m in a few rows) is peeled from its edges in, pass
/// by pass, until no more drop. Where the wheels touch, the holes that aren't needles go too
/// ([`drop_holes`]). Returns how many it mended; a tile with no ground left is an error.
pub fn mend(key: TileKey, heights: &mut [f32]) -> Result<usize, WorldError> {
    const N: usize = TILE_SIZE;
    // Its fields are public: a key past zoom 22 would overflow the shift below (Antigravity).
    TileKey::new(key.z, key.x, key.y)?;
    if heights.len() != N * N {
        return Err(WorldError::Tile("invalid decoded heights"));
    }
    let rows = f64::from(1_u32 << key.z);
    let lat = inverse_mercator_v((f64::from(key.y) + 0.5) / rows);
    let pixel_m = std::f64::consts::TAU * 6_378_137.0 * math::cos(lat) / rows / N as f64;
    let needle = NEEDLE_M.max(NEEDLE_SLOPE * pixel_m);
    // The pixels up to `r` away from pixel `i`, inside the tile, `i` not among them.
    let around = |i: usize, r: isize| {
        let (x, y) = ((i % N) as isize, (i / N) as isize);
        (-r..=r)
            .flat_map(move |dy| (-r..=r).map(move |dx| (x + dx, y + dy)))
            .filter(move |&(nx, ny)| {
                (nx, ny) != (x, y) && (0..N as isize).contains(&nx) && (0..N as isize).contains(&ny)
            })
            .map(|(nx, ny)| ny as usize * N + nx as usize)
    };
    let mut dropped: Vec<bool> = heights.iter().map(|h| !(LOWEST_M..=HIGHEST_M).contains(h)).collect();
    // Needles, pass by pass, each pass against the pixels kept as it began, so the order within a
    // pass doesn't matter; after the first, only pixels near one just dropped are judged again.
    let mut judge: Vec<usize> = (0..N * N).collect();
    for _ in 0..N {
        let needles: Vec<usize> = judge
            .iter()
            .copied()
            .filter(|&i| {
                if dropped[i] {
                    return false;
                }
                // Most pixels lie within a needle's height of all their neighbours, so of their median.
                let (x, y) = (i % N, i / N);
                if (1..N - 1).contains(&x) && (1..N - 1).contains(&y) {
                    let (mut low, mut high, mut kept) = (f32::INFINITY, f32::NEG_INFINITY, true);
                    for j in [i - N - 1, i - N, i - N + 1, i - 1, i + 1, i + N - 1, i + N, i + N + 1] {
                        kept &= !dropped[j];
                        low = low.min(heights[j]);
                        high = high.max(heights[j]);
                    }
                    let h = heights[i];
                    if kept && f64::from((h - low).abs()) <= needle && f64::from((high - h).abs()) <= needle {
                        return false;
                    }
                }
                // The kept pixels one away, or two or three where fewer than three are, in place.
                let mut kept = [0.0_f32; 48];
                let mut k = 0;
                for r in 1..=3 {
                    k = 0;
                    for j in around(i, r).filter(|&j| !dropped[j]) {
                        kept[k] = heights[j];
                        k += 1;
                    }
                    if k >= 3 {
                        break;
                    }
                }
                if k < 3 {
                    return false;
                }
                let kept = &mut kept[..k];
                kept.sort_unstable_by(f32::total_cmp);
                let median = if k % 2 == 1 {
                    f64::from(kept[k / 2])
                } else {
                    (f64::from(kept[k / 2 - 1]) + f64::from(kept[k / 2])) / 2.0
                };
                (f64::from(heights[i]) - median).abs() > needle
            })
            .collect();
        if needles.is_empty() {
            break;
        }
        for &i in &needles {
            dropped[i] = true;
        }
        let mut next: Vec<usize> =
            needles.iter().flat_map(|&i| around(i, 3)).filter(|&j| !dropped[j]).collect();
        next.sort_unstable();
        next.dedup();
        judge = next;
    }
    if HOLE_ZOOMS.contains(&key.z) {
        drop_holes(heights, &mut dropped);
    }
    let mut left: Vec<usize> = (0..N * N).filter(|&i| dropped[i]).collect();
    let mended = left.len();
    if mended == N * N {
        return Err(WorldError::NoGround);
    }
    while !left.is_empty() {
        let filled: Vec<(usize, f32)> = left
            .iter()
            .filter_map(|&i| {
                let (sum, count) = around(i, 1)
                    .filter(|&j| !dropped[j])
                    .fold((0.0_f64, 0_u32), |(s, c), j| (s + f64::from(heights[j]), c + 1));
                (count > 0).then(|| (i, (sum / f64::from(count)) as f32))
            })
            .collect();
        for &(i, h) in &filled {
            heights[i] = h;
            dropped[i] = false;
        }
        left.retain(|&i| dropped[i]);
    }
    Ok(mended)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_has_eight_neighbours_across_the_antimeridian_and_fewer_at_the_poles() {
        let names = |key: TileKey| key.neighbours().map(TileKey::name).collect::<Vec<_>>();
        assert_eq!(
            names(TileKey { z: 3, x: 4, y: 4 }),
            ["3/3/3", "3/4/3", "3/5/3", "3/3/4", "3/5/4", "3/3/5", "3/4/5", "3/5/5"]
        );
        assert_eq!(
            names(TileKey { z: 3, x: 0, y: 4 }),
            ["3/7/3", "3/0/3", "3/1/3", "3/7/4", "3/1/4", "3/7/5", "3/0/5", "3/1/5"]
        );
        assert_eq!(names(TileKey { z: 3, x: 7, y: 0 }), ["3/6/0", "3/0/0", "3/6/1", "3/7/1", "3/0/1"]);
        assert_eq!(names(TileKey { z: 1, x: 0, y: 0 }), ["1/1/0", "1/1/1", "1/0/1"]);
        assert!(names(TileKey { z: 0, x: 0, y: 0 }).is_empty());
    }

    /// A row of Terrarium's black and white pixels takes the ground beside it, and a needle its
    /// neighbours' height; a cliff, a peak and a tile with nothing wrong stay as they are.
    #[test]
    fn mending_drops_heights_no_ground_has_and_needles_only() {
        let key = TileKey { z: 10, x: 309, y: 378 };
        let ground = |x: usize, y: usize| 200.0 + x as f32 * 0.5 + y as f32 * 0.25;
        let mut heights: Vec<f32> =
            (0..TILE_SIZE * TILE_SIZE).map(|i| ground(i % TILE_SIZE, i / TILE_SIZE)).collect();
        let clean = heights.clone();
        assert_eq!(mend(key, &mut heights).unwrap(), 0);
        assert_eq!(heights, clean);
        for (x, h) in heights[..TILE_SIZE].iter_mut().enumerate() {
            *h = if x % 2 == 0 { -32768.0 } else { 32767.0 };
        }
        heights[100 * TILE_SIZE + 50] = 1987.0;
        heights[99 * TILE_SIZE + 50] = 1947.0;
        assert_eq!(mend(key, &mut heights).unwrap(), TILE_SIZE + 2);
        for (i, (h, c)) in heights.iter().zip(&clean).enumerate() {
            assert!((h - c).abs() < 1.0, "pixel {i}: {h} for {c}");
        }
        // A pit three pixels square, 10 km deep, in ground at sea level.
        let mut heights = vec![1.0; TILE_SIZE * TILE_SIZE];
        for y in 40..43 {
            for x in 60..63 {
                heights[y * TILE_SIZE + x] = -10_000.0;
            }
        }
        assert_eq!(mend(key, &mut heights).unwrap(), 9);
        assert!(heights.iter().all(|&h| (h - 1.0).abs() < 1e-6), "the pit is filled");
        // A cliff 1 000 m high between two pixels, and a peak 250 m over its neighbours, at zoom 14.
        let key = TileKey { z: 14, x: 4960, y: 6059 };
        let mut heights: Vec<f32> =
            (0..TILE_SIZE * TILE_SIZE).map(|i| if i % TILE_SIZE < 128 { 0.0 } else { 1000.0 }).collect();
        heights[10 * TILE_SIZE + 10] = 250.0;
        let kept = heights.clone();
        assert_eq!(mend(key, &mut heights).unwrap(), 0);
        assert_eq!(heights, kept);
        // No ground at all.
        let mut heights = vec![32767.0; TILE_SIZE * TILE_SIZE];
        assert!(mend(key, &mut heights).is_err());
        // A key no tile has, refused before anything is shifted by its zoom.
        let mut heights = vec![0.0; TILE_SIZE * TILE_SIZE];
        assert!(mend(TileKey { z: 40, x: 0, y: 0 }, &mut heights).is_err());
        assert!(TerrainTile::from_png_mended(TileKey { z: 40, x: 0, y: 0 }, b"not PNG").is_err());
    }

    /// Kennedy's two kinds of hole (m8-broken-elevation.md): a ramp down from the ground, where every pixel is
    /// its neighbours' median, and a trench a pixel wide with a floor less than a needle deep, which runs
    /// out to the ground at its end. Both take the ground round them. Zoom 12 keeps them.
    #[test]
    fn mending_drops_ramps_and_trenches_where_the_wheels_touch() {
        let key = TileKey { z: 14, x: 4833, y: 6165 };
        let ground = |x: usize, y: usize| 2.0 + (x + y) as f32 * 0.01;
        let clean: Vec<f32> =
            (0..TILE_SIZE * TILE_SIZE).map(|i| ground(i % TILE_SIZE, i / TILE_SIZE)).collect();
        let mut heights = clean.clone();
        // Four rows, each 2 041 m under the last, 30 pixels long, at the tile's edge.
        for y in 0..4 {
            for x in 100..130 {
                heights[y * TILE_SIZE + x] = -2041.0 * (4 - y) as f32;
            }
        }
        // A trench 170 m deep down the tile, whose end comes up by 18 m a pixel.
        for y in 60..110 {
            heights[y * TILE_SIZE + 200] = (-170.0_f32).max(-18.0 * (110 - y) as f32);
        }
        let broken = heights.iter().zip(&clean).filter(|(h, c)| h != c).count();
        let served = heights.clone();
        assert!(mend(key, &mut heights).unwrap() >= broken - 1);
        for (i, (h, c)) in heights.iter().zip(&clean).enumerate() {
            let last = i == 109 * TILE_SIZE + 200;
            assert!((h - c).abs() < if last { 25.0 } else { 1.0 }, "pixel {i}: {h} for {c}");
        }
        // Zoom 13 is mended the same, and zoom 12 only by today's steps.
        let mut parent = served.clone();
        assert!(mend(TileKey { z: 13, x: 2416, y: 3082 }, &mut parent).unwrap() >= broken - 1);
        let mut coarse = served;
        mend(TileKey { z: 12, x: 1208, y: 1541 }, &mut coarse).unwrap();
        assert!(coarse[80 * TILE_SIZE + 200] < -160.0);
    }

    /// Real ground that steps as steeply stays to the bit: a sea floor in blocks, an atoll's side, a valley
    /// far under the sea with a gorge 40 m deep, and a gorge of any depth over it. So does a tile that's all
    /// one low piece, and one whose only ground is small and low.
    #[test]
    fn mending_keeps_real_ground_far_under_the_sea() {
        let key = TileKey { z: 14, x: 8000, y: 8000 };
        let tile = |of: &dyn Fn(usize, usize) -> f32| -> Vec<f32> {
            (0..TILE_SIZE * TILE_SIZE).map(|i| of(i % TILE_SIZE, i / TILE_SIZE)).collect()
        };
        let mut low = tile(&|_, _| -32768.0);
        low[100 * TILE_SIZE + 100..][..20].fill(-60.0);
        for (name, heights) in [
            // Blocks of 32 by 32 pixels, 120 and 240 m apart, down to -600 m.
            ("blocks", tile(&|x, y| -120.0 * (5.0 - ((x / 32 + 2 * (y / 32)) as f32 % 10.0 - 5.0).abs()))),
            ("an atoll's side", tile(&|x, _| if x < 90 { 2.0 } else { -280.0 })),
            ("a low valley", tile(&|x, y| -400.0 + y as f32 * 0.5 - if x == 128 { 40.0 } else { 0.0 })),
            ("a gorge over the sea", tile(&|x, _| if x == 128 { 0.0 } else { 250.0 })),
            ("all low", tile(&|x, _| -430.0 + x as f32)),
        ] {
            let mut mended = heights.clone();
            assert_eq!(mend(key, &mut mended).unwrap(), 0, "{name}");
            assert_eq!(mended, heights, "{name}");
        }
        mend(key, &mut low).unwrap();
        assert!(low.iter().all(|&h| h == -60.0));
    }
}
