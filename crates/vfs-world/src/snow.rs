//! Snow on the ground from NOAA's daily snow map: the US National Ice Center's Interactive
//! Multisensor Snow and Ice Mapping System (IMS) analysis of the Northern Hemisphere at 1 km,
//! distributed by NSIDC as G02156 (public domain). Each day's map is one gzipped GeoTIFF of some
//! 2.8 MB: 24 576 cells square on a polar stereographic grid, one byte a cell ([`cell`]), stored
//! uncompressed a row at a time. It is fetched for a date, kept on disk as it came, and inflated
//! once for each [`SnowWindow`]: the cells round a place, resampled onto that place's tangent plane
//! for the renderer.
//!
//! The newest map is posted a day to a day and a half after its date, so a date without one falls
//! back to the two before it ([`SnowSource::map_for`]); past that, and south of the equator, there
//! is no map and snow comes from the weather alone.

use crate::error::WorldError;
use crate::stream::agent;
use crate::stream::cache::{CacheBudget, limit_in_mib};
use chrono::{Datelike, NaiveDate};
use flate2::read::GzDecoder;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use vfs_core::Vec3;
use vfs_core::geodesy::{WGS84_A, WGS84_E2, from_ecef, ned_basis, to_ecef};

/// Credit for the map, wherever snow from it shows.
pub const ATTRIBUTION: &str = "Snow cover: US National Ice Center (IMS), via NSIDC";

/// The map's cells across and down, and their size in metres.
pub const GRID: usize = 24_576;
pub const CELL_M: f64 = 1_000.0;
/// Half the grid's width, metres: its corner is at (-HALF_M, HALF_M) in projected metres.
const HALF_M: f64 = 12_288_000.0;

/// What a map cell holds.
pub mod cell {
    pub const OUTSIDE: u8 = 0;
    pub const SEA: u8 = 1;
    pub const LAND: u8 = 2;
    pub const SEA_ICE: u8 = 3;
    pub const SNOW: u8 = 4;
}

const URL: &str = "https://noaadata.apps.nsidc.org/NOAA/G02156/GIS/1km/{year}/{name}";
/// The largest gzipped map accepted, bytes; a day's is under 3 MB.
const MOST_BYTES: u64 = 64 << 20;
/// How many days before the one asked for a map may come from: the newest is posted a day to a
/// day and a half late, so early in a UTC day it is already two days old, and three leaves room
/// for a posting a day late (Antigravity's review).
const DAYS_BACK: u64 = 3;

/// The file name of the map for `date`: `ims` and the year and day of the year.
pub fn file_name(date: NaiveDate) -> String {
    format!("ims{}{:03}_1km_GIS_v1.3.tif.gz", date.year(), date.ordinal())
}

/// Where the map for `date` is published.
pub fn url(date: NaiveDate) -> String {
    URL.replace("{year}", &date.year().to_string()).replace("{name}", &file_name(date))
}

/// The map's projection: polar stereographic (variant B) from the north pole, true at 60 N, with
/// -80 degrees down the middle, on WGS 84 (NSIDC's `Ims1km.gpd`; the GeoTIFF's own tags give a
/// slightly flatter ellipsoid, which moves a cell by under 150 m at mid-latitudes). `lat` and `lon`
/// in radians; returns metres east and north of the pole on the grid's axes.
pub fn project(lat: f64, lon: f64) -> (f64, f64) {
    let e = WGS84_E2.sqrt();
    let t = |phi: f64| {
        let s = e * phi.sin();
        (std::f64::consts::FRAC_PI_4 - phi / 2.0).tan() / ((1.0 - s) / (1.0 + s)).powf(e / 2.0)
    };
    let standard = 60f64.to_radians();
    let m = standard.cos() / (1.0 - WGS84_E2 * standard.sin().powi(2)).sqrt();
    let rho = WGS84_A * m * t(lat) / t(standard);
    let turn = lon - (-80f64).to_radians();
    (rho * turn.sin(), -rho * turn.cos())
}

/// Where `lat`, `lon` (radians) falls on the grid, in cells from its top left corner (so the cell
/// holding it is the integer part), or none south of the equator, where the map says nothing.
pub fn grid_position(lat: f64, lon: f64) -> Option<(f64, f64)> {
    if lat < 0.0 {
        return None;
    }
    let (x, y) = project(lat, lon);
    let (column, row) = ((x + HALF_M) / CELL_M, (HALF_M - y) / CELL_M);
    let inside = |v: f64| (0.0..GRID as f64).contains(&v);
    (inside(column) && inside(row)).then_some((column, row))
}

/// A day's map, as fetched: the gzipped GeoTIFF.
#[derive(Clone)]
pub struct SnowMap {
    /// The day the map is of, which may be a day or two before the one asked for.
    pub date: NaiveDate,
    gz: Vec<u8>,
}

/// The snow round a place, on that place's tangent plane, for the renderer: `size` by `size`
/// cells of `cell_m`, row 0 northmost. Cell (i, j) is centred `(i + 0.5 - size / 2) * cell_m`
/// east and `(size / 2 - j - 0.5) * cell_m` north of `anchor` along `east` and `north`, and holds
/// how much of the ground below it the map has under snow, 0 (none) to 255 (all), sampled
/// straight down the anchor's up. A point P on the ground finds its cell by `(P - anchor) . east`
/// and `. north`.
#[derive(Clone, Debug, PartialEq)]
pub struct SnowWindow {
    /// The day of the map it came from.
    pub date: NaiveDate,
    /// ECEF, metres: the point on the ellipsoid at the window's centre.
    pub anchor: Vec3,
    /// Unit vectors east and north at the anchor, ECEF axes.
    pub east: Vec3,
    pub north: Vec3,
    pub cell_m: f64,
    pub size: usize,
    pub cells: Vec<u8>,
}

impl SnowWindow {
    /// The share of the window's cells with any snow, 0 to 1, for logs.
    pub fn snowy_share(&self) -> f64 {
        self.cells.iter().filter(|&&c| c > 0).count() as f64 / self.cells.len().max(1) as f64
    }
}

impl SnowMap {
    /// A map from its gzipped GeoTIFF's bytes.
    pub fn from_gz(date: NaiveDate, gz: Vec<u8>) -> Self {
        Self { date, gz }
    }

    /// The window `size` cells of `cell_m` across round the place at `lat`, `lon` (radians), or
    /// none south of the equator or off the grid. Inflates the map as far as the window's last row.
    pub fn window(
        &self,
        lat: f64,
        lon: f64,
        size: usize,
        cell_m: f64,
    ) -> Result<Option<SnowWindow>, WorldError> {
        let bad = |what| WorldError::SnowMap(what);
        if size == 0 || !cell_m.is_finite() || cell_m <= 0.0 || grid_position(lat, lon).is_none() {
            return Ok(None);
        }
        let anchor = to_ecef(lat, lon, 0.0);
        let [north, east, down] = ned_basis(lat, lon);
        let up = [-down[0], -down[1], -down[2]];
        // The local radius of curvature, Gaussian mean, for the drop from the plane to the ground.
        let s = lat.sin();
        let w = (1.0 - WGS84_E2 * s * s).sqrt();
        let radius = WGS84_A * (1.0 - WGS84_E2).sqrt() / (w * w);
        let half = size as f64 / 2.0;
        let offset = |index: usize| (index as f64 + 0.5 - half) * cell_m;
        // Each cell's place on the grid, or none where it falls off it or south of the equator.
        let mut places = Vec::with_capacity(size * size);
        for j in 0..size {
            let n = -offset(j);
            for i in 0..size {
                let e = offset(i);
                let level = radius * radius - e * e - n * n;
                let place = (level > 0.0).then(|| {
                    let drop = radius - level.sqrt();
                    let p = std::array::from_fn(|k| anchor[k] + e * east[k] + n * north[k] - drop * up[k]);
                    let g = from_ecef(p);
                    grid_position(g.lat, g.lon)
                });
                places.push(place.flatten());
            }
        }
        // The rows and columns of the map they need, a cell either side for interpolation.
        let (mut first_row, mut last_row, mut first_column, mut last_column) = (GRID, 0, GRID, 0);
        for &(column, row) in places.iter().flatten() {
            first_row = first_row.min((row - 1.0).max(0.0) as usize);
            last_row = last_row.max(((row + 1.0) as usize).min(GRID - 1));
            first_column = first_column.min((column - 1.0).max(0.0) as usize);
            last_column = last_column.max(((column + 1.0) as usize).min(GRID - 1));
        }
        if first_row > last_row {
            return Ok(None);
        }
        let width = last_column - first_column + 1;
        let mut held = vec![0u8; (last_row - first_row + 1) * width];
        let mut stream = cells(&self.gz)?;
        let mut row_bytes = vec![0u8; GRID];
        for row in 0..=last_row {
            stream.read_exact(&mut row_bytes).map_err(|_| bad("short map"))?;
            if row >= first_row {
                let at = (row - first_row) * width;
                held[at..at + width].copy_from_slice(&row_bytes[first_column..=last_column]);
            }
        }
        let code = |column: usize, row: usize| held[(row - first_row) * width + (column - first_column)];
        // Each window cell: the snow among the four map cells round its place, weighted by
        // nearness, over land alone (sea, sea ice and the off-grid corners say nothing of the
        // ground), so a snowfield's edge thins over a kilometre and a coast doesn't.
        let cells = places
            .iter()
            .map(|place| {
                let Some((column, row)) = *place else { return 0 };
                let (x, y) = (column - 0.5, row - 0.5);
                let (x0, y0) = (x.floor(), y.floor());
                let (fx, fy) = (x - x0, y - y0);
                let (mut snow, mut land) = (0.0, 0.0);
                for (dx, dy, weight) in [
                    (0, 0, (1.0 - fx) * (1.0 - fy)),
                    (1, 0, fx * (1.0 - fy)),
                    (0, 1, (1.0 - fx) * fy),
                    (1, 1, fx * fy),
                ] {
                    let (c, r) = (x0 as i64 + dx, y0 as i64 + dy);
                    let fits = |v: i64, first: usize, last: usize| v >= first as i64 && v <= last as i64;
                    if !fits(c, first_column, last_column) || !fits(r, first_row, last_row) {
                        continue;
                    }
                    match code(c as usize, r as usize) {
                        cell::SNOW => {
                            snow += weight;
                            land += weight;
                        }
                        cell::LAND => land += weight,
                        _ => {}
                    }
                }
                if land > 0.0 { (255.0 * snow / land).round() as u8 } else { 0 }
            })
            .collect();
        Ok(Some(SnowWindow { date: self.date, anchor, east, north, cell_m, size, cells }))
    }
}

/// A map's cells, row by row from the top, from its gzipped bytes, once its layout is checked as
/// the one NSIDC writes: the TIFF header, then each row uncompressed in order, then the tags,
/// which the header's offset to them must put just past the cells.
fn cells(gz: &[u8]) -> Result<GzDecoder<&[u8]>, WorldError> {
    let mut stream = GzDecoder::new(gz);
    let mut header = [0u8; 8];
    stream.read_exact(&mut header).map_err(|_| WorldError::SnowMap("short header"))?;
    let tags = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as u64;
    if header[..4] != *b"II*\0" || tags != 8 + (GRID * GRID) as u64 {
        return Err(WorldError::SnowMap("unexpected layout"));
    }
    Ok(stream)
}

/// The snow maps' folder under the cache root.
pub(crate) const CACHE_DIR: &str = "snow/ims1km";
/// The snow maps' cache size by default, 64 MiB: about 22 days' maps (m8-cache-bounds.md).
const DEFAULT_CACHE_BYTES: u64 = 64 << 20;

/// The day's maps over HTTPS, each kept under `cache_root/snow/ims1km/<year>/` as it came. The
/// folder is held to a size, oldest written first, as Terrarium's is: `VFS_SNOW_CACHE_MB`, or 64
/// MiB.
pub struct SnowSource {
    agent: ureq::Agent,
    cache: Option<PathBuf>,
    budget: Option<Arc<CacheBudget>>,
}

impl SnowSource {
    pub fn new(cache_root: Option<PathBuf>) -> Self {
        let limit = limit_in_mib(std::env::var("VFS_SNOW_CACHE_MB").ok().as_deref(), DEFAULT_CACHE_BYTES);
        Self::with_limit(cache_root, limit)
    }

    /// With the cache held to `limit` bytes.
    fn with_limit(cache_root: Option<PathBuf>, limit: u64) -> Self {
        let cache = cache_root.map(|root| root.join(CACHE_DIR));
        let budget = cache.as_ref().map(|c| CacheBudget::for_root(c.clone(), limit, "Snow map"));
        Self { agent: agent(), cache, budget }
    }

    /// The map for `date`, or for one of the three days before it when that day's isn't posted
    /// (yet, or ever: the archive has gaps), or none. Once a fetch fails, the days after it are
    /// looked for in the cache only, so a machine offline doesn't wait out each one's timeout.
    /// Blocking: call it off the main thread.
    pub fn map_for(&self, date: NaiveDate) -> Result<Option<SnowMap>, WorldError> {
        let mut failure = None;
        for back in 0..=DAYS_BACK {
            let Some(day) = date.checked_sub_days(chrono::Days::new(back)) else { break };
            match self.day(day, failure.is_none()) {
                Ok(Some(gz)) => return Ok(Some(SnowMap::from_gz(day, gz))),
                Ok(None) => {}
                // A day that failed to fetch may be cached all the same: look, and report the
                // failure only if none is.
                Err(e) => failure = failure.or(Some(e)),
            }
        }
        failure.map_or(Ok(None), Err)
    }

    /// The map for `date` from the cache, or, when `fetch`, from NSIDC; none when it isn't posted.
    fn day(&self, date: NaiveDate, fetch: bool) -> Result<Option<Vec<u8>>, WorldError> {
        let path = self.cache.as_ref().map(|cache| cache.join(date.year().to_string()).join(file_name(date)));
        if let Some(path) = &path
            && let Ok(bytes) = std::fs::read(path)
        {
            if cells(&bytes).is_ok() {
                return Ok(Some(bytes));
            }
            // Not a map: fetch it again.
            let _ = std::fs::remove_file(path);
        }
        if !fetch {
            return Ok(None);
        }
        let mut response = match self.agent.get(&url(date)).call() {
            Ok(response) => response,
            // Not posted: not yet, or a day missing from the archive. Never remembered, as a day
            // not yet posted will be.
            Err(ureq::Error::StatusCode(404)) => return Ok(None),
            Err(e) => return Err(WorldError::Fetch(format!("snow map: {e}"))),
        };
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MOST_BYTES)
            .read_to_vec()
            .map_err(|e| WorldError::Fetch(format!("snow map: {e}")))?;
        // Only a map is kept: never a page served in its place (Antigravity's review).
        cells(&bytes)?;
        if let Some(path) = path {
            self.keep(&path, &bytes);
        }
        Ok(Some(bytes))
    }

    /// Writes a map at `path` in the cache, and counts it against the budget.
    fn keep(&self, path: &Path, bytes: &[u8]) {
        if let Some(folder) = path.parent()
            && std::fs::create_dir_all(folder).is_ok()
        {
            // Write then rename, so a reader never sees half of it.
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let partial = path.with_extension(format!(
                "{}-{}.partial",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            if std::fs::write(&partial, bytes).is_ok() {
                if std::fs::rename(&partial, path).is_ok() {
                    if let Some(budget) = &self.budget {
                        budget.written(bytes.len() as u64);
                    }
                } else {
                    let _ = std::fs::remove_file(&partial);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "snow/tests.rs"]
mod tests;
