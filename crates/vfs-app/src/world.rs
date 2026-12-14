//! The streamed world the window shows: Terrarium elevation with the chosen airport's runways
//! patched in, published to the terrain renderer and the simulation.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use vfs_core::geodesy::destination;
use vfs_terrain::{Terrain, TerrainLink};
use vfs_world::airports::{Airport, find_airport};
use vfs_world::geoid::Geoid;
use vfs_world::tiles::{CONTACT_ZOOM, TileKey};
use vfs_world::{ElevationStream, SurfaceSnapshot, WorldTerrain};

use crate::data_status::{DataStatus, Source};

/// Contact tiles outrank anything the renderer asks for.
const CONTACT_PRIORITY: f32 = 1.0e9;
/// How far ahead along the track contact tiles are fetched.
const LOOKAHEAD_SECONDS: f64 = 30.0;

pub struct World {
    stream: ElevationStream,
    pub link: Arc<TerrainLink>,
    pub airport: Airport,
    /// Elevation tiles asked for but not yet resident, as of the last update.
    pub elevation_pending: usize,
    /// Which streamed data is missing, as of the last update (m8-data-status.md).
    pub data: DataStatus,
}

/// An airport from the table by ICAO code or name.
pub fn airport(query: &str) -> Result<Airport> {
    find_airport(query).with_context(|| format!("{query} is not in the airport table"))
}

impl World {
    /// The world around `airport`, with its runways patched into the surface.
    pub fn new(airport: Airport) -> Result<Self> {
        let geoid_path = assets().join("geoid-egm96-15.pgm");
        let geoid =
            Geoid::parse_pgm(&std::fs::read(&geoid_path).with_context(|| geoid_path.display().to_string())?)?;
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        surface.set_airport(&airport)?;
        let stream = ElevationStream::new(surface, crate::locations::get().cache.clone());
        let link = TerrainLink::new(stream.terrain());
        Ok(Self { stream, link, airport, elevation_pending: usize::MAX, data: DataStatus::default() })
    }

    /// Moves the world to `airport`: its runways replace the old ones on the same stream, and
    /// tiles already loaded stay.
    pub fn set_airport(&mut self, airport: Airport) -> Result<()> {
        self.stream.set_airport(&airport)?;
        self.airport = airport;
        Ok(())
    }

    /// Installs `layout`, generated for this airport from the streamed tiles, in place of its
    /// runways-only surface. A layout that doesn't validate leaves the surface as it was.
    pub fn install_pavement(&mut self, layout: &vfs_world::pavement::GeneratedPavement) -> Result<()> {
        self.stream.set_airport_generated(&self.airport, layout)?;
        Ok(())
    }

    /// The runway a flight starts on when none is named: runway 19 at Jackson Hole, else the
    /// airport's first.
    pub fn default_runway(&self) -> String {
        let runways = &self.airport.runways;
        runways.iter().find(|r| r.id == "19").or(runways.first()).map(|r| r.id.clone()).unwrap_or_default()
    }

    pub fn terrain(&self) -> Arc<WorldTerrain> {
        self.stream.terrain()
    }

    /// Passes the renderer's elevation requests to the stream, ahead of them the contact tiles
    /// around `aircraft` (latitude, longitude, track, all radians, and ground speed in m/s), with
    /// `ground` besides (the buildings', `Scenery::ground`), and publishes what arrived.
    pub fn update(&mut self, aircraft: Option<[f64; 4]>, ground: &[(TileKey, f32)]) {
        let mut wanted = self.link.take_wanted();
        wanted.extend_from_slice(ground);
        if let Some([lat, lon, track, ground_speed]) = aircraft {
            let [ahead_lat, ahead_lon] = destination(lat, lon, track, ground_speed * LOOKAHEAD_SECONDS);
            wanted.extend(contact_tiles(lat, lon).chain(contact_tiles(ahead_lat, ahead_lon)));
        }
        self.elevation_pending = self.stream.want(wanted);
        self.stream.pump();
        // Imagery and land cover as the terrain's last frame found them.
        let now = Instant::now();
        let (elevation, error) = self.stream.failing();
        self.data.update(Source::Elevation, elevation, error, now);
        let failing = self.link.failing();
        self.data.update(Source::Imagery, failing.imagery, failing.imagery_error.as_deref(), now);
        self.data.update(Source::LandCover, failing.cover, failing.cover_error.as_deref(), now);
    }

    pub fn settled(&self) -> bool {
        self.elevation_pending == 0 && self.link.pending() == 0
    }
}

/// The contact-zoom tile under a point and its eight neighbours.
fn contact_tiles(lat: f64, lon: f64) -> impl Iterator<Item = (TileKey, f32)> {
    let centre = TileKey::at(lat, lon, CONTACT_ZOOM).ok();
    let n = 1_i64 << CONTACT_ZOOM;
    centre.into_iter().flat_map(move |c| {
        (-1..=1).flat_map(move |dy| {
            (-1..=1).filter_map(move |dx| {
                let x = (i64::from(c.x) + dx).rem_euclid(n) as u32;
                let y = u32::try_from(i64::from(c.y) + dy).ok()?;
                Some((TileKey::new(CONTACT_ZOOM, x, y).ok()?, CONTACT_PRIORITY))
            })
        })
    })
}

/// The terrain pass, its land cover cached and its detail materials found where
/// `crate::locations` says.
pub fn terrain(gpu: &vfs_render::Gpu, layout: &wgpu::BindGroupLayout, link: Arc<TerrainLink>) -> Terrain {
    let locations = crate::locations::get();
    Terrain::new(gpu, layout, link, locations.cache.clone(), locations.assets.as_deref())
}

/// Bundled data (`crate::locations`).
fn assets() -> PathBuf {
    crate::locations::get().data.clone()
}
