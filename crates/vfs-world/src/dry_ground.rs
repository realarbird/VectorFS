//! Which ground at or below the sea's level is dry (docs/design/m8-below-sea-level.md). The wheels take
//! bare ground that low for water, which in a polder it isn't. The elevation can't tell, so the app carries a
//! small map near its airports, made once from ESA WorldCover by `cargo xtask dry-ground`. It's in memory
//! before a flight and nothing downloads or replaces it, so the ground is the same for all of one.
//!
//! It holds whole tiles at the contact zoom, in cells of two pixels, which is as finely as the app reads the
//! cover. A cell beside water isn't dry, since the cover's banks can be a cell off. What it holds no tile for
//! is as it was: water.

use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Write};
use std::sync::{Arc, OnceLock};

use sha2::{Digest, Sha256};

use crate::error::WorldError;
use crate::landcover::{CLASS_SIZE, CLASS_ZOOM, LandCoverTile, class};
use crate::tiles::{CONTACT_ZOOM, TILE_SIZE, TileKey, mercator_u, mercator_v};

static FILE: &[u8] = include_bytes!("../data/dry-ground/dry-ground.bin");
/// The file's SHA-256, as its manifest has it.
const SHA256: &str = "c8966cf051a9f9153e5f9caea40fb09690b8512ce8313aa4543502c5d03c60c3";
const MAGIC: &[u8; 8] = b"VFSDRY01";
const BAD: WorldError = WorldError::Database("the dry ground's file is damaged");

/// Where the cell `column` to the right and `row` down of `key`'s north-west one is in the cover: its tile there,
/// and its place in that. None past the map's northern and southern edges.
fn in_the_cover(key: TileKey, [column, row]: [i64; 2]) -> Option<(TileKey, [usize; 2])> {
    const { assert!(CLASS_ZOOM + 1 == CONTACT_ZOOM && CLASS_SIZE == 2 * CELLS) };
    let (size, whole) = (CLASS_SIZE as i64, (CLASS_SIZE as i64) << CLASS_ZOOM);
    let x = (i64::from(key.x) * CELLS as i64 + column).rem_euclid(whole);
    let y = i64::from(key.y) * CELLS as i64 + row;
    (0..whole).contains(&y).then(|| {
        let tile = TileKey { z: CLASS_ZOOM, x: (x / size) as u32, y: (y / size) as u32 };
        (tile, [(x % size) as usize, (y % size) as usize])
    })
}

/// The cover's tiles that `key`, a contact tile, and the cells round it lie in.
pub fn covers_of(key: TileKey) -> BTreeSet<TileKey> {
    let ends = [-1, CELLS as i64];
    let corners = ends.into_iter().flat_map(|column| ends.map(|row| [column, row]));
    corners.filter_map(|corner| in_the_cover(key, corner)).map(|(tile, _)| tile).collect()
}

/// Cells across a tile.
pub const CELLS: usize = TILE_SIZE / 2;
const ROW: usize = CELLS / 8;
const BYTES: usize = ROW * CELLS;

/// A contact tile's cells, a bit each and set where it's dry: rows from the north, the westmost first.
#[derive(Clone, PartialEq, Eq)]
pub struct DryTile {
    bits: Box<[u8; BYTES]>,
}

impl std::fmt::Debug for DryTile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DryTile of {} dry cells", self.count())
    }
}

impl DryTile {
    /// Of the cells for which `dry(column, row)` says so.
    pub fn of(dry: impl Fn(usize, usize) -> bool) -> Self {
        let mut bits = Box::new([0; BYTES]);
        for row in 0..CELLS {
            for column in (0..CELLS).filter(|column| dry(*column, row)) {
                bits[row * ROW + column / 8] |= 0x80 >> (column % 8);
            }
        }
        Self { bits }
    }

    /// `key`'s, a contact tile, from the cover: dry where there's neither open water nor no data in the cell or
    /// in the eight round it, since the cover's banks can be a cell off. None if one of `covers_of` isn't there.
    pub fn from_cover(key: TileKey, covers: &HashMap<TileKey, LandCoverTile>) -> Option<Self> {
        if key.z != CONTACT_ZOOM || !covers_of(key).iter().all(|cover| covers.contains_key(cover)) {
            return None;
        }
        let dry = |column: i64, row: i64| {
            // Past the map's own edge there's nothing to doubt.
            in_the_cover(key, [column, row]).is_none_or(|(cover, [x, y])| {
                !matches!(covers[&cover].at(x, y), class::WATER | class::NO_DATA)
            })
        };
        Some(Self::of(|column, row| {
            let round = |cell: usize| cell as i64 - 1..=cell as i64 + 1;
            round(row).all(|row| round(column).all(|column| dry(column, row)))
        }))
    }

    pub fn dry(&self, column: usize, row: usize) -> bool {
        self.bits[row * ROW + column / 8] & (0x80 >> (column % 8)) != 0
    }

    pub fn count(&self) -> usize {
        self.bits.iter().map(|b| b.count_ones() as usize).sum()
    }

    /// What a surface's identity holds of it.
    pub(crate) fn digest(&self, digest: &mut Sha256) {
        digest.update(b"vectorfs-dry-ground-v1");
        digest.update(self.bits.as_slice());
    }

    /// Each row but the first as what it changes of the one north of it, deflated.
    fn pack(&self) -> Vec<u8> {
        let mut rows = self.bits.clone();
        for at in (ROW..BYTES).rev() {
            rows[at] ^= rows[at - ROW];
        }
        let mut out = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        out.write_all(rows.as_slice()).expect("a vector takes it all");
        out.finish().expect("a vector takes it all")
    }

    fn unpack(packed: &[u8]) -> Result<Self, WorldError> {
        let mut bits = Box::new([0; BYTES]);
        let mut from = flate2::read::DeflateDecoder::new(packed);
        from.read_exact(bits.as_mut_slice()).map_err(|_| BAD)?;
        if from.read(&mut [0]).map_err(|_| BAD)? != 0 {
            return Err(BAD);
        }
        for at in ROW..BYTES {
            bits[at] ^= bits[at - ROW];
        }
        Ok(Self { bits })
    }
}

/// The file: its tiles by their place, each packed by itself.
pub struct DryGround<'a> {
    /// Where each tile is, west to east and north to south, and where its bytes end.
    tiles: Vec<([u16; 2], usize)>,
    packed: &'a [u8],
}

/// The app's own, read on the first call, which is the first surface's making. A damaged file stops the app
/// there: most damage would be found only when a tile of it is unpacked, in flight, and some never.
pub fn dry_ground() -> &'static DryGround<'static> {
    static MAP: OnceLock<DryGround<'static>> = OnceLock::new();
    MAP.get_or_init(|| whole(FILE).expect("the file the app was built with"))
}

/// The app's own file, if every byte is the one that was made.
fn whole(file: &[u8]) -> Result<DryGround<'_>, WorldError> {
    if format!("{:x}", Sha256::digest(file)) != SHA256 {
        return Err(BAD);
    }
    DryGround::decode(file)
}

impl<'a> DryGround<'a> {
    /// The file of `tiles`, which are in order and each once.
    pub fn encode(tiles: &[(TileKey, DryTile)]) -> Vec<u8> {
        assert!(tiles.windows(2).all(|two| (two[0].0.x, two[0].0.y) < (two[1].0.x, two[1].0.y)));
        let mut out = MAGIC.to_vec();
        out.extend(u32::try_from(tiles.len()).expect("a small map").to_le_bytes());
        let packed: Vec<_> = tiles.iter().map(|(_, tile)| tile.pack()).collect();
        for ((key, _), packed) in tiles.iter().zip(&packed) {
            assert_eq!(key.z, CONTACT_ZOOM);
            for v in [key.x as usize, key.y as usize, packed.len()] {
                out.extend(u16::try_from(v).expect("a tile's place and size fit").to_le_bytes());
            }
        }
        out.extend(packed.concat());
        out
    }

    pub fn decode(file: &'a [u8]) -> Result<Self, WorldError> {
        let rest = file.strip_prefix(MAGIC).ok_or(BAD)?;
        let (count, rest) = rest.split_first_chunk::<4>().ok_or(BAD)?;
        let size = (u32::from_le_bytes(*count) as usize).checked_mul(6).ok_or(BAD)?;
        let (index, packed) = rest.split_at_checked(size).ok_or(BAD)?;
        let mut end = 0;
        let tiles: Vec<_> = index
            .as_chunks::<6>()
            .0
            .iter()
            .map(|b| {
                let [x, y, length] = [0, 2, 4].map(|at| u16::from_le_bytes([b[at], b[at + 1]]));
                end += usize::from(length);
                ([x, y], end)
            })
            .collect();
        if end != packed.len() || !tiles.is_sorted_by(|a, b| a.0 < b.0) {
            return Err(BAD);
        }
        Ok(Self { tiles, packed })
    }

    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    pub fn keys(&self) -> impl Iterator<Item = TileKey> + '_ {
        self.tiles.iter().map(|([x, y], _)| TileKey { z: CONTACT_ZOOM, x: (*x).into(), y: (*y).into() })
    }

    /// `key`'s cells, if the map has it.
    pub fn tile(&self, key: TileKey) -> Option<Result<DryTile, WorldError>> {
        let at = [u16::try_from(key.x).ok()?, u16::try_from(key.y).ok()?];
        let found = self.tiles.binary_search_by_key(&at, |(at, _)| *at).ok()?;
        let start = found.checked_sub(1).map_or(0, |before| self.tiles[before].1);
        (key.z == CONTACT_ZOOM).then(|| DryTile::unpack(&self.packed[start..self.tiles[found].1]))
    }
}

/// `key`'s cells in the app's own map, for a surface to keep beside the tile.
pub(crate) fn beside(key: TileKey) -> Option<Arc<DryTile>> {
    dry_ground().tile(key).map(|tile| Arc::new(tile.expect("the file the app was built with")))
}

/// The contact tile a place is in, and its cell there, column and row.
pub fn cell_at(lat: f64, lon: f64) -> (TileKey, [usize; 2]) {
    let across = f64::from(1_u32 << CONTACT_ZOOM) * CELLS as f64;
    let [x, y] = [mercator_u(lon), mercator_v(lat)].map(|v| (v * across).clamp(0.0, across - 1.0) as usize);
    let key = TileKey { z: CONTACT_ZOOM, x: (x / CELLS) as u32, y: (y / CELLS) as u32 };
    (key, [x % CELLS, y % CELLS])
}

#[cfg(test)]
mod gates;
#[cfg(test)]
mod tests;
