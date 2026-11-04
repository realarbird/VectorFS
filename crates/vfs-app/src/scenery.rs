//! Buildings around the airport: OpenFreeMap tiles streamed into the scenery mesher.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use vfs_scenery::SceneryLink;
use vfs_world::WorldTerrain;
use vfs_world::airports::Airport;
use vfs_world::tiles::TileKey;
use vfs_world::vector::{VECTOR_ZOOM, VectorConfig, VectorRegion, VectorStream};

/// The vector tile stream for the airport's region and the mesher it feeds. The stream fetches,
/// caches and decodes on its own worker; the mesher builds on another.
pub struct Scenery {
    stream: VectorStream,
    pub link: Arc<SceneryLink>,
    region: VectorRegion,
    /// The last error handing tiles to the mesher, so it is logged once rather than every frame.
    refused: Option<String>,
    /// Tiles further from the aircraft than this, in tile widths, are not drawn. It shrinks while
    /// the buildings pass reports its GPU budget full, so the nearest buildings are the ones kept.
    radius: f32,
}

/// Enough to draw every tile of the nine by nine region from its centre.
const FULL_RADIUS: f32 = 6.0;
/// The aircraft's tile and its eight neighbours are always drawn.
const LEAST_RADIUS: f32 = 1.5;

impl Scenery {
    /// The buildings around `airport`, or `None` when `VFS_CACHE` is unset: OpenFreeMap tiles are
    /// only fetched where they can be cached.
    pub fn new(terrain: Arc<WorldTerrain>, airport: &Airport) -> Result<Option<Self>> {
        let Some(cache) = std::env::var_os("VFS_CACHE").map(PathBuf::from) else {
            log::warn!("no buildings: set VFS_CACHE so OpenFreeMap tiles can be cached");
            return Ok(None);
        };
        let region = region(airport)?;
        let stream = VectorStream::new(VectorConfig::public(cache, region.clone())?)?;
        log::info!("buildings: {}", vfs_world::vector::ATTRIBUTION);
        Ok(Some(Self {
            stream,
            link: SceneryLink::new(terrain)?,
            region,
            refused: None,
            radius: FULL_RADIUS,
        }))
    }

    /// Moves the region to `airport`. The old region's buildings go at once.
    pub fn set_airport(&mut self, airport: &Airport) -> Result<()> {
        self.region = region(airport)?;
        self.stream.set_region(self.region.clone());
        self.radius = FULL_RADIUS;
        self.link.want([])?;
        Ok(())
    }

    /// Asks for the region's tiles nearest the aircraft (latitude and longitude, radians) first,
    /// and hands the mesher every tile that has arrived within the drawn radius.
    pub fn update(&mut self, lat: f64, lon: f64) {
        let radius = shrunk(self.radius, self.link.status().gpu_error.as_deref());
        if radius < self.radius {
            log::info!("buildings: GPU budget full; drawing tiles within {radius} of the aircraft");
            self.radius = radius;
        }
        let keys = self.region.keys();
        let here = TileKey::at(lat, lon, VECTOR_ZOOM).ok();
        self.stream.want(keys.iter().map(|&key| (key, here.map_or(0.0, |here| -tiles_apart(here, key)))));
        for arrival in self.stream.poll() {
            if let Err(error) = arrival.result {
                log::warn!("vector tile {}/{}/{}: {error}", arrival.key.z, arrival.key.x, arrival.key.y);
            }
        }
        let tiles: Vec<_> = keys
            .iter()
            .filter(|&&key| here.is_none_or(|here| tiles_apart(here, key) <= self.radius))
            .filter_map(|&key| self.stream.tile(key))
            .collect();
        match self.link.want(tiles) {
            Ok(()) => self.refused = None,
            Err(error) => {
                let error = error.to_string();
                if self.refused.as_ref() != Some(&error) {
                    log::warn!("buildings: {error}");
                    self.refused = Some(error);
                }
            }
        }
    }

    /// One line for the developer overlay: progress, and the attribution OpenStreetMap requires.
    pub fn summary(&self) -> String {
        let (stream, built) = (self.stream.status(), self.link.status());
        let mut line = format!(
            "Buildings: {} of {} tiles loaded, {} drawn in {:.1} MiB",
            stream.resident_tiles,
            self.region.keys().len(),
            built.gpu_tiles,
            built.gpu_bytes as f64 / f64::from(1 << 20),
        );
        if let Some(error) = stream.last_error.or(built.cpu_error).or(built.gpu_error) {
            line += &format!(". {error}");
        }
        line + "\n" + vfs_world::vector::ATTRIBUTION
    }

    /// Whether every tile of the region has arrived or failed, and the mesher has nothing left.
    pub fn settled(&self) -> bool {
        let stream = self.stream.status();
        stream.queued == 0 && !stream.in_flight && self.link.status().pending == 0
    }
}

/// The drawn radius after the buildings pass reports `gpu_error`. The pass reports a full budget
/// afresh only after the wanted set changes, so each report shrinks the radius once.
fn shrunk(radius: f32, gpu_error: Option<&str>) -> f32 {
    if gpu_error.is_some_and(|error| error.contains("budget")) {
        (radius - 1.0).max(LEAST_RADIUS)
    } else {
        radius
    }
}

/// The nine by nine vector tiles around the airport, about 16 km across at Jackson Hole.
fn region(airport: &Airport) -> Result<VectorRegion> {
    Ok(VectorRegion::around(TileKey::at(airport.lat, airport.lon, VECTOR_ZOOM)?)?)
}

/// Distance between two tiles of one zoom in tile widths, with X wrapping at the dateline.
fn tiles_apart(a: TileKey, b: TileKey) -> f32 {
    let n = 1_i64 << a.z;
    let dx = (i64::from(a.x) - i64::from(b.x)).rem_euclid(n);
    let dx = dx.min(n - dx) as f32;
    let dy = (i64::from(a.y) - i64::from(b.y)) as f32;
    dx.hypot(dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearer_tiles_come_first_across_the_dateline() {
        let key = |x, y| TileKey { z: VECTOR_ZOOM, x, y };
        let last = (1 << VECTOR_ZOOM) - 1;
        assert_eq!(tiles_apart(key(0, 10), key(0, 10)), 0.0);
        assert_eq!(tiles_apart(key(0, 10), key(last, 10)), 1.0);
        assert_eq!(tiles_apart(key(3, 10), key(0, 14)), 5.0);
    }

    #[test]
    fn a_full_gpu_budget_shrinks_the_drawn_radius_to_the_aircraft_and_its_neighbours() {
        let full = Some("Scenery GPU budget exceeded; reduce the wanted tile set");
        assert_eq!(shrunk(FULL_RADIUS, None), FULL_RADIUS);
        assert_eq!(shrunk(FULL_RADIUS, Some("invalid building geometry: vector tile key")), FULL_RADIUS);
        assert_eq!(shrunk(FULL_RADIUS, full), FULL_RADIUS - 1.0);
        let mut radius = FULL_RADIUS;
        for _ in 0..10 {
            radius = shrunk(radius, full);
        }
        assert_eq!(radius, LEAST_RADIUS);
        let corner = TileKey { z: VECTOR_ZOOM, x: 11, y: 11 };
        assert!(tiles_apart(TileKey { z: VECTOR_ZOOM, x: 10, y: 10 }, corner) <= LEAST_RADIUS);
    }
}
