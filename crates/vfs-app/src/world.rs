//! The streamed world the window shows: Terrarium elevation with Jackson Hole's runways patched
//! in, published to the terrain renderer and, later, the simulation.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use vfs_terrain::TerrainLink;
use vfs_world::airports::find_airport;
use vfs_world::geoid::Geoid;
use vfs_world::{ElevationStream, SurfaceSnapshot};

pub struct World {
    stream: ElevationStream,
    pub link: Arc<TerrainLink>,
    /// Elevation tiles asked for but not yet resident, as of the last update.
    pub elevation_pending: usize,
}

impl World {
    pub fn new() -> Result<Self> {
        let geoid_path = assets().join("geoid-egm96-15.pgm");
        let geoid =
            Geoid::parse_pgm(&std::fs::read(&geoid_path).with_context(|| geoid_path.display().to_string())?)?;
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        for runway in &find_airport("KJAC").context("KJAC is missing from the airport table")?.runways {
            surface.patch_runway(runway)?;
        }
        let cache = std::env::var_os("VFS_CACHE").map(PathBuf::from);
        let stream = ElevationStream::new(surface, cache);
        let link = TerrainLink::new(stream.terrain());
        Ok(Self { stream, link, elevation_pending: usize::MAX })
    }

    /// Passes the renderer's elevation requests to the stream and publishes what arrived.
    pub fn update(&mut self) {
        self.elevation_pending = self.stream.want(self.link.take_wanted());
        self.stream.pump();
    }

    pub fn settled(&self) -> bool {
        self.elevation_pending == 0 && self.link.pending() == 0
    }
}

/// Bundled data: `VFS_ASSETS` if set, else the repository's `public/assets`.
fn assets() -> PathBuf {
    std::env::var_os("VFS_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets")))
}
