//! The seed: elevation and land cover for a first flight with no network, shipped in the layout
//! beside the cache and read as a read-only layer under it (m8-offline-seed.md). A reader looks in
//! the cache first, then the seed, then the network. A seed hit is returned as a cache hit is:
//! nothing is written to the cache and the cache's budget counts nothing. Nothing is ever written
//! into the seed, and a seed file that doesn't read is passed over to the network.
//!
//! Its files have the cache's own relative paths: `terrarium/<z>/<x>/<y>` and
//! `worldcover/v200/<square>/<name>`.

pub mod recipe;

use crate::error::WorldError;
use crate::landcover::{Cog, Header, Square, WorldCover};
use crate::tiles::TerrainTile;
use recipe::SeedFile;
use std::collections::HashSet;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// The seed's folder under the data folder.
pub const SEED_DIR: &str = "seed";

/// One source's part of the seed: Terrarium's or WorldCover's folder.
#[derive(Debug)]
pub(crate) struct SeedLayer {
    root: PathBuf,
    /// Begins its log lines: "elevation" or "land cover".
    what: &'static str,
    first_hit: AtomicBool,
    /// Files found damaged, each warned of once and not read again.
    damaged: Mutex<HashSet<PathBuf>>,
}

impl SeedLayer {
    pub(crate) fn new(root: PathBuf, what: &'static str) -> Self {
        Self { root, what, first_hit: AtomicBool::new(false), damaged: Mutex::default() }
    }

    /// A file's bytes, or `None` where the seed has no such file or it was found damaged.
    pub(crate) fn read(&self, relative: &Path) -> Option<Vec<u8>> {
        let path = self.root.join(relative);
        if self.damaged.lock().unwrap_or_else(|p| p.into_inner()).contains(&path) {
            return None;
        }
        std::fs::read(path).ok()
    }

    /// Notes that a file was used, logging the first use once so a run shows the seed was read.
    pub(crate) fn hit(&self, relative: &Path) {
        if !self.first_hit.swap(true, Ordering::Relaxed) {
            log::info!("{}: read from the seed ({})", self.what, self.root.join(relative).display());
        }
    }

    /// Notes that a file didn't read, warning once; it isn't read again. Returns whether this
    /// call warned.
    pub(crate) fn damaged(&self, relative: &Path, why: impl Display) -> bool {
        let path = self.root.join(relative);
        let first = self.damaged.lock().unwrap_or_else(|p| p.into_inner()).insert(path.clone());
        if first {
            log::warn!(
                "{}: a seed file is damaged and was passed over ({}): {why}",
                self.what,
                path.display()
            );
        }
        first
    }

    /// How many files were found damaged, so how many warnings there were.
    #[cfg(test)]
    pub(crate) fn warnings(&self) -> usize {
        self.damaged.lock().unwrap_or_else(|p| p.into_inner()).len()
    }

    /// Whether a file was used.
    #[cfg(test)]
    pub(crate) fn was_hit(&self) -> bool {
        self.first_hit.load(Ordering::Relaxed)
    }
}

/// Seed files from the network, for the seed's builder (`cargo xtask seed` and
/// `cargo xtask package`): each as the cache would keep it.
pub struct Network {
    agent: ureq::Agent,
    cover: WorldCover,
}

impl Default for Network {
    fn default() -> Self {
        Self { agent: crate::stream::agent(), cover: WorldCover::new(None) }
    }
}

impl Network {
    /// A square's header and layout, `None` where WorldCover has no map of it.
    pub fn header(&self, square: Square) -> Result<Option<(Vec<u8>, Cog)>, WorldError> {
        self.cover.network_header(square)
    }

    /// The bytes at `url`, or `length` of them from `start` when a range is given: a manifest's
    /// file by its URL and range.
    pub fn fetch(&self, url: &str, range: Option<(u64, u64)>) -> Result<Vec<u8>, WorldError> {
        let Some((start, length)) = range else { return crate::stream::download(&self.agent, url) };
        let last = start
            .checked_add(length)
            .and_then(|end| end.checked_sub(1))
            .filter(|_| length > 0)
            .ok_or(WorldError::Tile("seed: a range that is empty or overflows"))?;
        let mut response = self
            .agent
            .get(url)
            .header("Range", &format!("bytes={start}-{last}"))
            .call()
            .map_err(|e| WorldError::Fetch(e.to_string()))?;
        let bytes = response
            .body_mut()
            .with_config()
            .limit(length + 1)
            .read_to_vec()
            .map_err(|e| WorldError::Fetch(e.to_string()))?;
        if bytes.len() as u64 != length {
            return Err(WorldError::Fetch(format!("seed: {url} sent {} bytes, not {length}", bytes.len())));
        }
        Ok(bytes)
    }

    /// What the header `name` says of the file at `url`, without its body: how Terrarium says what
    /// a tile was made from.
    pub fn header_of(&self, url: &str, name: &str) -> Result<Option<String>, WorldError> {
        let response = self.agent.head(url).call().map_err(|e| WorldError::Fetch(e.to_string()))?;
        Ok(response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned))
    }

    /// A file's bytes. A block needs its square's layout.
    pub fn get(&self, file: SeedFile, layout: Option<&Cog>) -> Result<Vec<u8>, WorldError> {
        match file {
            SeedFile::Elevation(_) => crate::stream::download(&self.agent, &file.url()),
            SeedFile::Header(square) => Ok(self
                .header(square)?
                .ok_or(WorldError::Fetch(format!("land cover: {} has no map", square.name())))?
                .0),
            SeedFile::Absent(square) => match self.header(square)? {
                None => Ok(Vec::new()),
                Some(_) => Err(WorldError::Fetch(format!("land cover: {} has a map", square.name()))),
            },
            SeedFile::Block(square, block) => {
                let cog = layout.ok_or(WorldError::Tile("land cover: a block needs its square's layout"))?;
                self.cover.network_block(square, cog, block)
            }
        }
    }
}

/// Checks that a seed file's bytes read as its reader reads them: a tile decodes, a header holds
/// a layout, a marker is empty and a block inflates. A block needs its square's layout.
pub fn check(file: SeedFile, bytes: &[u8], layout: Option<&Cog>) -> Result<(), WorldError> {
    match file {
        SeedFile::Elevation(key) => TerrainTile::from_png(key, bytes).map(drop),
        SeedFile::Header(_) => match Cog::parse(bytes)? {
            Header::Cog(_) => Ok(()),
            Header::Short(_) => Err(WorldError::Tile("land cover: header cut short")),
        },
        SeedFile::Absent(_) if bytes.is_empty() => Ok(()),
        SeedFile::Absent(_) => Err(WorldError::Tile("land cover: a marker that isn't empty")),
        SeedFile::Block(_, _) => layout
            .ok_or(WorldError::Tile("land cover: a block needs its square's layout"))?
            .decode(bytes)
            .map(drop),
    }
}
