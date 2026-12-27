//! Buildings around the airport and along the route: OpenFreeMap tiles streamed into the scenery
//! mesher.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use vfs_core::geodesy::{Geodetic, to_ecef};
use vfs_render::glam::DVec3;
use vfs_scenery::{ExclusionPolygon, SceneryLink};
use vfs_world::airports::Airport;
use vfs_world::tiles::{CONTACT_ZOOM, TileKey};
use vfs_world::vector::{
    FAR_SEA_ZOOM, RouteWindow, VECTOR_ZOOM, VectorConfig, VectorError, VectorRegion, VectorStream,
};
use vfs_world::{WaterFloors, WorldTerrain};

use crate::data_status::{DataStatus, Source};
use crate::pavement::PavementLoad;

/// The vector tile stream and the mesher it feeds. The region starts round the airport and follows
/// the aircraft once it flies off (buildings-along-the-route.md). The stream fetches, caches and
/// decodes on its own worker; the mesher builds on another.
pub struct Scenery {
    stream: VectorStream,
    pub link: Arc<SceneryLink>,
    region: VectorRegion,
    /// The last error handing tiles to the mesher, so it is logged once rather than every frame.
    refused: Option<String>,
    /// Whether this region has taken OpenFreeMap's newer planet, which it does once (`update`).
    refreshed: bool,
    /// The updates in a row, and since when, that no ground has been arriving.
    ground_idle: (usize, Option<Instant>),
    /// The elevation the region's buildings stand on ([`Scenery::ground`]).
    ground: Vec<(TileKey, f32)>,
}

/// The ground has settled once nothing has arrived for three updates and 0.8 s, the captures' own
/// rule, so a frame's gap between one level of elevation and the next doesn't count.
const GROUND_IDLE_UPDATES: usize = 3;
const GROUND_IDLE_FOR: Duration = Duration::from_millis(800);
/// How much the elevation under the buildings is wanted: behind every node the camera draws, whose
/// priority is its size in pixels (vfs-terrain's, 3.5 to 7 for a drawn node), and ahead of the
/// ground only shadows want (0.5).
const GROUND_PRIORITY: f32 = 1.0;

impl Scenery {
    /// The buildings around `airport`, or `None` when there is no cache (`crate::locations`;
    /// `VFS_CACHE` in a checkout): OpenFreeMap tiles are only fetched where they can be cached.
    /// Its drawn water goes to `floors`, which the terrain holds its ground under.
    pub fn new(
        terrain: Arc<WorldTerrain>,
        floors: Arc<WaterFloors>,
        airport: &Airport,
    ) -> Result<Option<Self>> {
        let Some(cache) = crate::locations::get().cache.clone() else {
            log::warn!("no buildings: set VFS_CACHE so OpenFreeMap tiles can be cached");
            return Ok(None);
        };
        let region = region(airport)?;
        let stream = VectorStream::new(VectorConfig::public(cache, region.clone())?)?;
        log::info!("buildings: {}", vfs_world::vector::ATTRIBUTION);
        let link = SceneryLink::with_floors(terrain, floors)?;
        link.set_near(near(&region))?;
        let ground = ground_under(&region);
        Ok(Some(Self {
            stream,
            link,
            region,
            refused: None,
            refreshed: false,
            ground_idle: (0, None),
            ground,
        }))
    }

    /// Moves the region to `airport`'s own. The old region's buildings go at once.
    pub fn set_airport(&mut self, airport: &Airport) -> Result<()> {
        self.region = region(airport)?;
        self.stream.set_region(self.region.clone());
        self.link.want([])?;
        self.link.set_near(near(&self.region))?;
        self.ground = ground_under(&self.region);
        self.refreshed = false;
        Ok(())
    }

    /// The elevation the buildings stand on, to ask for with the terrain's (`World::update`): the
    /// contact-zoom tile under each of the region's own tiles and those round them, as the mesher
    /// samples the ground at the contact zoom and reads across a tile's edge into the next. Only
    /// what the terrain asked for used to arrive, so the tiles it drew coarser, a few kilometres
    /// off, stood on whatever finer ground earlier frames had happened to ask for, which differed
    /// run to run, and a tile waiting for its own ground waited for ground no one had asked for.
    pub fn ground(&self) -> &[(TileKey, f32)] {
        &self.ground
    }

    /// Replaces the active OSM building exclusion footprints on the scenery mesher.
    pub fn set_exclusions(&self, exclusions: Vec<ExclusionPolygon>) -> Result<()> {
        self.link.set_exclusions(exclusions)?;
        Ok(())
    }

    /// Sets the calendar day of the year (0 to 365, Jan 1 = 0) for seasonal tree foliage.
    /// Applies on the next frame without rebuilding any tiles.
    pub fn set_day_of_year(&self, day: f32) {
        self.link.set_day_of_year(day);
    }

    /// Moves the region along the aircraft's `track` (radians from true north) once it has flown
    /// off it, at `ground_speed` (metres a second). Asks for the region's tiles nearest the aircraft
    /// first, and hands the mesher every tile that has arrived. The mesher builds nearest the aircraft first, and when its GPU budget is full the
    /// buildings pass drops the farthest tiles to make room for nearer ones. `ground_arriving`:
    /// whether the world is still fetching or building ground, so the mesher waits to build tiles
    /// on ground that may yet refine. `pavement`: a layout being generated from the region's tiles,
    /// whose tiles are asked for ahead of the buildings' and offered to it as they come. `data`:
    /// the world's streamed-data status, which this updates with the buildings' failing tiles.
    pub fn update(
        &mut self,
        aircraft: Geodetic,
        track: f64,
        ground_speed: f64,
        ground_arriving: bool,
        mut pavement: Option<&mut PavementLoad>,
        data: &mut DataStatus,
    ) {
        self.ground_idle = if ground_arriving {
            (0, None)
        } else {
            (self.ground_idle.0 + 1, Some(self.ground_idle.1.unwrap_or_else(Instant::now)))
        };
        let settled = self.ground_idle.0 >= GROUND_IDLE_UPDATES
            && self.ground_idle.1.is_some_and(|since| since.elapsed() >= GROUND_IDLE_FOR);
        self.link.set_ground_settling(!settled);
        let Geodetic { lat, lon, altitude } = aircraft;
        if let Err(error) = self.link.set_focus(DVec3::from(to_ecef(lat, lon, altitude))) {
            log::warn!("buildings: {error}");
        }
        self.follow(lat, lon, track, ground_speed, pavement.as_deref());
        let keys = self.region.keys();
        let here = TileKey::at(lat, lon, VECTOR_ZOOM).ok();
        let mut wanted: Vec<_> =
            keys.iter().map(|&key| (key, here.map_or(0.0, |here| -tiles_apart(here, key)))).collect();
        if let Some(load) = pavement.as_deref() {
            wanted.extend(load.wanted().iter().map(|&key| (key, crate::pavement::PRIORITY)));
        }
        self.stream.want(wanted.iter().copied());
        for arrival in self.stream.poll() {
            if let Some(load) = pavement.as_deref_mut() {
                match &arrival.result {
                    Ok(tile) => load.offer(tile),
                    Err(error) => load.failed(arrival.key, error),
                }
            }
            let Err(error) = arrival.result else {
                continue;
            };
            // The cache's planet has been replaced on OpenFreeMap, and a tile it lacks can't be
            // filled from it: a new airport's, or the far sea's. Take the newer planet for the
            // whole region, once, so its tiles stay of one planet; the hour's request budget
            // counts the download again.
            if matches!(error, VectorError::SourceGenerationChanged) && !self.refreshed {
                log::info!("buildings: OpenFreeMap has a newer planet; loading the region from it");
                self.refreshed = true;
                self.stream.refresh_source();
                if let Some(load) = pavement.as_deref_mut() {
                    load.restart();
                }
                // Asked for again at once, so the region shows as loading, not as settled with
                // nothing in it (Antigravity's review).
                self.stream.want(wanted.iter().copied());
                break;
            }
            // At debug: `data` says once when buildings are missing (m8-data-status-2.md).
            log::debug!("vector tile {}/{}/{}: {error}", arrival.key.z, arrival.key.x, arrival.key.y);
        }
        // The area's tiles resident before the layout was asked for come from the stream's store.
        if let Some(load) = pavement {
            for key in load.untaken() {
                if let Some(tile) = self.stream.tile(key) {
                    load.offer(&tile);
                }
            }
        }
        let tiles: Vec<_> = keys.iter().filter_map(|&key| self.stream.tile(key)).collect();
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
        let stream = self.stream.status();
        data.update(Source::Buildings, stream.failing, stream.last_error.as_deref(), Instant::now());
    }

    /// Moves the region once the look-ahead point has left it (`RouteWindow`): to the 7 by 7 round
    /// the tile two widths ahead and its far sea, and the pavement area while its layout still
    /// wants tiles. What both regions hold stays, and only the far sea is built again.
    fn follow(&mut self, lat: f64, lon: f64, track: f64, ground_speed: f64, pavement: Option<&PavementLoad>) {
        let Some(centre) = RouteWindow::moved(&self.region, lat, lon, track, ground_speed) else {
            return;
        };
        let wanted = pavement.map_or(&[][..], PavementLoad::wanted);
        let region = VectorRegion::route(centre)
            .and_then(|window| VectorRegion::new(window.keys().iter().chain(wanted).copied()));
        let region = match region {
            Ok(region) => region,
            Err(error) => {
                log::warn!("buildings: the area did not move to {}: {error}", centre.name());
                return;
            }
        };
        let new = region.keys().difference(self.region.keys()).count();
        log::info!("buildings: area moved to {} ({new} tiles new)", centre.name());
        self.stream.move_region(region.clone());
        if let Err(error) = self.link.set_near(near(&region)) {
            log::warn!("buildings: {error}");
        }
        self.ground = ground_under(&region);
        self.region = region;
    }

    /// One line for the developer overlay: progress, and the attribution OpenStreetMap requires.
    pub fn summary(&self) -> String {
        let (stream, built) = (self.stream.status(), self.link.status());
        let mut line = format!(
            "Buildings: {} of {} tiles loaded, {} drawn ({} far off) in {:.1} MiB, {} streetlamps, {} trees",
            stream.resident_tiles,
            self.region.keys().len(),
            built.gpu_tiles,
            built.far_tiles,
            built.gpu_bytes as f64 / f64::from(1 << 20),
            built.lamps,
            built.trees,
        );
        let waiting = built.deferred_tiles + stream.no_room;
        if waiting > 0 {
            line += &format!(", {waiting} farther ones waiting for room");
        }
        if let Some(error) = stream.last_error.or(built.cpu_error).or(built.gpu_error) {
            line += &format!(". {error}");
        }
        line + "\n" + vfs_world::vector::ATTRIBUTION
    }

    /// What keeps it from settling, for a capture's log: tiles queued or on their way, tiles
    /// waiting to be meshed, and how many builds the mesher has made and thrown away (the ground
    /// changing under them).
    pub fn pending(&self) -> String {
        let (stream, built) = (self.stream.status(), self.link.status());
        format!(
            "{} vector tiles queued{}, {} meshing ({} built, {} thrown away){}",
            stream.queued,
            if stream.in_flight { " and one on its way" } else { "" },
            built.pending,
            built.builds,
            built.discarded,
            stream.last_error.map(|error| format!(". Last error: {error}")).unwrap_or_default()
        )
    }

    /// Whether every tile of the region has arrived or failed, and the mesher has nothing left.
    pub fn settled(&self) -> bool {
        let stream = self.stream.status();
        stream.queued == 0 && !stream.in_flight && self.link.status().pending == 0
    }
}

/// The nine by nine vector tiles around the airport, about 16 km across at Jackson Hole, and the
/// three by three far-sea tiles round them for the open sea beyond (docs/design/far-ocean.md).
/// At an airport without a bake, also any of its pavement's area (`pavement::area`) outside them.
fn region(airport: &Airport) -> Result<VectorRegion> {
    let around = VectorRegion::around_with_far_sea(TileKey::at(airport.lat, airport.lon, VECTOR_ZOOM)?)?;
    let outside: Vec<TileKey> = match vfs_world::pavement::area(airport) {
        Ok(area) if !vfs_world::pavement::has_bake(airport) => {
            area.into_iter().filter(|key| !around.keys().contains(key)).collect()
        }
        _ => Vec::new(),
    };
    if outside.is_empty() {
        return Ok(around);
    }
    Ok(VectorRegion::new(around.keys().iter().copied().chain(outside))?)
}

/// The contact-zoom elevation tiles under the region's own tiles and the ring round them, once each.
fn ground_under(region: &VectorRegion) -> Vec<(TileKey, f32)> {
    debug_assert_eq!(VECTOR_ZOOM, CONTACT_ZOOM);
    let keys: BTreeSet<TileKey> =
        near(region).flat_map(|key| std::iter::once(key).chain(key.neighbours())).collect();
    keys.into_iter().map(|key| (key, GROUND_PRIORITY)).collect()
}

/// The region's own z14 tiles, whose sea the far-sea tiles leave to them.
fn near(region: &VectorRegion) -> impl Iterator<Item = TileKey> + '_ {
    region.keys().iter().copied().filter(|k| k.z == VECTOR_ZOOM)
}

/// Distance between two tiles' middles in z14 tile widths, with X wrapping at the dateline: a
/// far-sea tile is as near as its middle, so the open sea under an aircraft out over it comes
/// before the far side of the airport.
fn tiles_apart(a: TileKey, b: TileKey) -> f32 {
    debug_assert!(a.z <= VECTOR_ZOOM && b.z <= VECTOR_ZOOM && b.z.min(a.z) >= FAR_SEA_ZOOM);
    let middle = |k: TileKey| {
        let n = f64::from(1_u32 << k.z);
        ((f64::from(k.x) + 0.5) / n, (f64::from(k.y) + 0.5) / n)
    };
    let ((ax, ay), (bx, by)) = (middle(a), middle(b));
    let dx = (ax - bx).rem_euclid(1.0);
    (dx.min(1.0 - dx).hypot(ay - by) * f64::from(1_u32 << VECTOR_ZOOM)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The buildings' ground is the contact-zoom tiles under the nine by nine region and the ring
    /// round it, eleven by eleven, and none of the far sea's.
    #[test]
    fn the_buildings_ask_for_the_ground_under_their_region_and_round_it() {
        let centre = TileKey { z: VECTOR_ZOOM, x: 4955, y: 6060 };
        let region = VectorRegion::around_with_far_sea(centre).unwrap();
        let ground = ground_under(&region);
        assert_eq!(ground.len(), 121);
        assert!(ground.iter().all(|&(k, p)| k.z == CONTACT_ZOOM && p == GROUND_PRIORITY));
        assert!(ground.iter().all(|(k, _)| k.x.abs_diff(centre.x) <= 5 && k.y.abs_diff(centre.y) <= 5));
        assert!(ground.iter().any(|(k, _)| (k.x, k.y) == (centre.x - 5, centre.y + 5)));
    }

    /// The region takes in an airport's pavement area. At KBOS, the bench's other airport, the area
    /// lies inside the nine by nine, so its region, and the buildings its captures draw, are as
    /// they were. KJAC keeps its bake and its region.
    #[test]
    fn the_region_takes_in_the_pavement_area() {
        for icao in ["KJAC", "KBOS", "KJFK", "KLAX", "EGLL", "RJTT"] {
            let airport = crate::world::airport(icao).unwrap();
            let centre = TileKey::at(airport.lat, airport.lon, VECTOR_ZOOM).unwrap();
            let around = VectorRegion::around_with_far_sea(centre).unwrap();
            let region = region(&airport).unwrap();
            let area = vfs_world::pavement::area(&airport).unwrap();
            let outside = area.iter().filter(|k| !around.keys().contains(k)).count();
            println!("{icao}: {} area tiles, {outside} outside the nine by nine", area.len());
            assert!(around.keys().iter().all(|k| region.keys().contains(k)));
            if icao == "KJAC" {
                assert_eq!(region.keys(), around.keys());
                continue;
            }
            assert!(area.iter().all(|k| region.keys().contains(k)), "{icao}");
            assert_eq!(region.keys().len(), around.keys().len() + outside);
        }
        let kbos = crate::world::airport("KBOS").unwrap();
        let centre = TileKey::at(kbos.lat, kbos.lon, VECTOR_ZOOM).unwrap();
        assert_eq!(
            region(&kbos).unwrap().fingerprint(),
            VectorRegion::around_with_far_sea(centre).unwrap().fingerprint()
        );
    }

    /// buildings-along-the-route.md, gate 13(b) on the region a flight starts with, the pavement
    /// area included: below 15 m/s, anywhere in it and on any track, it never moves. And at speed,
    /// 3 tiles beyond its edge, it does, round the tile 2 ahead.
    #[test]
    fn taxiing_anywhere_in_the_airports_region_never_moves_it() {
        use vfs_world::tiles::inverse_mercator_v;
        let n = f64::from(1_u32 << VECTOR_ZOOM);
        let at = |x: f64, y: f64| {
            (inverse_mercator_v(y / n), x / n * std::f64::consts::TAU - std::f64::consts::PI)
        };
        for icao in ["KJAC", "KBOS", "KJFK", "KLAX", "EGLL", "RJTT"] {
            let airport = crate::world::airport(icao).unwrap();
            let region = region(&airport).unwrap();
            for key in near(&region) {
                let (lat, lon) = at(f64::from(key.x) + 0.5, f64::from(key.y) + 0.5);
                for degrees in (0..360).step_by(30) {
                    let track = f64::from(degrees).to_radians();
                    assert_eq!(RouteWindow::moved(&region, lat, lon, track, 14.0), None, "{icao}");
                }
            }
            let east = near(&region).map(|k| k.x).max().unwrap();
            let middle = TileKey::at(airport.lat, airport.lon, VECTOR_ZOOM).unwrap();
            let (lat, lon) = at(f64::from(east) - 1.5, f64::from(middle.y) + 0.5);
            let moved = RouteWindow::moved(&region, lat, lon, std::f64::consts::FRAC_PI_2, 40.0);
            assert_eq!(moved, Some(TileKey { x: east, ..middle }), "{icao}");
        }
    }

    #[test]
    fn nearer_tiles_come_first_across_the_dateline() {
        let key = |x, y| TileKey { z: VECTOR_ZOOM, x, y };
        let last = (1 << VECTOR_ZOOM) - 1;
        assert_eq!(tiles_apart(key(0, 10), key(0, 10)), 0.0);
        assert_eq!(tiles_apart(key(0, 10), key(last, 10)), 1.0);
        assert_eq!(tiles_apart(key(3, 10), key(0, 14)), 5.0);
        // A far-sea tile's middle is the corner of z14 tiles eight in from its own corner.
        let far = TileKey { z: FAR_SEA_ZOOM, x: 0, y: 1 };
        assert!((tiles_apart(key(8, 24), far) - 0.5_f32.hypot(0.5)).abs() < 1e-6);
        assert!((tiles_apart(key(last, 23), far) - 8.5_f32.hypot(0.5)).abs() < 1e-4);
    }
}
