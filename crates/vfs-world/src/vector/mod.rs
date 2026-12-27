//! Bounded CPU scenery. Vector arrivals never publish a physics surface or alter DEM data.
mod cache;
mod client;
mod decode;
mod route;
mod wire;
mod worker;
use crate::tiles::TileKey;
pub(crate) use cache::{CACHE_DIR, clear as clear_cache};
pub use cache::{CacheLimits, LocalPack, hour_spent};
pub use decode::decode_tile;
pub use route::RouteWindow;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
pub use worker::{TileOrigin, VectorArrival, VectorConfig, VectorStatus, VectorStream};
pub const VECTOR_ZOOM: u8 = 14;
/// The open sea's zoom, round a region's z14 tiles (`VectorRegion::around_with_far_sea`,
/// docs/design/far-ocean.md). Only these tiles' water is decoded.
pub const FAR_SEA_ZOOM: u8 = 10;
pub const MAX_PBF_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_INPUT_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_METADATA_BYTES: u64 = 64 * 1024;
pub const MAX_COORDINATES: usize = 524_288;
pub const MAX_RESIDENT_TILES: usize = 128;
pub const MAX_RESIDENT_BYTES: usize = 64 * 1024 * 1024;
pub const ATTRIBUTION: &str = "© OpenStreetMap contributors; OpenMapTiles; tiles by OpenFreeMap";
#[derive(Debug, thiserror::Error)]
pub enum VectorError {
    #[error("invalid vector data: {0}")]
    Invalid(&'static str),
    #[error("vector resource limit: {0}")]
    Limit(&'static str),
    #[error("vector IO: {0}")]
    Io(#[from] std::io::Error),
    #[error("vector JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("vector protobuf: {0}")]
    Protobuf(#[from] prost::DecodeError),
    #[error("vector HTTP: {0}")]
    Http(String),
    /// A request that failed before any byte of a response arrived, so nothing was downloaded
    /// (docs/design/m8-region-budget.md). It reads as `Http` does.
    #[error("vector HTTP: {0}")]
    Unreached(String),
    /// A region of more than 3,000 tiles. Downloads are counted by the hour, across regions
    /// (buildings-along-the-route.md), not by region.
    #[error("region download budget exceeded")]
    RegionBudgetExceeded,
    #[error("source generation changed")]
    SourceGenerationChanged,
    #[error("vector request deferred until {0} milliseconds UTC")]
    Deferred(u64),
    #[error("vector service asks for a retry after {0} milliseconds UTC")]
    RetryAfter(u64),
    #[error("vector stream shut down")]
    Shutdown,
}
pub type Result<T> = std::result::Result<T, VectorError>;
pub(crate) fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub(crate) fn valid_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
pub(crate) fn key14(key: TileKey) -> Result<TileKey> {
    TileKey::new(key.z, key.x, key.y).map_err(|_| VectorError::Invalid("XYZ"))?;
    if key.z < VECTOR_ZOOM {
        return Err(VectorError::Invalid("vector zoom below 14"));
    }
    Ok(crate::stream::ancestor(key, VECTOR_ZOOM))
}
/// The tile a key's scenery comes from: a far-sea tile as it is, any other its z14 ancestor.
pub(crate) fn vector_key(key: TileKey) -> Result<TileKey> {
    if key.z == FAR_SEA_ZOOM {
        return TileKey::new(key.z, key.x, key.y).map_err(|_| VectorError::Invalid("XYZ"));
    }
    key14(key)
}
/// A tile path's zoom directory, and whether `x` and `y` are inside that zoom's world.
pub(crate) fn path_zoom(z: &str, x: u32, y: u32) -> bool {
    let z = match z {
        "14" => VECTOR_ZOOM,
        "10" => FAR_SEA_ZOOM,
        _ => return false,
    };
    x < 1 << z && y < 1 << z
}
/// The (2 `half` + 1) by (2 `half` + 1) tiles round `center` at its zoom. X wraps at the
/// dateline; out-of-world Y rows are omitted.
fn square(center: TileKey, half: i64) -> Vec<TileKey> {
    let n = 1_i64 << center.z;
    let mut keys = Vec::new();
    for dy in -half..=half {
        let y = i64::from(center.y) + dy;
        if !(0..n).contains(&y) {
            continue;
        }
        for dx in -half..=half {
            keys.push(TileKey {
                z: center.z,
                x: (i64::from(center.x) + dx).rem_euclid(n) as u32,
                y: y as u32,
            });
        }
    }
    keys
}
/// The tiles a stream may load, at most 3,000. What they cost to download is counted by the hour
/// across every region, in the cache's request journal (buildings-along-the-route.md); the
/// fingerprint names the region.
#[derive(Clone, Debug)]
pub struct VectorRegion {
    pub(crate) id: String,
    pub(crate) keys: BTreeSet<TileKey>,
}
impl VectorRegion {
    pub fn new(keys: impl IntoIterator<Item = TileKey>) -> Result<Self> {
        let mut set = BTreeSet::new();
        for key in keys {
            set.insert(vector_key(key)?);
            if set.len() > 3000 {
                return Err(VectorError::RegionBudgetExceeded);
            }
        }
        if set.is_empty() {
            return Err(VectorError::Invalid("empty region"));
        }
        Ok(Self { id: hash(&serde_json::to_vec(&set)?), keys: set })
    }
    /// A 9 by 9 footprint. X wraps at the dateline; out-of-world Y rows are omitted.
    pub fn around(center: TileKey) -> Result<Self> {
        Self::new(square(key14(center)?, 4))
    }
    /// `around`'s 9 by 9 tiles and the 3 by 3 far-sea tiles round them, some 90 km across at
    /// Boston, for the open sea past the 9 by 9 (docs/design/far-ocean.md). Ninety tiles, one
    /// download.
    pub fn around_with_far_sea(center: TileKey) -> Result<Self> {
        Self::with_far_sea(center, 4)
    }
    /// The region en route (buildings-along-the-route.md): the 7 by 7 z14 tiles round `center`,
    /// about 12 km across at Jackson Hole, and the 3 by 3 far-sea tiles round its z10 ancestor.
    /// Fifty-eight tiles away from the poles.
    pub fn route(center: TileKey) -> Result<Self> {
        Self::with_far_sea(center, 3)
    }
    /// The (2 `half` + 1) square of z14 tiles round `center` and the 3 by 3 far-sea tiles round its
    /// z10 ancestor, which hold the square for `half` up to 7.
    fn with_far_sea(center: TileKey, half: i64) -> Result<Self> {
        let center = key14(center)?;
        let middle = crate::stream::ancestor(center, FAR_SEA_ZOOM);
        let mut keys = square(center, half);
        keys.extend(square(middle, 1));
        Self::new(keys)
    }
    pub fn keys(&self) -> &BTreeSet<TileKey> {
        &self.keys
    }
    pub fn fingerprint(&self) -> &str {
        &self.id
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
/// Rings omit the duplicate closing vertex; the last-to-first edge is implicit.
#[derive(Debug)]
pub struct Polygon {
    pub exterior: Vec<Point>,
    pub holes: Vec<Vec<Point>>,
}
#[derive(Debug)]
pub enum Geometry {
    Points(Vec<Point>),
    Lines(Vec<Vec<Point>>),
    Polygons(Vec<Polygon>),
}
#[derive(Debug)]
pub struct VectorFeature<A> {
    pub id: Option<u64>,
    pub ordinal: u32,
    pub extent: u32,
    pub geometry: Geometry,
    pub attributes: A,
}
#[derive(Debug, Default)]
pub struct Building {
    pub render_height: Option<f64>,
    pub render_min_height: Option<f64>,
    pub hide_3d: Option<bool>,
    pub colour: Option<String>,
}
#[derive(Debug, Default)]
pub struct Water {
    pub class: Option<String>,
    pub intermittent: Option<bool>,
    pub brunnel: Option<String>,
}
impl VectorFeature<Water> {
    /// Whether it's water one sees: not a tunnel's, nor there only part of the year.
    pub fn seen(&self) -> bool {
        self.extent > 0
            && self.extent <= 1 << 20
            && self.attributes.intermittent != Some(true)
            && self.attributes.brunnel.as_deref() != Some("tunnel")
    }
}
#[derive(Debug, Default)]
pub struct Landuse {
    pub class: Option<String>,
}
/// Natural cover: OpenMapTiles' `class` (wood, grass, wetland, sand, rock, ice, farmland) and the
/// OSM tag it came from, `subclass` (wood, forest, scrub, park, ...). Polygons only.
#[derive(Debug, Default)]
pub struct Landcover {
    pub class: Option<String>,
    pub subclass: Option<String>,
}
#[derive(Debug, Default)]
pub struct Aeroway {
    pub class: Option<String>,
    pub reference: Option<String>,
}
/// A road, path, railway or ferry line: OpenMapTiles' `class` (motorway, trunk, primary,
/// secondary, tertiary, minor, service, track, path, rail and others), `brunnel` (bridge, tunnel
/// or ford), `subclass` (for a path footway, cycleway, path, steps, pedestrian and others; for
/// rail and transit their kind), for a service road, `service` (driveway, parking_aisle, alley
/// and others), `oneway` (1 one way along the line, -1 against it, 0 both ways) and `surface`
/// (paved or unpaved).
#[derive(Debug, Default)]
pub struct Transportation {
    pub class: Option<String>,
    pub subclass: Option<String>,
    pub brunnel: Option<String>,
    pub service: Option<String>,
    pub oneway: i8,
    pub surface: Option<String>,
}
#[derive(Debug)]
pub struct VectorTile {
    pub key: TileKey,
    pub generation: String,
    pub content_hash: String,
    pub buildings: Vec<VectorFeature<Building>>,
    pub water: Vec<VectorFeature<Water>>,
    pub landuse: Vec<VectorFeature<Landuse>>,
    pub landcover: Vec<VectorFeature<Landcover>>,
    pub aeroways: Vec<VectorFeature<Aeroway>>,
    /// Lines only: the layer's areas are in `piers`, or not kept.
    pub transportation: Vec<VectorFeature<Transportation>>,
    /// The transportation layer's areas of class `pier`: piers and wharves built out over the
    /// water, which the water's polygons don't leave out.
    pub piers: Vec<VectorFeature<Transportation>>,
    /// Features skipped for unknown types, zero-area rings, or a layer geometry mismatch.
    pub dropped_features: usize,
    /// Owned payload including vector capacities and strings; excludes allocator metadata,
    /// temporary decode storage, Arc overhead and consumer-pinned previous tiles.
    pub decoded_bytes: usize,
    /// None for local packs/explicit offline reads; otherwise HTTP memory-cache reuse deadline.
    pub(crate) reusable_until: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Generation {
    pub template: String,
    pub fingerprint: String,
}
impl Generation {
    pub fn parse(body: &[u8]) -> Result<Self> {
        if body.len() as u64 > MAX_METADATA_BYTES {
            return Err(VectorError::Limit("TileJSON"));
        }
        #[derive(Deserialize)]
        struct Metadata {
            tiles: Vec<String>,
            maxzoom: u8,
        }
        let m: Metadata = serde_json::from_slice(body)?;
        if m.tiles.len() != 1 || m.maxzoom != VECTOR_ZOOM {
            return Err(VectorError::Invalid("TileJSON template/zoom"));
        }
        Self::from_template(m.tiles.into_iter().next().unwrap())
    }
    pub fn from_template(template: String) -> Result<Self> {
        let version = template
            .strip_prefix("https://tiles.openfreemap.org/planet/")
            .and_then(|s| s.strip_suffix("/{z}/{x}/{y}.pbf"))
            .ok_or(VectorError::Invalid("unapproved tile template"))?;
        if version.len() > 64
            || version.is_empty()
            || version == "latest"
            || !version.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(VectorError::Invalid("dataset generation"));
        }
        Ok(Self {
            fingerprint: hash(format!("https://tiles.openfreemap.org/planet/latest\n{template}").as_bytes()),
            template,
        })
    }
    pub fn metadata_url(&self) -> &str {
        self.template.strip_suffix("/{z}/{x}/{y}.pbf").unwrap()
    }
    pub fn tile_url(&self, k: TileKey) -> String {
        self.template
            .replace("{z}", &k.z.to_string())
            .replace("{x}", &k.x.to_string())
            .replace("{y}", &k.y.to_string())
    }
}

#[cfg(test)]
mod testing;
