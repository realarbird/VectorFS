//! Elevation tiles in the far north, each with what it was made from
//! (docs/design/m8-arctic-terrain.md).
//!
//! The server names a tile's surveys in a header of its reply. That's kept in the cache beside the
//! tile, as `<y>.from`, and a cached tile without it counts as not cached. A tile ArcticDEM shares
//! with another survey needs its zoom 9 tile and its four neighbors too. Until all of them are here
//! it has failed, as one that can't be fetched has: it's never made some other way meanwhile, so
//! its heights don't depend on what came first.
use super::cache::CacheBudget;
use super::{Get, TileSource, ancestor, keep, load, tile_path};
use crate::arctic::{Answer, Fetched, PLAIN_ZOOM, Sources, possible};
use crate::error::WorldError;
use crate::geoid::Geoid;
use crate::seed::SeedLayer;
use crate::tiles::{CONTACT_ZOOM, TerrainTile, TileKey};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// The header that names a tile's sources.
const SOURCES: &str = "x-amz-meta-x-imagery-sources";
/// Zoom 9 tiles held, a quarter of a megabyte each: more than a view crosses.
const PLAINS: usize = 16;
/// Neighbors' answers held, some 30 KB each and 100 KB at most.
const ANSWERS: usize = 512;

/// What the server says to one tile's URL.
pub(super) struct Reply {
    pub bytes: Vec<u8>,
    /// What it was made from, if the reply says.
    pub sources: Option<String>,
}

/// A tile's reply over HTTPS.
pub(super) fn ask(agent: &ureq::Agent, url: &str) -> Result<Reply, WorldError> {
    let mut response = super::reply(agent, url)?;
    let sources = response.headers().get(SOURCES).and_then(|v| v.to_str().ok()).map(str::to_owned);
    Ok(Reply { bytes: super::body(&mut response)?, sources })
}

type Ask = dyn Fn(&str) -> Result<Reply, WorldError> + Send + Sync;

/// Terrarium's tiles, the far north's at their heights over the sea.
pub(super) struct Elevation {
    source: TileSource,
    geoid: Arc<Geoid>,
    budget: Option<Arc<CacheBudget>>,
    seed: Option<SeedLayer>,
    ask: Box<Ask>,
    plains: Memory<Arc<TerrainTile>>,
    /// `None` for a tile the server hasn't got.
    answers: Memory<Option<Arc<Answer>>>,
    turns: Turns,
    warned: AtomicBool,
}

impl Elevation {
    pub fn new(
        source: TileSource,
        geoid: Arc<Geoid>,
        ask: impl Fn(&str) -> Result<Reply, WorldError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            budget: source.budget(),
            seed: source.seed.clone().map(|root| SeedLayer::new(root, "elevation")),
            source,
            geoid,
            ask: Box::new(ask),
            plains: Memory::new(PLAINS),
            answers: Memory::new(ANSWERS),
            turns: Turns::default(),
            warned: AtomicBool::new(false),
        }
    }

    pub fn load(&self, key: TileKey) -> Result<TerrainTile, WorldError> {
        if !possible(key) {
            return match self.ordinary(key) {
                Err(WorldError::NoGround) if key.z == CONTACT_ZOOM => self.made_from_above(key),
                tile => tile,
            };
        }
        let fetched = self.fetched(key)?;
        if !fetched.sources.shared() {
            return fetched.over_the_sea(&self.geoid, None, &[None, None, None, None]);
        }
        let over = self.plain(key)?;
        let mut beside = [None, None, None, None];
        for (theirs, neighbor) in beside.iter_mut().zip(sides(key)) {
            if let Some(neighbor) = neighbor.filter(|&key| possible(key)) {
                *theirs = self.answer(neighbor)?;
            }
        }
        fetched.over_the_sea(&self.geoid, Some(&over), &beside)
    }

    /// A tile that can't hold any of ArcticDEM, as it always was.
    fn ordinary(&self, key: TileKey) -> Result<TerrainTile, WorldError> {
        let _turn = self.turns.take(key);
        let get: &Get<'_> = &|url| Ok((self.ask)(url)?.bytes);
        load(
            &self.source,
            key,
            self.budget.as_deref(),
            self.seed.as_ref(),
            &TerrainTile::from_png_mended,
            get,
        )
    }

    /// A tile the server has with no ground in it, from the tile over it, mended as any other is.
    /// Two lines of these run along 40° and 45° N and every fifth meridian across Europe, where its
    /// survey's files meet (docs/design/m8-broken-elevation.md); none is in the far north.
    fn made_from_above(&self, key: TileKey) -> Result<TerrainTile, WorldError> {
        let over = self.load(ancestor(key, CONTACT_ZOOM - 1))?;
        log::debug!("elevation {}: no ground in it, so it's made from {}", key.name(), over.name);
        TerrainTile::quarter(key, &over)
    }

    /// The zoom 9 tile over `key`.
    fn plain(&self, key: TileKey) -> Result<Arc<TerrainTile>, WorldError> {
        let over = ancestor(key, PLAIN_ZOOM);
        if let Some(tile) = self.plains.get(over) {
            return Ok(tile);
        }
        let tile = Arc::new(self.ordinary(over)?);
        self.plains.keep(over, tile.clone());
        Ok(tile)
    }

    /// A neighbor's own answer, or `None` where the server has no such tile.
    fn answer(&self, key: TileKey) -> Result<Option<Arc<Answer>>, WorldError> {
        if let Some(answer) = self.answers.get(key) {
            return Ok(answer);
        }
        let answer = match self.fetched(key) {
            Ok(fetched) => {
                let over = fetched.sources.shared().then(|| self.plain(key)).transpose()?;
                Some(Arc::new(fetched.answer(&self.geoid, over.as_deref())?))
            }
            Err(WorldError::NoSuchTile) => None,
            Err(error) => return Err(error),
        };
        self.answers.keep(key, answer.clone());
        Ok(answer)
    }

    /// A northern tile and its sources, from the cache where it has both, else from the network,
    /// which is kept. The seed has none of these: it couldn't say what they're made from.
    fn fetched(&self, key: TileKey) -> Result<Fetched, WorldError> {
        if key.z > self.source.max_zoom {
            return Err(WorldError::Tile("zoom beyond the source"));
        }
        let _turn = self.turns.take(key);
        let path = self.source.cache.as_ref().map(|root| root.join(tile_path(key)));
        if let Some(path) = &path
            && let (Ok(bytes), Ok(from)) = (std::fs::read(path), std::fs::read_to_string(beside(path)))
            && let Ok(sources) = Sources::parse(&from)
        {
            return Fetched::new(key, bytes, sources);
        }
        let reply = (self.ask)(&self.source.url_of(key))?;
        let from = reply.sources.unwrap_or_default();
        let sources = Sources::parse(&from).inspect_err(|error| {
            if !self.warned.swap(true, Ordering::Relaxed) {
                log::warn!("elevation {}: {error}: \"{from}\". It and any like it aren't used.", key.name());
            }
        })?;
        if let Some(path) = &path {
            // First what it's made from, so a tile is never here without it.
            keep(&beside(path), from.as_bytes(), self.budget.as_deref());
            keep(path, &reply.bytes, self.budget.as_deref());
        }
        Fetched::new(key, reply.bytes, sources)
    }
}

/// Where what a cached tile was made from is kept.
fn beside(tile: &Path) -> PathBuf {
    let mut path = OsString::from(tile);
    path.push(".from");
    path.into()
}

/// The tiles east, west, south and north of `key`: none past the poles.
fn sides(key: TileKey) -> [Option<TileKey>; 4] {
    let last = (1_u32 << key.z) - 1;
    let TileKey { z, x, y } = key;
    [
        Some(TileKey { z, x: if x == last { 0 } else { x + 1 }, y }),
        Some(TileKey { z, x: if x == 0 { last } else { x - 1 }, y }),
        (y < last).then(|| TileKey { z, x, y: y + 1 }),
        (y > 0).then(|| TileKey { z, x, y: y - 1 }),
    ]
}

/// The last few things made of tiles. The oldest goes when there's no more room.
struct Memory<T> {
    most: usize,
    held: Mutex<(HashMap<TileKey, T>, VecDeque<TileKey>)>,
}

impl<T: Clone> Memory<T> {
    fn new(most: usize) -> Self {
        Self { most, held: Mutex::default() }
    }

    fn get(&self, key: TileKey) -> Option<T> {
        locked(&self.held).0.get(&key).cloned()
    }

    fn keep(&self, key: TileKey, value: T) {
        let mut held = locked(&self.held);
        let (made, order) = &mut *held;
        if made.insert(key, value).is_none() {
            order.push_back(key);
        }
        if order.len() > self.most
            && let Some(oldest) = order.pop_front()
        {
            made.remove(&oldest);
        }
    }
}

/// One worker at a time reads or fetches a tile, which another may want as a neighbor of its own.
/// The second then finds it in the cache. A worker holds one turn at most, so none waits for ever.
#[derive(Default)]
struct Turns {
    taken: Mutex<HashSet<TileKey>>,
    given_back: Condvar,
}

struct Turn<'a>(&'a Turns, TileKey);

impl Turns {
    fn take(&self, key: TileKey) -> Turn<'_> {
        let mut taken = locked(&self.taken);
        while !taken.insert(key) {
            taken = self.given_back.wait(taken).unwrap_or_else(|p| p.into_inner());
        }
        Turn(self, key)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        locked(&self.0.taken).remove(&self.1);
        self.0.given_back.notify_all();
    }
}

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|p| p.into_inner())
}

#[cfg(test)]
#[path = "north_tests.rs"]
mod tests;
