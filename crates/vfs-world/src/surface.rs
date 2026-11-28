//! Immutable surface shared by terrain geometry and aircraft contact.
//! Resolver lookups never queue work, decode tiles or change query history.
use crate::{
    airports::{Runway, metres_per_radian},
    error::WorldError,
    geoid::Geoid,
    pavement::Pavement,
    tiles::*,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, RwLock},
};
use vfs_core::{
    fdlibm::oracle as math,
    math::{clamp, hypot, max, min, smoothstep, unit},
    types::*,
};
const OVERRUN: f64 = 45.0;
const SHOULDER: f64 = 10.0;
const PATCH_BLEND: f64 = 120.0;
#[derive(Debug, Clone)]
struct RunwayPatch {
    hash: String,
    lat: f64,
    lon: f64,
    metres_lat: f64,
    metres_lon: f64,
    along_east: f64,
    along_north: f64,
    length: f64,
    half_width: f64,
    h0: f64,
    h1: f64,
    min_lat: f64,
    max_lat: f64,
    min_lon: f64,
    max_lon: f64,
}
#[derive(Debug, Clone)]
pub struct HeldSurface {
    pub height_msl: f64,
    pub tile_key: String,
}
#[derive(Debug, Clone)]
pub struct SurfaceSnapshot {
    pub revision: u64,
    geoid: Arc<Geoid>,
    tiles: BTreeMap<TileKey, Arc<TerrainTile>>,
    patches: Vec<RunwayPatch>,
    patch_hash: String,
    pavement: Option<Arc<Pavement>>,
    fallback: Option<HeldSurface>,
}
struct Resolved<'a> {
    height: f64,
    tile: Option<&'a TerrainTile>,
    weight: f64,
    surface: Option<TerrainSurface>,
    dem: f64,
}
fn fnv1a(s: &str) -> String {
    let mut h = 2166136261_u32;
    for ch in s.encode_utf16() {
        h ^= u32::from(ch);
        h = h.wrapping_mul(16777619);
    }
    format!("{h:08x}")
}
fn js_number(value: f64) -> Result<String, WorldError> {
    if value == 0.0 {
        return Ok("0".to_owned());
    }
    let mut s = serde_json::to_string(&value)?;
    if s.ends_with(".0") {
        s.truncate(s.len() - 2);
    }
    Ok(s)
}
impl SurfaceSnapshot {
    pub fn new(geoid: Arc<Geoid>) -> Self {
        Self {
            revision: 0,
            geoid,
            tiles: BTreeMap::new(),
            patches: Vec::new(),
            patch_hash: String::new(),
            pavement: None,
            fallback: None,
        }
    }
    pub fn tiles(&self) -> &BTreeMap<TileKey, Arc<TerrainTile>> {
        &self.tiles
    }
    /// Identity of the immutable geoid used by visual meshes to invalidate their placement.
    pub fn geoid_hash(&self) -> &str {
        self.geoid.content_hash()
    }
    pub fn patch_hash(&self) -> &str {
        &self.patch_hash
    }
    /// Set the explicit last resolved surface used only for unavailable-data presentation.
    /// It is fixed for this publication, rather than modified by sample query order.
    pub fn set_fallback(&mut self, fallback: Option<HeldSurface>) -> Result<(), WorldError> {
        if fallback.as_ref().is_some_and(|v| !v.height_msl.is_finite() || v.tile_key.len() > 512) {
            return Err(WorldError::Tile("invalid held surface"));
        }
        self.fallback = fallback;
        Ok(())
    }
    pub fn insert_tile(&mut self, tile: Arc<TerrainTile>) -> Result<(), WorldError> {
        TileKey::new(tile.key.z, tile.key.x, tile.key.y)?;
        if tile.heights.len() != TILE_SIZE * TILE_SIZE || !tile.heights.iter().all(|v| v.is_finite()) {
            return Err(WorldError::Tile("invalid decoded raster"));
        }
        self.tiles.insert(tile.key, tile);
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    pub fn remove_tile(&mut self, key: TileKey) {
        if self.tiles.remove(&key).is_some() {
            self.revision = self.revision.wrapping_add(1);
        }
    }
    /// Selects a runway-only patch set, clearing pavement and retaining DEM/geoid/held data.
    /// Validation is atomic: an invalid runway leaves the snapshot unchanged. Every successful
    /// replacement, including an empty set, advances the revision once.
    pub fn set_runways(&mut self, runways: &[Runway]) -> Result<(), WorldError> {
        let mut replacement = Self::new(self.geoid.clone());
        for runway in runways {
            replacement.patch_runway(runway)?;
        }
        self.patches = replacement.patches;
        self.patch_hash = replacement.patch_hash;
        self.pavement = None;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    /// Atomically replaces the active airport's runway and offline pavement patches.
    /// DEM, geoid and held display data stay shared; invalid data leaves this snapshot unchanged.
    pub fn set_airport(&mut self, airport: &crate::airports::Airport) -> Result<(), WorldError> {
        let mut replacement = Self::new(Arc::clone(&self.geoid));
        replacement.set_runways(&airport.runways)?;
        replacement.pavement = Pavement::for_airport(airport)?.map(Arc::new);
        replacement.refresh_patch_hash();
        self.patches = replacement.patches;
        self.pavement = replacement.pavement;
        self.patch_hash = replacement.patch_hash;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    pub fn has_pavement(&self) -> bool {
        self.pavement.is_some()
    }
    fn refresh_patch_hash(&mut self) {
        let mut hashes: Vec<_> = self.patches.iter().map(|p| p.hash.as_str()).collect();
        hashes.sort();
        let legacy = if hashes.is_empty() { String::new() } else { fnv1a(&hashes.join(",")) };
        self.patch_hash = match &self.pavement {
            None => legacy,
            Some(p) => {
                let mut hash = Sha256::new();
                hash.update(b"vectorfs-pavement-surface-v1");
                hash.update(legacy.as_bytes());
                hash.update(p.hash().as_bytes());
                format!("{:x}", hash.finalize())
            }
        };
    }

    pub fn patch_runway(&mut self, r: &Runway) -> Result<(), WorldError> {
        if ![r.lat, r.lon, r.end_lat, r.end_lon, r.elevation, r.end_elevation, r.width]
            .iter()
            .all(|v| v.is_finite())
            || r.lat.abs() > std::f64::consts::FRAC_PI_2
            || r.end_lat.abs() > std::f64::consts::FRAC_PI_2
            || r.lon.abs() > std::f64::consts::PI
            || r.end_lon.abs() > std::f64::consts::PI
            || r.width <= 0.0
        {
            return Err(WorldError::Runway("invalid endpoints, elevation or width"));
        }
        let forward = r.lat < r.end_lat || r.lat == r.end_lat && r.lon <= r.end_lon;
        let endpoints = if forward {
            [r.lat, r.lon, r.end_lat, r.end_lon, r.elevation, r.end_elevation, r.width]
        } else {
            [r.end_lat, r.end_lon, r.lat, r.lon, r.end_elevation, r.elevation, r.width]
        };
        let numbers: Result<Vec<_>, _> = endpoints.iter().copied().map(js_number).collect();
        let hash = fnv1a(&format!("[{}]", numbers?.join(",")));
        if self.patches.iter().any(|p| p.hash == hash) {
            return Ok(());
        }
        let [metres_lat, metres_lon] = metres_per_radian((r.lat + r.end_lat) / 2.0);
        let east = (r.end_lon - r.lon) * metres_lon;
        let north = (r.end_lat - r.lat) * metres_lat;
        let length = hypot(&[east, north]);
        let reach = PATCH_BLEND + OVERRUN + r.width / 2.0 + SHOULDER;
        if !length.is_finite() || length <= 0.0 || metres_lon <= 0.0 {
            return Err(WorldError::Runway("degenerate runway"));
        }
        self.patches.push(RunwayPatch {
            hash,
            lat: r.lat,
            lon: r.lon,
            metres_lat,
            metres_lon,
            along_east: east / length,
            along_north: north / length,
            length,
            half_width: r.width / 2.0,
            h0: r.elevation,
            h1: r.end_elevation,
            min_lat: min(r.lat, r.end_lat) - reach / metres_lat,
            max_lat: max(r.lat, r.end_lat) + reach / metres_lat,
            min_lon: min(r.lon, r.end_lon) - reach / metres_lon,
            max_lon: max(r.lon, r.end_lon) + reach / metres_lon,
        });
        self.refresh_patch_hash();
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    fn dem_height(&self, u: f64, v: f64, zoom: u8) -> (f64, Option<&TerrainTile>) {
        for z in (0..=zoom.min(CONTACT_ZOOM)).rev() {
            let n = 1_u32 << z;
            let key = TileKey {
                z,
                x: (u * f64::from(n)).floor() as u32,
                y: ((v * f64::from(n)).floor() as u32).min(n - 1),
            };
            let Some(tile) = self.tiles.get(&key) else {
                continue;
            };
            let gx = u * f64::from(n) * TILE_SIZE as f64 - 0.5;
            let gy = v * f64::from(n) * TILE_SIZE as f64 - 0.5;
            let x0 = gx.floor() as i64;
            let y0 = gy.floor() as i64;
            let tx = gx - x0 as f64;
            let ty = gy - y0 as f64;
            let a = self.texel(tile, x0, y0);
            let b = self.texel(tile, x0 + 1, y0);
            let c = self.texel(tile, x0, y0 + 1);
            let d = self.texel(tile, x0 + 1, y0 + 1);
            return ((a + (b - a) * tx) * (1.0 - ty) + (c + (d - c) * tx) * ty, Some(tile));
        }
        (f64::NAN, None)
    }
    fn texel(&self, anchor: &TerrainTile, px: i64, py: i64) -> f64 {
        let ax = i64::from(anchor.key.x) * 256;
        let ay = i64::from(anchor.key.y) * 256;
        let lx = px - ax;
        let ly = py - ay;
        if (0..256).contains(&lx) && (0..256).contains(&ly) {
            return f64::from(anchor.heights[(ly * 256 + lx) as usize]);
        }
        let n = 1_i64 << anchor.key.z;
        let ny = py.div_euclid(256);
        if (0..n).contains(&ny) {
            let key = TileKey { z: anchor.key.z, x: px.div_euclid(256).rem_euclid(n) as u32, y: ny as u32 };
            if let Some(tile) = self.tiles.get(&key) {
                return f64::from(tile.heights[(py.rem_euclid(256) * 256 + px.rem_euclid(256)) as usize]);
            }
        }
        f64::from(anchor.heights[(ly.clamp(0, 255) * 256 + lx.clamp(0, 255)) as usize])
    }
    fn resolve(&self, lat: f64, lon: f64, zoom: u8) -> Resolved<'_> {
        let (dem, tile) = self.dem_height(mercator_u(lon), mercator_v(lat), zoom);
        let mut weight = 0.0;
        let mut weighted = 0.0;
        let mut total = 0.0;
        let mut surface = None;
        for p in &self.patches {
            if lat < p.min_lat || lat > p.max_lat || lon < p.min_lon || lon > p.max_lon {
                continue;
            }
            let east = (lon - p.lon) * p.metres_lon;
            let north = (lat - p.lat) * p.metres_lat;
            let along = east * p.along_east + north * p.along_north;
            let across = math::fabs(east * p.along_north - north * p.along_east);
            let beyond = max(max(0.0, -OVERRUN - along), along - p.length - OVERRUN);
            let outside = max(0.0, across - p.half_width - SHOULDER);
            let w = 1.0 - smoothstep(0.0, PATCH_BLEND, hypot(&[beyond, outside]));
            if w <= 0.0 {
                continue;
            }
            let height = p.h0 + (p.h1 - p.h0) * clamp(along / p.length, 0.0, 1.0);
            weighted += w * height;
            total += w;
            if w > weight {
                weight = w;
            }
            if across <= p.half_width && along >= -OVERRUN && along <= p.length + OVERRUN {
                surface = Some(TerrainSurface::Asphalt);
            } else if surface.is_none() {
                surface = Some(TerrainSurface::Grass);
            }
        }
        let height = if total == 0.0 {
            dem
        } else {
            let runway = weighted / total;
            if dem.is_nan() { runway } else { dem + (runway - dem) * weight }
        };
        if let Some(p) = self.pavement.as_ref().and_then(|p| p.influence(lat, lon)) {
            // Keep the existing runway computation bit-for-bit at full runway weight.
            // Else flatten pavement first, with the runway's blend taking priority over it.
            let height = if total == 0.0 {
                if dem.is_nan() { p.height } else { dem + (p.height - dem) * p.weight }
            } else if weight >= 1.0 {
                height
            } else if dem.is_nan() {
                height + (p.height - height) * p.weight * (1.0 - weight)
            } else {
                height + (p.height - dem) * p.weight * (1.0 - weight)
            };
            if p.paved && surface != Some(TerrainSurface::Asphalt) {
                surface = Some(TerrainSurface::Asphalt);
            }
            return Resolved { height, tile, weight: max(weight, p.weight), surface, dem };
        }
        Resolved { height, tile, weight, surface, dem }
    }
    /// A finite resolved surface, excluding held/display fallback data.
    pub fn resolved_msl(&self, lat: f64, lon: f64, zoom: u8) -> Option<f64> {
        let height = self.resolve(lat, lon, zoom).height;
        if height.is_finite() { Some(height) } else { None }
    }
    pub fn surface_ellipsoid(&self, lat: f64, lon: f64, zoom: u8) -> Option<f64> {
        self.resolved_msl(lat, lon, zoom).map(|h| h + self.geoid.sample(lat, lon))
    }
    fn local_up(lat: f64, lon: f64) -> [f64; 3] {
        let c = math::cos(lat);
        [c * math::cos(lon), c * math::sin(lon), math::sin(lat)]
    }
    fn surface_normal(&self, lat: f64, lon: f64, centre: f64) -> [f64; 3] {
        let up = Self::local_up(lat, lon);
        let step = 8.0;
        let [metres_lat, raw_lon] = metres_per_radian(lat);
        let cos = math::cos(lat);
        let metres_lon = if cos >= 1e-3 { raw_lon } else { raw_lon / cos * 1e-3 };
        let slope = |dlat: f64, dlon: f64| {
            let plus = self.resolve(lat + dlat, lon + dlon, CONTACT_ZOOM).height;
            let minus = self.resolve(lat - dlat, lon - dlon, CONTACT_ZOOM).height;
            if plus.is_nan() || minus.is_nan() {
                if plus.is_nan() {
                    if minus.is_nan() { 0.0 } else { (centre - minus) / step }
                } else {
                    (plus - centre) / step
                }
            } else {
                (plus - minus) / (2.0 * step)
            }
        };
        let deast = slope(0.0, step / metres_lon);
        let dnorth = slope(step / metres_lat, 0.0);
        let sl = math::sin(lon);
        let cl = math::cos(lon);
        let sp = math::sin(lat);
        let cp = math::cos(lat);
        unit([
            up[0] + deast * sl + dnorth * sp * cl,
            up[1] - deast * cl + dnorth * sp * sl,
            up[2] - dnorth * cp,
        ])
    }
    pub fn height_grid(&self, key: TileKey, size: usize) -> Result<Vec<f32>, WorldError> {
        TileKey::new(key.z, key.x, key.y)?;
        if !(2..=1025).contains(&size) {
            return Err(WorldError::Tile("mesh grid size outside 2..1025"));
        }
        let span = f64::from(1_u32 << key.z);
        let mut out = vec![0.0; size * size];
        for j in 0..size {
            let lat = inverse_mercator_v((f64::from(key.y) + j as f64 / (size - 1) as f64) / span);
            for i in 0..size {
                let lon =
                    ((f64::from(key.x) + i as f64 / (size - 1) as f64) / span) * 2.0 * std::f64::consts::PI
                        - std::f64::consts::PI;
                let height = self.resolved_msl(lat, lon, key.z.min(CONTACT_ZOOM)).unwrap_or(0.0)
                    + self.geoid.sample(lat, lon);
                out[j * size + i] = height as f32;
            }
        }
        Ok(out)
    }
}
impl TerrainSampler for SurfaceSnapshot {
    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
        if !lat.is_finite()
            || !lon.is_finite()
            || lat.abs() > MAX_MERCATOR_LAT
            || lon.abs() > std::f64::consts::PI
        {
            return None;
        }
        let mut digest = Sha256::new();
        digest.update(b"vectorfs-world-surface-v1");
        digest.update(self.geoid.content_hash().as_bytes());
        for patch in &self.patches {
            digest.update(patch.hash.as_bytes());
            for value in [
                patch.lat,
                patch.lon,
                patch.metres_lat,
                patch.metres_lon,
                patch.along_east,
                patch.along_north,
                patch.length,
                patch.half_width,
                patch.h0,
                patch.h1,
                patch.min_lat,
                patch.max_lat,
                patch.min_lon,
                patch.max_lon,
            ] {
                digest.update(value.to_bits().to_le_bytes());
            }
        }
        if let Some(pavement) = &self.pavement {
            digest.update(b"vectorfs-pavement-v1");
            digest.update(pavement.hash().as_bytes());
        }
        // Pin a full finest neighbourhood: normals and bilinear texels must not
        // acquire a different neighbour/parent while a recording is in progress.
        let centre = TileKey::at(lat, lon, CONTACT_ZOOM).ok()?;
        let n = 1_i64 << CONTACT_ZOOM;
        for dy in -1_i64..=1 {
            for dx in -1_i64..=1 {
                let y = i64::from(centre.y) + dy;
                if !(0..n).contains(&y) {
                    continue;
                }
                let key = TileKey {
                    z: CONTACT_ZOOM,
                    x: (i64::from(centre.x) + dx).rem_euclid(n) as u32,
                    y: y as u32,
                };
                let tile = self.tiles.get(&key)?;
                digest.update(key.x.to_le_bytes());
                digest.update(key.y.to_le_bytes());
                digest.update(tile.content_hash().as_bytes());
            }
        }
        Some(format!("{:x}", digest.finalize()))
    }

    fn geoid(&self, lat: f64, lon: f64) -> f64 {
        self.geoid.sample(lat, lon)
    }
    fn ready(&self, lat: f64, lon: f64) -> bool {
        let r = self.resolve(lat, lon, CONTACT_ZOOM);
        r.weight >= 1.0 || r.tile.is_some_and(|t| t.key.z == CONTACT_ZOOM)
    }
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let undulation = self.geoid.sample(lat, lon);
        let r = self.resolve(lat, lon, CONTACT_ZOOM);
        if r.height.is_nan() {
            let height = self.fallback.as_ref().map_or(0.0, |h| h.height_msl);
            return TerrainSample {
                height_ellipsoid: height + undulation,
                height_msl: height,
                normal: Self::local_up(lat, lon),
                friction: 0.42,
                surface: TerrainSurface::Grass,
                quality: TerrainQuality::Stale,
                tile_key: self
                    .fallback
                    .as_ref()
                    .map_or_else(|| "unavailable".to_owned(), |h| h.tile_key.clone()),
                patch_hash: self.patch_hash.clone(),
            };
        }
        let surface =
            r.surface.unwrap_or(if r.dem <= 0.0 { TerrainSurface::Water } else { TerrainSurface::Grass });
        let friction = match surface {
            TerrainSurface::Asphalt => 0.78,
            TerrainSurface::Grass => 0.42,
            TerrainSurface::Water => 0.08,
        };
        let quality = Self::quality(&r);
        TerrainSample {
            height_ellipsoid: r.height + undulation,
            height_msl: r.height,
            normal: self.surface_normal(lat, lon, r.height),
            friction,
            surface,
            quality,
            tile_key: r.tile.map_or_else(|| "patch".to_owned(), |t| t.name.clone()),
            patch_hash: self.patch_hash.clone(),
        }
    }
}
/// A surface point's heights and quality alone ([`SurfaceSnapshot::sample_height`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceHeight {
    pub height_ellipsoid: f64,
    pub height_msl: f64,
    pub quality: TerrainQuality,
}
impl SurfaceSnapshot {
    /// A resolved point's quality, as [`TerrainSampler::sample`] reports it.
    fn quality(r: &Resolved<'_>) -> TerrainQuality {
        if r.weight >= 1.0 {
            TerrainQuality::Patched
        } else {
            match r.tile {
                None => TerrainQuality::Stale,
                Some(_) if r.weight > 0.0 => TerrainQuality::Patched,
                Some(t) if t.key.z >= 12 => TerrainQuality::Dem,
                Some(_) => TerrainQuality::Parent,
            }
        }
    }
    /// The heights and quality [`TerrainSampler::sample`] gives at a point, by the same resolve
    /// and rules (the held fallback and its stale quality where nothing resolves), without the
    /// surface normal (four more resolves) or the tile and patch names (two strings) it also
    /// works out: for meshing scenery, which samples every footprint corner, lamp, tree and road
    /// point and needs neither. Physics keeps `sample`.
    pub fn sample_height(&self, lat: f64, lon: f64) -> SurfaceHeight {
        let undulation = self.geoid.sample(lat, lon);
        let r = self.resolve(lat, lon, CONTACT_ZOOM);
        if r.height.is_nan() {
            let height = self.fallback.as_ref().map_or(0.0, |h| h.height_msl);
            return SurfaceHeight {
                height_ellipsoid: height + undulation,
                height_msl: height,
                quality: TerrainQuality::Stale,
            };
        }
        SurfaceHeight {
            height_ellipsoid: r.height + undulation,
            height_msl: r.height,
            quality: Self::quality(&r),
        }
    }
}
/// Publishing clones only the tile index and patch metadata; raster storage stays shared.
/// Readers pin one Arc for an entire physics tick or terrain mesh build.
#[derive(Debug)]
pub struct WorldTerrain {
    published: RwLock<Arc<SurfaceSnapshot>>,
}
impl WorldTerrain {
    pub fn new(initial: SurfaceSnapshot) -> Self {
        Self { published: RwLock::new(Arc::new(initial)) }
    }
    pub fn snapshot(&self) -> Arc<SurfaceSnapshot> {
        self.published.read().unwrap_or_else(|p| p.into_inner()).clone()
    }
    pub fn publish(&self, next: SurfaceSnapshot) {
        *self.published.write().unwrap_or_else(|p| p.into_inner()) = Arc::new(next);
    }
}
