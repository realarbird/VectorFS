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

/// Mends `heights`, a tile's pixels row by row: heights no ground has and needles are dropped,
/// and each dropped pixel takes the mean of its kept neighbours, ring by ring from the kept ground
/// in. A pixel is judged against the median of its kept neighbours, or where fewer than three are
/// kept, of the kept pixels two or three away: so a cluster of bad pixels (a zoom-14 tile in
/// Boston Harbor holds pits of 5 500 to 10 850 m in a few rows) is peeled from its edges in, pass
/// by pass, until no more drop. Returns how many it mended; a tile with no ground left is an error.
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
    let mut left: Vec<usize> = (0..N * N).filter(|&i| dropped[i]).collect();
    let mended = left.len();
    if mended == N * N {
        return Err(WorldError::Tile("no ground in the tile"));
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
}
