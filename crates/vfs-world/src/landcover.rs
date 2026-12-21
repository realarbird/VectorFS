//! Land cover from ESA WorldCover 2021 v200: what covers the ground, 10 m a pixel, worldwide, as
//! classes (tree cover, grassland, built-up, bare ground, snow, water and so on). It chooses the
//! near-ground detail the imagery lacks. The map is a cloud-optimised GeoTIFF for each 3 by 3
//! degree square on AWS open data: blocks of 1024 pixels, each Deflate-compressed, whose offsets
//! sit in the file's first few kilobytes, so a square is read a block at a time by byte range and
//! never whole (one is some 100 MB). Blocks are cached on disk as they came, and read from the
//! seed on a cache miss when there is one (m8-offline-seed.md).
//!
//! The terrain asks for land cover by Web Mercator tile at [`CLASS_ZOOM`], [`CLASS_SIZE`] pixels
//! across (some 14 m a pixel at Jackson Hole), each pixel the class at its centre.

use crate::error::WorldError;
use crate::seed::SeedLayer;
use crate::stream::cache::{CacheBudget, limit_in_mib};
use crate::stream::{Fetcher, agent};
use crate::tiles::{TileKey, inverse_mercator_v};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// WorldCover's terms (CC BY 4.0) ask for this wherever it is shown.
pub const ATTRIBUTION: &str = "Land cover: © ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium";
/// The zoom of the land-cover tiles the terrain asks for, and their pixels across.
pub const CLASS_ZOOM: u8 = 13;
pub const CLASS_SIZE: usize = 256;

/// WorldCover's classes, as its map stores them; 0 is no data (outside its coverage).
pub mod class {
    pub const NO_DATA: u8 = 0;
    pub const TREE: u8 = 10;
    pub const SHRUB: u8 = 20;
    pub const GRASS: u8 = 30;
    pub const CROP: u8 = 40;
    pub const BUILT: u8 = 50;
    pub const BARE: u8 = 60;
    pub const SNOW: u8 = 70;
    pub const WATER: u8 = 80;
    pub const WETLAND: u8 = 90;
    pub const MANGROVE: u8 = 95;
    pub const MOSS: u8 = 100;
}

pub const URL: &str = "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_{grid}_Map.tif";
/// The first read of a square's file, which holds its layout; read again longer if it doesn't.
const HEADER_BYTES: usize = 64 * 1024;
const MAX_HEADER_BYTES: usize = 1024 * 1024;
const MAX_BLOCK_BYTES: u64 = 4 * 1024 * 1024;
/// The most pixels across a square's map that is accepted.
const MAX_SIDE: u32 = 1 << 18;

/// One land-cover tile: [`CLASS_SIZE`] squared classes, rows from the north.
#[derive(Debug, Clone)]
pub struct LandCoverTile {
    pub key: TileKey,
    pub classes: Box<[u8]>,
}

impl LandCoverTile {
    /// The class of the pixel at `(column, row)`.
    pub fn at(&self, column: usize, row: usize) -> u8 {
        self.classes[row * CLASS_SIZE + column]
    }
}

/// One of WorldCover's 3 by 3 degree squares, by its south-west corner in whole degrees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Square {
    pub south: i32,
    pub west: i32,
}

impl Square {
    /// The square holding a point, in degrees.
    pub fn at(lat: f64, lon: f64) -> Self {
        Self { south: (lat / 3.0).floor() as i32 * 3, west: (lon / 3.0).floor() as i32 * 3 }
    }

    /// Its name in WorldCover's file names, such as N42W111.
    pub fn name(self) -> String {
        format!(
            "{}{:02}{}{:03}",
            if self.south < 0 { 'S' } else { 'N' },
            self.south.abs(),
            if self.west < 0 { 'W' } else { 'E' },
            self.west.abs()
        )
    }
}

/// A square's map as its header lays it out: the full-resolution image only.
#[derive(Debug, Clone, PartialEq)]
pub struct Cog {
    pub width: u32,
    pub height: u32,
    pub block_width: u32,
    pub block_height: u32,
    /// Each block's byte offset and length in the file, rows of blocks from the north.
    pub offsets: Vec<u64>,
    pub lengths: Vec<u64>,
    /// The north-west corner, degrees, and a pixel's size, degrees.
    pub west: f64,
    pub north: f64,
    pub pixel: (f64, f64),
}

/// What reading a header found: the layout, or that the file's first so many bytes are needed.
#[derive(Debug, PartialEq)]
pub enum Header {
    Cog(Cog),
    Short(usize),
}

impl Cog {
    /// Reads the layout from a file's first bytes: a little-endian classic TIFF whose first image
    /// is tiled, 8-bit, one sample, Deflate without a predictor, georeferenced by a tie point and
    /// pixel scale, as WorldCover's maps are. Anything else is refused.
    pub fn parse(bytes: &[u8]) -> Result<Header, WorldError> {
        let bad = |what| WorldError::Tile(what);
        if bytes.len() < 8 || &bytes[..4] != b"II*\0" {
            return Err(bad("land cover: not a little-endian TIFF"));
        }
        // Every offset and count comes off the network, so all arithmetic on them is checked.
        let add = |a: usize, b: usize| a.checked_add(b).ok_or(bad("land cover: offsets overflow"));
        let u16_at = |at: usize| bytes.get(at..at.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]));
        let u32_at = |at: usize| {
            bytes.get(at..at.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let u64_at = |at: usize| {
            bytes.get(at..at.checked_add(8)?).map(|b| u64::from_le_bytes(b.try_into().expect("eight bytes")))
        };
        let ifd = u32_at(4).ok_or(bad("land cover: header"))? as usize;
        let Some(count) = u16_at(ifd) else { return Ok(Header::Short(add(ifd, 2)?)) };
        let end = add(add(ifd, 2)?, usize::from(count) * 12 + 4)?;
        if bytes.len() < end {
            return Ok(Header::Short(end));
        }
        // Each field's values: inline in its entry when they fit in four bytes, else at an offset.
        let mut fields: HashMap<u16, (u16, usize, usize)> = HashMap::new();
        let mut needed = end;
        for i in 0..usize::from(count) {
            let at = ifd + 2 + i * 12;
            let (tag, kind, n) =
                (u16_at(at).unwrap(), u16_at(at + 2).unwrap(), u32_at(at + 4).unwrap() as usize);
            let size = match kind {
                1 | 2 | 6 | 7 => 1,
                3 | 8 => 2,
                4 | 9 | 11 => 4,
                5 | 10 | 12 | 16 => 8,
                _ => return Err(bad("land cover: field type")),
            };
            let total = n.checked_mul(size).ok_or(bad("land cover: field size"))?;
            let place = if total <= 4 { at + 8 } else { u32_at(at + 8).unwrap() as usize };
            needed = needed.max(add(place, total)?);
            fields.insert(tag, (kind, n, place));
        }
        if bytes.len() < needed {
            return Ok(Header::Short(needed));
        }
        // Integer fields as integers (SHORT, LONG or LONG8), the georeference as DOUBLEs: nothing
        // else is taken for either, so no integer goes through a float.
        let integers = |tag: u16| -> Result<Vec<u64>, WorldError> {
            let &(kind, n, place) = fields.get(&tag).ok_or(bad("land cover: missing field"))?;
            (0..n)
                .map(|i| match kind {
                    3 => u16_at(place + 2 * i).map(u64::from),
                    4 => u32_at(place + 4 * i).map(u64::from),
                    16 => u64_at(place + 8 * i),
                    _ => None,
                })
                .collect::<Option<_>>()
                .ok_or(bad("land cover: field type"))
        };
        let doubles = |tag: u16| -> Result<Vec<f64>, WorldError> {
            let &(kind, n, place) = fields.get(&tag).ok_or(bad("land cover: missing field"))?;
            if kind != 12 {
                return Err(bad("land cover: field type"));
            }
            (0..n)
                .map(|i| u64_at(place + 8 * i).map(f64::from_bits))
                .collect::<Option<_>>()
                .ok_or(bad("land cover: field type"))
        };
        let one = |tag: u16| -> Result<u64, WorldError> {
            integers(tag)?.first().copied().ok_or(bad("land cover: empty field"))
        };
        // Bits, compression (Deflate), samples, predictor (none if absent).
        if one(258)? != 8 || one(259)? != 8 || one(277)? != 1 || fields.contains_key(&317) && one(317)? != 1 {
            return Err(bad("land cover: not 8-bit Deflate"));
        }
        // WorldCover's squares are 36 000 pixels across; far larger is not a map but a bad header.
        let side = |tag: u16, most: u32| -> Result<u32, WorldError> {
            u32::try_from(one(tag)?)
                .ok()
                .filter(|v| (1..=most).contains(v))
                .ok_or(bad("land cover: image size"))
        };
        let (width, height) = (side(256, MAX_SIDE)?, side(257, MAX_SIDE)?);
        let (block_width, block_height) = (side(322, 4096)?, side(323, 4096)?);
        let blocks =
            (u64::from(width.div_ceil(block_width)) * u64::from(height.div_ceil(block_height))) as usize;
        let (offsets, lengths) = (integers(324)?, integers(325)?);
        if offsets.len() != blocks || lengths.len() != blocks {
            return Err(bad("land cover: block table"));
        }
        let scale = doubles(33550)?;
        let tie = doubles(33922)?;
        let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
        if scale.len() < 2
            || tie.len() < 6
            || !finite(&scale[..2])
            || !finite(&tie[..6])
            || tie[0] != 0.0
            || tie[1] != 0.0
            || !(scale[0] > 0.0 && scale[1] > 0.0)
        {
            return Err(bad("land cover: georeference"));
        }
        Ok(Header::Cog(Cog {
            width,
            height,
            block_width,
            block_height,
            offsets,
            lengths,
            west: tie[3],
            north: tie[4],
            pixel: (scale[0], scale[1]),
        }))
    }

    /// The block holding a point, degrees, and the pixel's place in it; `None` outside the image.
    pub fn locate(&self, lat: f64, lon: f64) -> Option<(usize, usize)> {
        let x = ((lon - self.west) / self.pixel.0).floor();
        let y = ((self.north - lat) / self.pixel.1).floor();
        if !(0.0..f64::from(self.width)).contains(&x) || !(0.0..f64::from(self.height)).contains(&y) {
            return None;
        }
        let (x, y) = (x as usize, y as usize);
        let (block_width, block_height) = (self.block_width as usize, self.block_height as usize);
        let across = (self.width as usize).div_ceil(block_width);
        let block = y / block_height * across + x / block_width;
        let within = (y % block_height) * block_width + x % block_width;
        Some((block, within))
    }

    /// A block's classes from its compressed bytes.
    pub fn decode(&self, compressed: &[u8]) -> Result<Vec<u8>, WorldError> {
        let size = (self.block_width * self.block_height) as usize;
        let mut out = Vec::with_capacity(size);
        flate2::read::ZlibDecoder::new(compressed)
            .take(size as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|_| WorldError::Tile("land cover: block does not inflate"))?;
        if out.len() != size {
            return Err(WorldError::Tile("land cover: block size"));
        }
        Ok(out)
    }
}

/// The land cover's folder under the cache root, and under the seed's.
pub const CACHE_DIR: &str = "worldcover/v200";
/// Where a square's layout and blocks come from: the network and a disk cache, or a test's.
pub trait Blocks: Send + Sync {
    /// The square's layout, `None` where WorldCover has no map (open sea).
    fn cog(&self, square: Square) -> Result<Option<Arc<Cog>>, WorldError>;
    /// A block's compressed bytes.
    fn block(&self, square: Square, cog: &Cog, block: usize) -> Result<Vec<u8>, WorldError>;
    /// Drops a block that would not decode, wherever it was kept, so the next try fetches it again.
    fn forget(&self, _square: Square, _block: usize) {}
}

/// The land-cover tile `key` (at [`CLASS_ZOOM`]), each pixel the class at its centre.
pub fn build_tile(key: TileKey, source: &dyn Blocks) -> Result<LandCoverTile, WorldError> {
    if key.z != CLASS_ZOOM {
        return Err(WorldError::Tile("land cover: tile zoom"));
    }
    let n = f64::from(1_u32 << key.z);
    let mut classes = vec![class::NO_DATA; CLASS_SIZE * CLASS_SIZE].into_boxed_slice();
    let mut cogs: HashMap<Square, Option<Arc<Cog>>> = HashMap::new();
    let mut blocks: HashMap<(Square, usize), Vec<u8>> = HashMap::new();
    for row in 0..CLASS_SIZE {
        let v = (f64::from(key.y) + (row as f64 + 0.5) / CLASS_SIZE as f64) / n;
        let lat = inverse_mercator_v(v).to_degrees();
        for column in 0..CLASS_SIZE {
            let u = (f64::from(key.x) + (column as f64 + 0.5) / CLASS_SIZE as f64) / n;
            let lon = u * 360.0 - 180.0;
            let square = Square::at(lat, lon);
            let cog = match cogs.get(&square) {
                Some(cog) => cog.clone(),
                None => {
                    let cog = source.cog(square)?;
                    cogs.insert(square, cog.clone());
                    cog
                }
            };
            let Some(cog) = cog else { continue };
            let Some((block, within)) = cog.locate(lat, lon) else { continue };
            let decoded = match blocks.entry((square, block)) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let decoded = cog.decode(&source.block(square, &cog, block)?).inspect_err(|_| {
                        source.forget(square, block);
                    })?;
                    e.insert(decoded)
                }
            };
            classes[row * CLASS_SIZE + column] = decoded[within];
        }
    }
    Ok(LandCoverTile { key, classes })
}

/// The land cover cache's size by default, 512 MiB: about six whole squares (m8-cache-bounds.md).
const DEFAULT_CACHE_BYTES: u64 = 512 << 20;

/// How `length` bytes from `start` of a square's file are had: over HTTPS, or a test's stand-in.
/// `None` where WorldCover has no file for the square.
type Transport = dyn Fn(Square, u64, u64) -> Result<Option<Vec<u8>>, WorldError> + Send + Sync;

/// WorldCover over HTTPS by byte range, each square's header and blocks kept under
/// `cache_root/worldcover/v200/<square>/` as they came (a square with no map as an empty
/// `absent` file), so a region is fetched once. The folder is held to a size, oldest written
/// first, as Terrarium's is: `VFS_WORLDCOVER_CACHE_MB`, or 512 MiB. A seed, when given, is read
/// on a cache miss before the network, and never written.
pub struct WorldCover {
    transport: Box<Transport>,
    cache: Option<PathBuf>,
    budget: Option<Arc<CacheBudget>>,
    seed: Option<SeedLayer>,
    cogs: Mutex<HashMap<Square, Option<Arc<Cog>>>>,
}

impl WorldCover {
    pub fn new(cache_root: Option<PathBuf>) -> Self {
        let limit =
            limit_in_mib(std::env::var("VFS_WORLDCOVER_CACHE_MB").ok().as_deref(), DEFAULT_CACHE_BYTES);
        Self::with_limit(cache_root, limit)
    }

    /// With the seed under `seed_root` (its `worldcover/v200` folder) read on a cache miss, before
    /// the network (m8-offline-seed.md).
    pub fn with_seed(mut self, seed_root: Option<PathBuf>) -> Self {
        self.seed = seed_root.map(|root| SeedLayer::new(root.join(CACHE_DIR), "land cover"));
        self
    }

    /// With the cache held to `limit` bytes.
    fn with_limit(cache_root: Option<PathBuf>, limit: u64) -> Self {
        let agent = agent();
        Self::with_transport(
            cache_root,
            limit,
            Box::new(move |square, start, length| https_range(&agent, square, start, length)),
        )
    }

    fn with_transport(cache_root: Option<PathBuf>, limit: u64, transport: Box<Transport>) -> Self {
        let cache = cache_root.map(|r| r.join(CACHE_DIR));
        let budget = cache.as_ref().map(|c| CacheBudget::for_root(c.clone(), limit, "WorldCover"));
        Self { transport, cache, budget, seed: None, cogs: Mutex::default() }
    }

    fn range(&self, square: Square, start: u64, length: u64) -> Result<Option<Vec<u8>>, WorldError> {
        if length == 0 || start.checked_add(length).is_none() {
            return Err(WorldError::Tile("land cover: block range"));
        }
        let Some(bytes) = (self.transport)(square, start, length)? else { return Ok(None) };
        // A server that ignored the range sends the whole file, which the limit refuses.
        if bytes.len() as u64 != length {
            return Err(WorldError::Fetch("land cover: short range".into()));
        }
        Ok(Some(bytes))
    }

    fn cached(&self, square: Square, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.cache.as_ref()?.join(square.name()).join(name)).ok()
    }

    /// A file from the seed, and its path under the seed for `hit` and `damaged`.
    fn seeded(&self, square: Square, name: &str) -> Option<(&SeedLayer, PathBuf, Vec<u8>)> {
        let seed = self.seed.as_ref()?;
        let relative = Path::new(&square.name()).join(name);
        let bytes = seed.read(&relative)?;
        Some((seed, relative, bytes))
    }

    fn keep(&self, square: Square, name: &str, bytes: &[u8]) {
        let Some(cache) = &self.cache else { return };
        let path = cache.join(square.name()).join(name);
        if let Some(folder) = path.parent()
            && std::fs::create_dir_all(folder).is_ok()
        {
            // Write then rename, so a reader never sees half of it; each write under its own name,
            // as two workers can fetch one square's header or block at once.
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let partial = path.with_extension(format!(
                "{}-{}.partial",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            if std::fs::write(&partial, bytes).is_ok() {
                if std::fs::rename(&partial, &path).is_ok() {
                    if let Some(budget) = &self.budget {
                        budget.written(bytes.len() as u64);
                    }
                } else {
                    let _ = std::fs::remove_file(&partial);
                }
            }
        }
    }

    /// Drops a cached file found damaged, so the next try fetches it again.
    fn forget_file(&self, square: Square, name: &str) {
        if let Some(cache) = &self.cache {
            let _ = std::fs::remove_file(cache.join(square.name()).join(name));
        }
    }

    fn read_cog(&self, square: Square) -> Result<Option<Cog>, WorldError> {
        if self.cached(square, "absent").is_some() {
            return Ok(None);
        }
        // A cached header is used as it is, or dropped if it doesn't read whole.
        if let Some(header) = self.cached(square, "header") {
            match Cog::parse(&header) {
                Ok(Header::Cog(cog)) => return Ok(Some(cog)),
                _ => self.forget_file(square, "header"),
            }
        }
        // Then the seed's, the same way; one that doesn't read whole is passed over.
        if let Some((seed, relative, _)) = self.seeded(square, "absent") {
            seed.hit(&relative);
            return Ok(None);
        }
        if let Some((seed, relative, header)) = self.seeded(square, "header") {
            match Cog::parse(&header) {
                Ok(Header::Cog(cog)) => {
                    seed.hit(&relative);
                    return Ok(Some(cog));
                }
                Ok(Header::Short(_)) => {
                    seed.damaged(&relative, "land cover: header cut short");
                }
                Err(e) => {
                    seed.damaged(&relative, e);
                }
            }
        }
        match self.network_header(square)? {
            Some((header, cog)) => {
                self.keep(square, "header", &header);
                Ok(Some(cog))
            }
            None => {
                self.keep(square, "absent", &[]);
                Ok(None)
            }
        }
    }

    /// A square's header over the network, as the cache keeps it, and its layout: its first
    /// [`HEADER_BYTES`], read again longer if they don't hold the layout. `None` where WorldCover
    /// has no map for the square. For the seed's builder as well as the reader.
    pub fn network_header(&self, square: Square) -> Result<Option<(Vec<u8>, Cog)>, WorldError> {
        let Some(mut header) = self.range(square, 0, HEADER_BYTES as u64)? else { return Ok(None) };
        loop {
            match Cog::parse(&header)? {
                Header::Cog(cog) => return Ok(Some((header, cog))),
                Header::Short(needed) if needed <= MAX_HEADER_BYTES && needed > header.len() => {
                    header = self
                        .range(square, 0, needed as u64)?
                        .ok_or(WorldError::Fetch("land cover: header went missing".into()))?;
                }
                Header::Short(_) => return Err(WorldError::Tile("land cover: header too long")),
            }
        }
    }

    /// A block's compressed bytes over the network, as the cache keeps them. For the seed's
    /// builder as well as the reader.
    pub fn network_block(&self, square: Square, cog: &Cog, block: usize) -> Result<Vec<u8>, WorldError> {
        let (start, length) = block_range(cog, block)?;
        self.range(square, start, length)?.ok_or(WorldError::Fetch("land cover: block went missing".into()))
    }
}

/// A block's byte offset and length in its square's file, refused if implausible.
pub fn block_range(cog: &Cog, block: usize) -> Result<(u64, u64), WorldError> {
    let (start, length) =
        (*cog.offsets.get(block).ok_or(WorldError::Tile("land cover: no such block"))?, cog.lengths[block]);
    if length == 0 || length > MAX_BLOCK_BYTES {
        return Err(WorldError::Tile("land cover: block length"));
    }
    Ok((start, length))
}

impl Blocks for WorldCover {
    fn cog(&self, square: Square) -> Result<Option<Arc<Cog>>, WorldError> {
        if let Some(cog) = self.cogs.lock().unwrap_or_else(|p| p.into_inner()).get(&square) {
            return Ok(cog.clone());
        }
        let cog = self.read_cog(square)?.map(Arc::new);
        self.cogs.lock().unwrap_or_else(|p| p.into_inner()).insert(square, cog.clone());
        Ok(cog)
    }

    fn block(&self, square: Square, cog: &Cog, block: usize) -> Result<Vec<u8>, WorldError> {
        let name = format!("blocks/{block}");
        if let Some(bytes) = self.cached(square, &name) {
            return Ok(bytes);
        }
        // A seed block is checked before it's used: one that doesn't inflate is passed over to the
        // network, as `forget` never touches the seed.
        if let Some((seed, relative, bytes)) = self.seeded(square, &name) {
            match cog.decode(&bytes) {
                Ok(_) => {
                    seed.hit(&relative);
                    return Ok(bytes);
                }
                Err(e) => {
                    seed.damaged(&relative, e);
                }
            }
        }
        let bytes = self.network_block(square, cog, block)?;
        self.keep(square, &name, &bytes);
        Ok(bytes)
    }

    /// Drops the cache's copy only: the seed is never written.
    fn forget(&self, square: Square, block: usize) {
        self.forget_file(square, &format!("blocks/{block}"));
    }
}

/// `length` bytes from `start` of a square's file over HTTPS, `None` if it has none.
fn https_range(
    agent: &ureq::Agent,
    square: Square,
    start: u64,
    length: u64,
) -> Result<Option<Vec<u8>>, WorldError> {
    let url = URL.replace("{grid}", &square.name());
    let last = start
        .checked_add(length)
        .and_then(|end| end.checked_sub(1))
        .filter(|_| length > 0)
        .ok_or(WorldError::Tile("land cover: block range"))?;
    let range = format!("bytes={start}-{last}");
    let mut response = match agent.get(&url).header("Range", &range).call() {
        Ok(response) => response,
        // No map for the square: open sea, which WorldCover leaves out (S3 answers 404 for
        // it, the bucket being listable). Any other refusal, a 403 from a proxy included, is a
        // failure to retry, never remembered as absent.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(WorldError::Fetch(e.to_string())),
    };
    response
        .body_mut()
        .with_config()
        .limit(length + 1)
        .read_to_vec()
        .map(Some)
        .map_err(|e| WorldError::Fetch(e.to_string()))
}

/// Land-cover tiles fetched and built on `workers` threads, from WorldCover over HTTPS, cached
/// under `cache_root` when there is one, and read from the seed under `seed_root` on a cache miss.
pub fn fetcher(
    cache_root: Option<PathBuf>,
    seed_root: Option<PathBuf>,
    workers: usize,
) -> Fetcher<LandCoverTile> {
    let source = Arc::new(WorldCover::new(cache_root).with_seed(seed_root));
    Fetcher::with_loader(workers, move |key| build_tile(key, &*source))
}

#[cfg(test)]
mod tests;
