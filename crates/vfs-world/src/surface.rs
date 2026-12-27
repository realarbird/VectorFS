//! Immutable surface shared by terrain geometry and aircraft contact.
//! Resolver lookups never queue work, decode tiles or change query history.
use crate::{
    airports::{Runway, metres_per_radian},
    dry_ground::{self, DryTile},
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
    flight_model::{ContactMaterialSample, GroundMaterial},
    math::{clamp, hypot, max, min, smoothstep, unit},
    types::*,
};
const OVERRUN: f64 = 45.0;
const SHOULDER: f64 = 10.0;
const PATCH_BLEND: f64 = 120.0;
/// How far from a database runway's centerline, and past its ends, the ground is never water,
/// however low it lies: about the strip ICAO keeps clear beside a precision runway.
const STRIP_HALF_WIDTH: f64 = 150.0;
const STRIP_BEYOND: f64 = 60.0;
/// How far round its box `content_over` looks: past the 8 m a sample's normal reads, with room.
pub const CONTENT_MARGIN: f64 = 64.0;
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
    /// Whether its wheels' surface is asphalt, or grass as every unpaved runway's is.
    paved: bool,
    /// Whether it has a strip that's never water: a database runway's has, the six airports' don't.
    strip: bool,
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
/// The heights and quality of [`TerrainSampler::sample`], without its normal, friction,
/// surface class or identity strings. See [`SurfaceSnapshot::sample_height`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceHeight {
    pub height_ellipsoid: f64,
    pub height_msl: f64,
    pub quality: TerrainQuality,
}
#[derive(Debug, Clone)]
pub struct SurfaceSnapshot {
    pub revision: u64,
    geoid: Arc<Geoid>,
    tiles: BTreeMap<TileKey, Arc<TerrainTile>>,
    /// Which cells of a contact tile are dry however low they lie, for those of `tiles` the app's map has.
    dry: BTreeMap<TileKey, Arc<DryTile>>,
    patches: Vec<RunwayPatch>,
    patch_hash: String,
    pavement: Option<Arc<Pavement>>,
    /// The contact material identities for asphalt and concrete, set with the pavement.
    explicit_identities: Option<Arc<[String; 2]>>,
    fallback: Option<HeldSurface>,
}
struct Resolved<'a> {
    height: f64,
    tile: Option<&'a TerrainTile>,
    weight: f64,
    surface: Option<TerrainSurface>,
    dem: f64,
    /// A runway's own asphalt holds the point: within its half width and its overruns.
    runway_paved: bool,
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
        // Checked now, so that no tile of it can fail later.
        dry_ground::dry_ground();
        Self {
            revision: 0,
            geoid,
            tiles: BTreeMap::new(),
            dry: BTreeMap::new(),
            patches: Vec::new(),
            patch_hash: String::new(),
            pavement: None,
            explicit_identities: None,
            fallback: None,
        }
    }
    pub fn tiles(&self) -> &BTreeMap<TileKey, Arc<TerrainTile>> {
        &self.tiles
    }
    /// The geoid itself, for what puts heights over it.
    pub(crate) fn shared_geoid(&self) -> Arc<Geoid> {
        self.geoid.clone()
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
        if let Some(dry) = dry_ground::beside(tile.key) {
            self.dry.insert(tile.key, dry);
        }
        self.tiles.insert(tile.key, tile);
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    pub fn remove_tile(&mut self, key: TileKey) {
        self.dry.remove(&key);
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
        self.explicit_identities = None;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    /// Atomically replaces the active airport's runway and offline pavement patches.
    /// DEM, geoid and held display data stay shared; invalid data leaves this snapshot unchanged.
    pub fn set_airport(&mut self, airport: &crate::airports::Airport) -> Result<(), WorldError> {
        let pavement = Pavement::for_airport(airport)?.map(Arc::new);
        self.set_airport_with(airport, pavement)
    }
    /// As `set_airport`, with a generated layout (`pavement::generate`) in place of the airport's
    /// bake. Atomic in the same way: a layout that doesn't validate leaves this snapshot unchanged.
    pub fn set_airport_generated(
        &mut self,
        airport: &crate::airports::Airport,
        generated: &crate::pavement::GeneratedPavement,
    ) -> Result<(), WorldError> {
        let pavement = Pavement::parse(generated.json(), airport)?;
        self.set_airport_with(airport, Some(Arc::new(pavement)))
    }
    /// As `set_airport`, with `pavement` in place of the airport's bake: a generated layout, or
    /// none. Atomic in the same way.
    pub(crate) fn set_airport_with(
        &mut self,
        airport: &crate::airports::Airport,
        pavement: Option<Arc<Pavement>>,
    ) -> Result<(), WorldError> {
        let mut replacement = Self::new(Arc::clone(&self.geoid));
        replacement.set_runways(&airport.runways)?;
        replacement.pavement = pavement;
        replacement.refresh_patch_hash();
        self.patches = replacement.patches;
        self.pavement = replacement.pavement;
        self.patch_hash = replacement.patch_hash;
        self.explicit_identities = replacement.explicit_identities;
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
                hash.update(b"vectorfs-pavement-surface-v2");
                hash.update(legacy.as_bytes());
                hash.update(p.hash().as_bytes());
                format!("{:x}", hash.finalize())
            }
        };
        self.explicit_identities = self.pavement.as_ref().map(|pavement| {
            let identity = |name: &str| {
                let mut digest = Sha256::new();
                digest.update(b"vectorfs-contact-material-v1");
                digest.update(name.as_bytes());
                self.digest_patches(&mut digest);
                digest.update(pavement.hash().as_bytes());
                format!("{:x}", digest.finalize())
            };
            Arc::new([identity("asphalt"), identity("concrete")])
        });
    }
    /// Each runway patch's hash and every value's bits, in order: the runways as replay and
    /// contact material identities cover them.
    fn digest_patches(&self, digest: &mut Sha256) {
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
        // A database runway says so in its identity, and whether it's paved: the ground beside it
        // and under it is classed by that. The six airports' stays as it always was.
        let strip = r.dress.is_some();
        let paved = r.dress.as_ref().is_none_or(|dress| dress.surface.paved());
        let class = match (strip, paved) {
            (false, _) => "",
            (true, true) => "strip",
            (true, false) => "unpaved strip",
        };
        let hash = fnv1a(&format!("[{}]{class}", numbers?.join(",")));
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
            paved,
            strip,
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
        let mut runway_paved = false;
        for p in &self.patches {
            if lat < p.min_lat || lat > p.max_lat || lon < p.min_lon || lon > p.max_lon {
                continue;
            }
            let east = (lon - p.lon) * p.metres_lon;
            let north = (lat - p.lat) * p.metres_lat;
            let along = east * p.along_east + north * p.along_north;
            let across = math::fabs(east * p.along_north - north * p.along_east);
            let in_strip =
                across <= STRIP_HALF_WIDTH && along >= -STRIP_BEYOND && along <= p.length + STRIP_BEYOND;
            if p.strip && in_strip && surface.is_none() {
                surface = Some(TerrainSurface::Grass);
            }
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
            if p.paved && across <= p.half_width && along >= -OVERRUN && along <= p.length + OVERRUN {
                surface = Some(TerrainSurface::Asphalt);
                runway_paved = true;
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
        if let Some(p) = self.pavement.as_ref().and_then(|p| p.influence(lat, lon, dem)) {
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
            return Resolved { height, tile, weight: max(weight, p.weight), surface, dem, runway_paved };
        }
        Resolved { height, tile, weight, surface, dem, runway_paved }
    }
    /// The runway patches' largest weight at the point: 1 where a runway's own field holds.
    #[cfg(test)]
    pub(crate) fn runway_weight(&self, lat: f64, lon: f64) -> f64 {
        self.resolve(lat, lon, CONTACT_ZOOM).weight
    }
    /// A finite resolved surface, excluding held/display fallback data.
    pub fn resolved_msl(&self, lat: f64, lon: f64, zoom: u8) -> Option<f64> {
        let height = self.resolve(lat, lon, zoom).height;
        if height.is_finite() { Some(height) } else { None }
    }
    /// The drawn ground's height over the ellipsoid: the resolved surface, and where nothing is
    /// known there, not even by the coarsest tile, a plain at the height of the runways
    /// (docs/design/m8-plain-before-ground.md). Drawing only: nothing stands on the plain.
    pub fn drawn_ellipsoid(&self, lat: f64, lon: f64, zoom: u8) -> f64 {
        self.resolved_msl(lat, lon, zoom).unwrap_or_else(|| self.plain_msl(lat, lon))
            + self.geoid.sample(lat, lon)
    }
    /// The mean of every runway's height at its point nearest to the place, weighted by one over
    /// the squared distance from the edge of the runway's own field, so the plain meets each field
    /// at its height; the sea's level with no runways.
    fn plain_msl(&self, lat: f64, lon: f64) -> f64 {
        use std::f64::consts::{PI, TAU};
        let (mut weighted, mut total) = (0.0, 0.0);
        for p in &self.patches {
            // The short way round the earth.
            let mut turn = lon - p.lon;
            if turn > PI {
                turn -= TAU;
            } else if turn < -PI {
                turn += TAU;
            }
            let (east, north) = (turn * p.metres_lon, (lat - p.lat) * p.metres_lat);
            let along = east * p.along_east + north * p.along_north;
            let across = (east * p.along_north - north * p.along_east).abs();
            // As far from the field as `resolve` has it.
            let beyond = (-OVERRUN - along).max(along - p.length - OVERRUN).max(0.0);
            let outside = (across - p.half_width - SHOULDER).max(0.0);
            let edge = ((beyond * beyond + outside * outside).sqrt() - PATCH_BLEND).max(1.0);
            let w = 1.0 / (edge * edge);
            weighted += w * (p.h0 + (p.h1 - p.h0) * (along / p.length).clamp(0.0, 1.0));
            total += w;
        }
        if total == 0.0 { 0.0 } else { weighted / total }
    }
    /// [`TerrainSampler::sample`]'s heights and quality, bit for bit, by the same resolve and
    /// rules: held fallback data where nothing resolves, and `Stale` for a finite height with
    /// no tile under a patch weight below 1. Skips the surface normal (four more resolves) and
    /// the tile and patch identity strings, for visual placement that samples many points.
    /// Physics and anything recorded keep `sample`.
    pub fn sample_height(&self, lat: f64, lon: f64) -> SurfaceHeight {
        let undulation = self.geoid.sample(lat, lon);
        let r = self.resolve(lat, lon, CONTACT_ZOOM);
        let (height_msl, quality) = if r.height.is_nan() {
            (self.fallback.as_ref().map_or(0.0, |h| h.height_msl), TerrainQuality::Stale)
        } else {
            (r.height, Self::quality(&r))
        };
        SurfaceHeight { height_ellipsoid: height_msl + undulation, height_msl, quality }
    }
    /// [`TerrainSampler::content_over`]: the runway patches and pavement (`patch_hash`), the held
    /// fallback, the geoid, and every tile over the box widened by [`CONTENT_MARGIN`], by key and
    /// content hash, a texel round each included. A sample reads its own tile, a texel of the
    /// next, and its normal 8 m off.
    pub fn content_over(&self, [south, west, north, east]: [f64; 4]) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        // Metres per radian at the box's poleward edge, where a degree of longitude is least.
        let [metres_lat, metres_lon] = metres_per_radian(south.abs().max(north.abs()));
        let (dlat, dlon) = (CONTENT_MARGIN / metres_lat, CONTENT_MARGIN / metres_lon.max(1.0));
        let (u0, u1) = (mercator_u(west - dlon), mercator_u(east + dlon));
        let (v0, v1) = (
            mercator_v((north + dlat).min(MAX_MERCATOR_LAT)),
            mercator_v((south - dlat).max(-MAX_MERCATOR_LAT)),
        );
        let mut hasher = DefaultHasher::new();
        self.patch_hash.hash(&mut hasher);
        self.fallback.as_ref().map(|h| (h.height_msl.to_bits(), h.tile_key.as_str())).hash(&mut hasher);
        Arc::as_ptr(&self.geoid).hash(&mut hasher);
        for (key, tile) in &self.tiles {
            let n = f64::from(1_u32 << key.z);
            let texel = 1.0 / (n * TILE_SIZE as f64);
            let (x0, x1) = (f64::from(key.x) / n - texel, f64::from(key.x + 1) / n + texel);
            let (y0, y1) = (f64::from(key.y) / n - texel, f64::from(key.y + 1) / n + texel);
            // A box across the antimeridian runs from its west edge round to its east. A texel
            // read wraps round it too, so the tile is also tried a world east and west.
            let overlaps =
                |x0: f64, x1: f64| if u0 <= u1 { x1 >= u0 && x0 <= u1 } else { x1 >= u0 || x0 <= u1 };
            let across = overlaps(x0, x1) || overlaps(x0 - 1.0, x1 - 1.0) || overlaps(x0 + 1.0, x1 + 1.0);
            if across && y1 >= v0 && y0 <= v1 {
                (key, tile.content_hash()).hash(&mut hasher);
            }
        }
        hasher.finish()
    }
    /// As if the app had no map of dry ground, which is how it was before (docs/design/m8-below-sea-level.md).
    #[cfg(any(test, feature = "without-dry-ground"))]
    pub fn without_dry_ground(&self) -> Self {
        Self { dry: BTreeMap::new(), ..self.clone() }
    }
    /// Whether the app's map says the ground is dry there, on a resident contact tile.
    fn dry_at(&self, lat: f64, lon: f64) -> bool {
        if self.dry.is_empty() {
            return false;
        }
        let (key, [column, row]) = dry_ground::cell_at(lat, lon);
        self.dry.get(&key).is_some_and(|tile| tile.dry(column, row))
    }
    /// Quality of a resolved (non-NaN) surface, shared by `sample` and `sample_height`.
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
                let height = self.drawn_ellipsoid(lat, lon, key.z.min(CONTACT_ZOOM));
                out[j * size + i] = height as f32;
            }
        }
        Ok(out)
    }
}
impl TerrainSampler for SurfaceSnapshot {
    fn content_over(&self, bounds: [f64; 4]) -> Option<u64> {
        Some(SurfaceSnapshot::content_over(self, bounds))
    }
    /// By `sample_height`, one resolve where `sample` makes five.
    fn ellipsoid_height(&self, lat: f64, lon: f64) -> Option<f64> {
        let h = self.sample_height(lat, lon);
        (h.quality != TerrainQuality::Stale && h.height_ellipsoid.is_finite()).then_some(h.height_ellipsoid)
    }
    /// By `sample_height`, one resolve where `sample` makes five.
    fn height_and_quality(&self, lat: f64, lon: f64) -> (f64, TerrainQuality) {
        let h = self.sample_height(lat, lon);
        (h.height_ellipsoid, h.quality)
    }
    /// The pavement bake's material where every feature paving the point carries a `surface`
    /// tag naming one material and no runway paves it (docs/design/m7-world-materials.md).
    /// Elsewhere None, so the material is inferred from the canonical sample.
    fn contact_material(&self, lat: f64, lon: f64) -> Option<ContactMaterialSample> {
        if !in_range(lat, lon) {
            return None;
        }
        let identities = self.explicit_identities.as_ref()?;
        let material = self.pavement.as_ref()?.explicit_material(lat, lon)?;
        if self.resolve(lat, lon, CONTACT_ZOOM).runway_paved {
            return None;
        }
        // The bake names only these two (pavement.rs); a material it names later needs its own
        // identity, so until it has one it stays inferred rather than borrowing asphalt's.
        let identity = match material {
            GroundMaterial::Asphalt => &identities[0],
            GroundMaterial::Concrete => &identities[1],
            GroundMaterial::Grass | GroundMaterial::Dirt | GroundMaterial::Water => return None,
        };
        Some(ContactMaterialSample { material, inferred: false, content_identity: identity.clone() })
    }
    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
        if !in_range(lat, lon) {
            return None;
        }
        let mut digest = Sha256::new();
        digest.update(b"vectorfs-world-surface-v1");
        digest.update(self.geoid.content_hash().as_bytes());
        self.digest_patches(&mut digest);
        if let Some(pavement) = &self.pavement {
            digest.update(b"vectorfs-pavement-v2");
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
                if let Some(dry) = self.dry.get(&key) {
                    dry.digest(&mut digest);
                }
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
        // Bare ground at or below the sea's level is water, unless the app's map says it's dry.
        let surface = r.surface.unwrap_or_else(|| {
            if r.dem <= 0.0 && !self.dry_at(lat, lon) { TerrainSurface::Water } else { TerrainSurface::Grass }
        });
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
/// A finite position within the surface's Mercator range.
fn in_range(lat: f64, lon: f64) -> bool {
    lat.is_finite() && lon.is_finite() && lat.abs() <= MAX_MERCATOR_LAT && lon.abs() <= std::f64::consts::PI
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airports::{Airport, find_airport};
    use serde_json::{Value, json};
    use std::sync::OnceLock;
    use vfs_core::math::DEG;

    /// Grass under the wheels on an unpaved runway, under another identity than the same strip
    /// paved; and where it crosses a paved one, that one's asphalt, whichever comes first.
    #[test]
    fn an_unpaved_runway_feels_like_grass_and_is_told_from_a_paved_one() {
        let surfaced = |surface| {
            let mut a = find_airport("00AN").unwrap();
            for r in &mut a.runways {
                r.dress.as_mut().unwrap().surface = surface;
            }
            a.runways
        };
        let on = |runways: &[Runway], along: f64| {
            let mut s = flat(20.0);
            s.set_runways(runways).unwrap();
            let r = &runways[0];
            let at = [r.lat + (r.end_lat - r.lat) * along, r.lon + (r.end_lon - r.lon) * along];
            (s.sample(at[0], at[1]), s.patch_hash().to_owned())
        };
        let (gravel, paved) =
            (surfaced(crate::dress::Surface::Gravel), surfaced(crate::dress::Surface::Concrete));
        let (soft, soft_hash) = on(&gravel, 0.5);
        let (hard, hard_hash) = on(&paved, 0.5);
        assert_eq!((soft.surface, soft.friction), (TerrainSurface::Grass, 0.42));
        assert_eq!((hard.surface, hard.friction), (TerrainSurface::Asphalt, 0.78));
        assert_eq!(soft.height_msl, hard.height_msl);
        assert_ne!(soft_hash, hard_hash);
        let mut undressed = paved.clone();
        undressed.iter_mut().for_each(|r| r.dress = None);
        assert_ne!(on(&undressed, 0.5).1, hard_hash);
        // A grass strip across the paved one's middle.
        let mut across = gravel[0].clone();
        let (lat, lon) = ((across.lat + across.end_lat) / 2.0, (across.lon + across.end_lon) / 2.0);
        (across.lat, across.lon, across.end_lat, across.end_lon) = (lat - 1e-4, lon, lat + 1e-4, lon);
        for both in [[paved[0].clone(), across.clone()], [across, paved[0].clone()]] {
            let mut s = flat(20.0);
            s.set_runways(&both).unwrap();
            assert_eq!(s.sample(lat, lon).surface, TerrainSurface::Asphalt);
        }
    }

    /// Below the sea's level, a database runway's strip is dry ground: 150 m each side of the
    /// centerline and 60 m past each end. Beyond its reach the ground is classed as it was, and so
    /// is the same strip typed in, as the six airports are.
    #[test]
    fn ground_beside_a_runway_below_the_sea_isnt_water() {
        for (icao, height) in [("EHAM", -4.0), ("LLMZ", -380.0)] {
            let airport = find_airport(icao).unwrap();
            let mut narrow = 0;
            for r in &airport.runways {
                let mut s = flat(height);
                s.set_runways(std::slice::from_ref(r)).unwrap();
                let mut typed_in = r.clone();
                typed_in.dress = None;
                let mut six = flat(height);
                six.set_runways(&[typed_in]).unwrap();
                let [north, east] = metres_per_radian((r.lat + r.end_lat) / 2.0);
                let (de, dn) = ((r.end_lon - r.lon) * east, (r.end_lat - r.lat) * north);
                let length = de.hypot(dn);
                let at = |along: f64, across: f64| {
                    let (e, n) = ((along * de + across * dn) / length, (along * dn - across * de) / length);
                    (r.lat + n / north, r.lon + e / east)
                };
                for along in [-59.0, 0.0, length / 2.0, length, length + 59.0] {
                    for across in [-149.0_f64, -146.0, -60.0, 0.0, 60.0, 146.0, 149.0] {
                        let (lat, lon) = at(along, across);
                        let surface = s.sample(lat, lon).surface;
                        assert_ne!(surface, TerrainSurface::Water, "{icao} {} {along} {across}", r.id);
                        narrow += usize::from(six.sample(lat, lon).surface == TerrainSurface::Water);
                    }
                }
                for (along, across) in [(length / 2.0, 250.0), (length / 2.0, -250.0), (-300.0, 0.0)] {
                    let (lat, lon) = at(along, across);
                    assert_eq!(s.sample(lat, lon).surface, TerrainSurface::Water, "{icao} {}", r.id);
                }
            }
            // Bar Yehuda's runway is narrow enough for its own patch to fall short of 150 m.
            assert_eq!(narrow > 0, icao == "LLMZ", "{icao}: {narrow} points");
        }
    }

    fn geoid() -> Arc<Geoid> {
        static GEOID: OnceLock<Arc<Geoid>> = OnceLock::new();
        Arc::clone(GEOID.get_or_init(|| {
            Arc::new(Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).unwrap())
        }))
    }
    fn flat(height: f32) -> SurfaceSnapshot {
        let mut s = SurfaceSnapshot::new(geoid());
        s.insert_tile(Arc::new(
            TerrainTile::from_heights(TileKey::new(0, 0, 0).unwrap(), vec![height; TILE_SIZE * TILE_SIZE])
                .unwrap(),
        ))
        .unwrap();
        s
    }
    /// A position in metres along KJAC's first runway from its threshold and across it to the
    /// right, in the runway patch's own frame, as degrees.
    fn at(a: &Airport, along: f64, across: f64) -> [f64; 2] {
        let r = &a.runways[0];
        let [metres_lat, metres_lon] = metres_per_radian((r.lat + r.end_lat) / 2.0);
        let (east, north) = ((r.end_lon - r.lon) * metres_lon, (r.end_lat - r.lat) * metres_lat);
        let length = hypot(&[east, north]);
        let (u, n) = ([east / length, north / length], [north / length, -east / length]);
        let e = along * u[0] + across * n[0];
        let no = along * u[1] + across * n[1];
        [(r.lat + no / metres_lat) / DEG, (r.lon + e / metres_lon) / DEG]
    }
    fn middle(a: &Airport) -> f64 {
        let r = &a.runways[0];
        let [metres_lat, metres_lon] = metres_per_radian((r.lat + r.end_lat) / 2.0);
        hypot(&[(r.end_lon - r.lon) * metres_lon, (r.end_lat - r.lat) * metres_lat]) / 2.0
    }
    fn feature(id: u64, aeroway: &str, surface: Option<&str>, geometry: Value) -> Value {
        let mut tags = json!({ "aeroway": aeroway });
        if let Some(s) = surface {
            tags["surface"] = json!(s);
        }
        json!({
            "source": { "type": "way", "id": id, "version": 1, "timestamp": "2026-12-07T00:00:00Z", "tags": tags },
            "material": {
                "name": surface.unwrap_or("asphalt"),
                "inferred": surface.is_none(),
                "reason": if surface.is_some() { "OSM surface tag" } else { "aeroway default" },
            },
            "geometry": geometry,
        })
    }
    fn corridor(a: &Airport, from: [f64; 2], to: [f64; 2], width: f64) -> Value {
        json!({
            "kind": "corridor",
            "points": [at(a, from[0], from[1]), at(a, to[0], to[1])],
            "width_m": width, "width_inferred": true, "width_reason": "default",
        })
    }
    /// KJAC's bake with its features replaced, about the runway's middle `m`: corridor A
    /// across the runway, tagged concrete (20 m wide unless `width` says otherwise); an
    /// untagged apron overlapping A's west part; corridor B along the runway 100 m to its
    /// east, crossing A, tagged asphalt.
    fn bake(a: &Airport, width: f64) -> String {
        let m = middle(a);
        let ring: Vec<[f64; 2]> =
            [[-30.0, -180.0], [30.0, -180.0], [30.0, -120.0], [-30.0, -120.0], [-30.0, -180.0]]
                .iter()
                .map(|p| at(a, m + p[0], p[1]))
                .collect();
        let mut data: Value =
            serde_json::from_str(include_str!("../data/pavement/KJAC/pavement.json")).unwrap();
        data["features"] = json!([
            feature(1, "taxiway", Some("concrete"), corridor(a, [m, -200.0], [m, 200.0], width)),
            feature(2, "apron", None, json!({ "kind": "polygon", "rings": [ring] })),
            feature(3, "taxiway", Some("asphalt"), corridor(a, [m - 50.0, 100.0], [m + 50.0, 100.0], 20.0)),
        ]);
        data.to_string()
    }
    fn with_bake(a: &Airport, bake: &str) -> SurfaceSnapshot {
        let mut s = flat(1960.0);
        s.set_runways(&a.runways).unwrap();
        s.pavement = Some(Arc::new(Pavement::parse(bake, a).unwrap()));
        s.refresh_patch_hash();
        s
    }
    fn answer(s: &SurfaceSnapshot, a: &Airport, along: f64, across: f64) -> Option<ContactMaterialSample> {
        let [lat, lon] = at(a, along, across);
        s.contact_material(lat * DEG, lon * DEG)
    }

    /// docs/design/m7-world-materials.md, check 2: the rule's cases.
    #[test]
    fn tagged_pavement_answers_its_material_only_where_nothing_else_claims_the_point() {
        let a = find_airport("KJAC").unwrap();
        let s = with_bake(&a, &bake(&a, 20.0));
        let m = middle(&a);
        let alone = answer(&s, &a, m, 150.0).expect("A alone, clear of the runway");
        assert_eq!((alone.material, alone.inferred), (GroundMaterial::Concrete, false));
        let [lat, lon] = at(&a, m, 150.0);
        assert_eq!(s.sample(lat * DEG, lon * DEG).surface, TerrainSurface::Asphalt);
        let b = answer(&s, &a, m + 40.0, 100.0).expect("B alone");
        assert_eq!((b.material, b.inferred), (GroundMaterial::Asphalt, false));
        assert_eq!(answer(&s, &a, m, -150.0), None, "A and the untagged apron");
        assert_eq!(answer(&s, &a, m, 100.0), None, "A and B disagree");
        assert_eq!(answer(&s, &a, m, 0.0), None, "the runway keeps its priority");
        assert_eq!(answer(&s, &a, m + 15.0, 150.0), None, "5 m beyond A's edge, in the blend");
        let [lat, lon] = at(&a, m + 15.0, 150.0);
        assert_ne!(s.sample(lat * DEG, lon * DEG).surface, TerrainSurface::Asphalt);
        let mut runways = flat(1960.0);
        runways.set_runways(&a.runways).unwrap();
        assert_eq!(answer(&runways, &a, m, 150.0), None, "no bake");
        let mut cleared = s.clone();
        cleared.set_runways(&a.runways).unwrap();
        assert_eq!(answer(&cleared, &a, m, 150.0), None, "the bake cleared with the runways");
        let [lat, lon] = at(&a, m, 150.0);
        for (lat, lon) in [
            (f64::NAN, lon * DEG),
            (lat * DEG, f64::NAN),
            (f64::INFINITY, lon * DEG),
            (MAX_MERCATOR_LAT + 1e-9, lon * DEG),
            (lat * DEG, std::f64::consts::PI + 1e-9),
        ] {
            assert_eq!(s.contact_material(lat, lon), None);
        }
    }

    /// docs/design/m7-world-materials.md, check 3: the identity.
    #[test]
    fn a_contact_materials_identity_covers_the_bake_and_the_runways() {
        let a = find_airport("KJAC").unwrap();
        let built = bake(&a, 20.0);
        let s = with_bake(&a, &built);
        let m = middle(&a);
        let concrete = answer(&s, &a, m, 150.0).unwrap().content_identity;
        let asphalt = answer(&s, &a, m + 40.0, 100.0).unwrap().content_identity;
        for id in [&concrete, &asphalt] {
            assert!(id.len() == 64 && id.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
        }
        assert_ne!(concrete, asphalt);
        for across in [60.0, 120.0, 190.0, -60.0, -195.0] {
            assert_eq!(answer(&s, &a, m, across).unwrap().content_identity, concrete, "{across}");
        }
        assert_eq!(answer(&s, &a, m - 45.0, 100.0).unwrap().content_identity, asphalt);
        let mut more = s.clone();
        let key = TileKey::at(a.lat, a.lon, CONTACT_ZOOM).unwrap();
        more.insert_tile(Arc::new(
            TerrainTile::from_heights(key, vec![1961.0; TILE_SIZE * TILE_SIZE]).unwrap(),
        ))
        .unwrap();
        assert_eq!(answer(&more, &a, m, 150.0).unwrap().content_identity, concrete, "a tile");
        let world = WorldTerrain::new(s.clone());
        assert_eq!(answer(&world.snapshot(), &a, m, 150.0).unwrap().content_identity, concrete, "published");
        let again = with_bake(&a, &built);
        assert_eq!(answer(&again, &a, m, 150.0).unwrap().content_identity, concrete, "rebuilt");
        let wider = with_bake(&a, &bake(&a, 18.0));
        assert_ne!(answer(&wider, &a, m, 150.0).unwrap().content_identity, concrete, "a bake edit");
        assert_ne!(answer(&wider, &a, m + 40.0, 100.0).unwrap().content_identity, asphalt);
        let mut raised = a.clone();
        raised.runways[0].elevation += 1.0;
        let higher = with_bake(&raised, &bake(&a, 20.0));
        assert_ne!(answer(&higher, &a, m, 150.0).unwrap().content_identity, concrete, "a runway");
    }

    /// The drawn height over the sea, with no tile unless `s` has one.
    fn drawn(s: &SurfaceSnapshot, lat: f64, lon: f64) -> f64 {
        s.drawn_ellipsoid(lat, lon, CONTACT_ZOOM) - s.geoid.sample(lat, lon)
    }
    /// Gates PG1 and PG2 of docs/design/m8-plain-before-ground.md at one airport: the largest step
    /// between points 5 m apart going straight out from each runway for 3 km, inside the runways'
    /// own fields and where the plain is, and how far any of it leaves the range of the runways'
    /// heights, there and 50 km off.
    fn plain_at(a: &Airport) -> [f64; 3] {
        let mut s = SurfaceSnapshot::new(geoid());
        s.set_airport(a).unwrap();
        let ends = || a.runways.iter().flat_map(|r| [r.elevation, r.end_elevation]);
        let (low, high) = (ends().fold(f64::INFINITY, f64::min), ends().fold(f64::NEG_INFINITY, f64::max));
        let [mut field, mut plain, mut outside] = [0.0_f64; 3];
        for p in &s.patches {
            let to = |along: f64, across: f64| {
                let east = along * p.along_east + across * p.along_north;
                let north = along * p.along_north - across * p.along_east;
                let (lat, lon) = (p.lat + north / p.metres_lat, p.lon + east / p.metres_lon);
                (drawn(&s, lat, lon), s.resolved_msl(lat, lon, CONTACT_ZOOM).is_some())
            };
            let out: [&dyn Fn(f64) -> (f64, bool); 4] =
                [&|d| to(-d, 0.0), &|d| to(p.length + d, 0.0), &|d| to(p.length / 2.0, d), &|d| {
                    to(p.length / 2.0, -d)
                }];
            for line in out {
                let mut last = line(0.0);
                for i in 1..=600 {
                    let next = line(f64::from(i) * 5.0);
                    let step = (next.0 - last.0).abs();
                    let largest = if next.1 && last.1 { &mut field } else { &mut plain };
                    *largest = largest.max(step);
                    outside = outside.max(low - next.0).max(next.0 - high);
                    last = next;
                }
            }
            for k in 0..8 {
                let bearing = f64::from(k) * std::f64::consts::FRAC_PI_4;
                let (h, _) = to(50_000.0 * bearing.cos(), 50_000.0 * bearing.sin());
                outside = outside.max(low - h).max(h - high);
            }
        }
        [field, plain, outside]
    }
    #[test]
    fn pg1_pg2_the_plain_meets_the_runways() {
        for icao in ["KDEN", "KJAC", "SLLP", "KORD", "KLXV", "EHAM", "KASE", "KDFW"] {
            let [field, plain, outside] = plain_at(&find_airport(icao).unwrap());
            assert!(field.max(plain) <= 3.0, "{icao}: steps of {field:.2} and {plain:.2} m");
            assert!(outside <= 1.0, "{icao}: {outside:.2} m outside its runways' heights");
        }
    }
    /// Every airport. PG1's 3 m holds at all but 22: at 16 the step is between two runways' own
    /// fields, as it was before, and at 6 the plain climbs from one field to another close by.
    #[test]
    #[ignore = "gates PG1 and PG2 over every airport, seconds in release; must pass before a change to the plain lands"]
    fn pg1_pg2_the_plain_meets_the_runways_everywhere() {
        let mut all = crate::airports::airports();
        all.extend(crate::catalogue::catalogue().entries().filter_map(|e| e.airport()));
        let part = all.len().div_ceil(4);
        let mut found: Vec<([f64; 3], &str)> = std::thread::scope(|scope| {
            let parts: Vec<_> = (all.chunks(part))
                .map(|c| {
                    scope.spawn(move || c.iter().map(|a| (plain_at(a), a.icao.as_str())).collect::<Vec<_>>())
                })
                .collect();
            parts.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        assert_eq!(found.len(), all.len());
        for (which, name, most, highest) in
            [(0, "in the runways' fields", 16, 10.5), (1, "on the plain", 6, 5.5)]
        {
            found.sort_by(|a, b| b.0[which].total_cmp(&a.0[which]));
            let over = found.iter().filter(|f| f.0[which] > 3.0).count();
            let largest: Vec<_> = found[..over].iter().map(|f| (f.1, f.0[which])).collect();
            println!("{} airports, steps over 3 m {name}: {over} {largest:.2?}", found.len());
            assert!(over <= most && found[0].0[which] <= highest);
        }
        let outside = found.iter().map(|f| f.0[2]).fold(0.0, f64::max);
        println!("outside the runways' heights by {outside:.2e} m at most");
        assert!(outside <= 1.0);
    }
    /// Gate PG3: one tile over a place, however coarse, and the drawn grid is the resolved surface.
    #[test]
    fn pg3_a_tile_over_the_place_ends_the_plain() {
        let a = find_airport("KDEN").unwrap();
        let r = &a.runways[0];
        for zoom in [0, 5, CONTACT_ZOOM] {
            let mut s = SurfaceSnapshot::new(geoid());
            s.set_airport(&a).unwrap();
            let over = TileKey::at(r.lat, r.lon, zoom).unwrap();
            // The grid's last posts are on the next tiles' edges.
            let next = u32::from(zoom == CONTACT_ZOOM);
            for (x, y) in [(0, 0), (next, 0), (0, next), (next, next)] {
                let key = TileKey::new(zoom, over.x + x, over.y + y).unwrap();
                let heights: Vec<f32> = (0..TILE_SIZE * TILE_SIZE).map(|i| (i % 977) as f32).collect();
                s.insert_tile(Arc::new(TerrainTile::from_heights(key, heights).unwrap())).unwrap();
            }
            let key = TileKey::at(r.lat, r.lon, CONTACT_ZOOM).unwrap();
            let grid = s.height_grid(key, 33).unwrap();
            let span = f64::from(1_u32 << key.z);
            for (n, h) in grid.iter().enumerate() {
                let (i, j) = ((n % 33) as f64, (n / 33) as f64);
                let lat = inverse_mercator_v((f64::from(key.y) + j / 32.0) / span);
                let lon = ((f64::from(key.x) + i / 32.0) / span) * 2.0 * std::f64::consts::PI
                    - std::f64::consts::PI;
                let resolved = s.resolved_msl(lat, lon, CONTACT_ZOOM).expect("a tile over it");
                assert_eq!(h.to_bits(), ((resolved + s.geoid.sample(lat, lon)) as f32).to_bits());
            }
        }
    }
    /// Gate PG4: with no tile, nothing but the drawing knows of the plain.
    #[test]
    fn pg4_the_plain_is_only_drawn() {
        let a = find_airport("KDEN").unwrap();
        let mut s = SurfaceSnapshot::new(geoid());
        s.set_airport(&a).unwrap();
        let (lat, lon) = (a.runways[0].lat + 0.002, a.runways[0].lon + 0.003);
        assert!(drawn(&s, lat, lon) > 1500.0, "the plain is at Denver's height");
        let held = s.sample_height(lat, lon);
        assert_eq!((held.height_msl, held.quality), (0.0, TerrainQuality::Stale));
        let sampled = s.sample(lat, lon);
        assert_eq!((sampled.height_msl, sampled.quality), (0.0, TerrainQuality::Stale));
        assert_eq!(TerrainSampler::ellipsoid_height(&s, lat, lon), None);
        assert!(!s.ready(lat, lon), "no start on the plain");
        assert_eq!(s.replay_identity(lat, lon), None);
        let bare = SurfaceSnapshot::new(geoid());
        assert_eq!(drawn(&bare, lat, lon), 0.0, "no runways, the sea's level");
    }

    /// `content_over` moves with every tile over its box, a margin round it included, the
    /// patches, the pavement and the held fallback, and with nothing farther off.
    #[test]
    fn content_over_changes_with_what_a_sample_in_the_box_reads() {
        let a = find_airport("KJAC").unwrap();
        let mut s = flat(1950.0);
        s.set_airport(&a).unwrap();
        let r = &a.runways[0];
        let around = [r.lat.min(r.end_lat), r.lon.min(r.end_lon), r.lat.max(r.end_lat), r.lon.max(r.end_lon)];
        let content = s.content_over(around);
        assert_eq!(TerrainSampler::content_over(&s, around), Some(content));
        let with = |s: &SurfaceSnapshot, key: TileKey, height: f32| {
            let mut s = s.clone();
            s.insert_tile(Arc::new(
                TerrainTile::from_heights(key, vec![height; TILE_SIZE * TILE_SIZE]).unwrap(),
            ))
            .unwrap();
            s
        };
        let far = TileKey::at(r.lat + 0.01, r.lon + 0.01, CONTACT_ZOOM).unwrap();
        assert_eq!(with(&s, far, 1961.0).content_over(around), content, "a tile 60 km off");
        let under = TileKey::at(r.lat, r.lon, CONTACT_ZOOM).unwrap();
        let one = with(&s, under, 1961.0);
        assert_ne!(one.content_over(around), content, "a tile under the runway");
        assert_ne!(with(&one, under, 1962.0).content_over(around), one.content_over(around), "its heights");
        assert_eq!(with(&s, under, 1961.0).content_over(around), one.content_over(around), "the same again");

        // A point 30 m west of a tile's west edge: the tile is in its margin, the next one east isn't.
        let n = f64::from(1_u32 << CONTACT_ZOOM);
        let edge = (f64::from(under.x + 1) / n) * std::f64::consts::TAU - std::f64::consts::PI;
        let [_, metres_lon] = metres_per_radian(r.lat);
        let west = edge - 30.0 / metres_lon;
        let point = [r.lat, west, r.lat, west];
        let base = s.content_over(point);
        let east = TileKey::new(CONTACT_ZOOM, under.x + 1, under.y).unwrap();
        assert_ne!(with(&s, east, 1961.0).content_over(point), base, "a tile 30 m off");
        let beyond = TileKey::new(CONTACT_ZOOM, under.x + 2, under.y).unwrap();
        assert_eq!(with(&s, beyond, 1961.0).content_over(point), base, "a tile a tile off");

        let mut held = s.clone();
        held.set_fallback(Some(HeldSurface { height_msl: 1234.5, tile_key: "held".into() })).unwrap();
        assert_ne!(held.content_over(around), content, "the fallback");
        let mut runways = s.clone();
        runways.set_runways(&a.runways).unwrap();
        assert_ne!(runways.content_over(around), content, "the pavement");
        let mut raised = a.clone();
        raised.runways[0].elevation += 1.0;
        let mut moved = s.clone();
        moved.set_airport(&raised).unwrap();
        assert_ne!(moved.content_over(around), content, "a runway");
    }

    /// A sample a kilometre east of the antimeridian reads a texel of the tile across it, where
    /// a coarse tile's texel reaches past the margin: `content_over` holds that tile too.
    #[test]
    fn content_over_holds_the_tile_across_the_antimeridian_that_a_sample_reads() {
        let tile = |x: u32, height: f32| {
            Arc::new(
                TerrainTile::from_heights(
                    TileKey::new(3, x, 3).unwrap(),
                    vec![height; TILE_SIZE * TILE_SIZE],
                )
                .unwrap(),
            )
        };
        let mut s = SurfaceSnapshot::new(geoid());
        s.insert_tile(tile(0, 1000.0)).unwrap();
        let (lat, lon) = (0.05, -std::f64::consts::PI + 1_000.0 / 6_378_137.0);
        let point = [lat, lon, lat, lon];
        let mut across = s.clone();
        across.insert_tile(tile(7, 2000.0)).unwrap();
        assert_ne!(
            across.sample_height(lat, lon).height_msl.to_bits(),
            s.sample_height(lat, lon).height_msl.to_bits(),
            "the sample reads the tile across the antimeridian"
        );
        assert_ne!(across.content_over(point), s.content_over(point), "so content_over holds it");
        // And from the other side: a kilometre west of it reads tile 0.
        let mut west = SurfaceSnapshot::new(geoid());
        west.insert_tile(tile(7, 2000.0)).unwrap();
        let lon = std::f64::consts::PI - 1_000.0 / 6_378_137.0;
        let point = [lat, lon, lat, lon];
        let mut both = west.clone();
        both.insert_tile(tile(0, 1000.0)).unwrap();
        assert_ne!(
            both.sample_height(lat, lon).height_msl.to_bits(),
            west.sample_height(lat, lon).height_msl.to_bits()
        );
        assert_ne!(both.content_over(point), west.content_over(point));
    }
}
