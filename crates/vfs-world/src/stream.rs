//! Background tile fetching. A few worker threads take the most wanted tile, read it from the disk
//! cache or fetch it over HTTPS, decode it off the caller's thread and hand the result back.
//! Callers replace the wanted list every frame, so stale requests never reach the network.
mod cache;

use crate::error::WorldError;
use crate::surface::{SurfaceSnapshot, WorldTerrain};
use crate::tiles::{CONTACT_ZOOM, TerrainTile, TileKey};
use cache::CacheBudget;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const MAX_TILE_BYTES: u64 = 4 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const USER_AGENT: &str = concat!("VectorFS/", env!("CARGO_PKG_VERSION"));
/// A failed tile is not asked for again until this long has passed, doubling per failure.
const FIRST_RETRY: Duration = Duration::from_secs(2);
const LAST_RETRY: Duration = Duration::from_secs(120);

#[derive(Debug, Clone)]
pub struct TileSource {
    pub name: &'static str,
    /// `{z}`, `{x}` and `{y}` are replaced with the tile coordinates.
    pub url: &'static str,
    pub max_zoom: u8,
    /// Where fetched tiles are kept between runs. `None` keeps them in memory only, for sources
    /// whose terms do not allow storing tiles.
    pub cache: Option<PathBuf>,
}

/// Mapzen Terrarium elevation on AWS open data. Its terms allow caching.
pub fn terrarium(cache_root: Option<PathBuf>) -> TileSource {
    TileSource {
        name: "terrarium",
        url: "https://elevation-tiles-prod.s3.amazonaws.com/terrarium/{z}/{x}/{y}.png",
        max_zoom: 15,
        cache: cache_root.map(|root| root.join("terrarium")),
    }
}

type Decode<T> = dyn Fn(TileKey, &[u8]) -> Result<T, WorldError> + Send + Sync;

struct Queue {
    /// Highest priority last, so workers pop from the end.
    wanted: Vec<(TileKey, f32)>,
    in_flight: HashSet<TileKey>,
    shutdown: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}

/// Workers are detached on drop: one may be inside a request for up to the timeout, and it exits
/// when it next looks at the queue.
pub struct Fetcher<T> {
    shared: Arc<Shared>,
    results: Receiver<(TileKey, Result<T, WorldError>)>,
}

impl<T: Send + 'static> Fetcher<T> {
    pub fn new(
        source: TileSource,
        workers: usize,
        decode: impl Fn(TileKey, &[u8]) -> Result<T, WorldError> + Send + Sync + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue { wanted: Vec::new(), in_flight: HashSet::new(), shutdown: false }),
            ready: Condvar::new(),
        });
        let (send, results) = channel();
        let decode: Arc<Decode<T>> = Arc::new(decode);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .user_agent(USER_AGENT)
            .build()
            .into();
        let cache_budget = source
            .cache
            .as_ref()
            .filter(|_| source.name == "terrarium")
            .map(|root| CacheBudget::for_root(root.clone(), cache::limit_from_env()));
        let source = Arc::new(source);
        for _ in 0..workers.max(1) {
            let (shared, send, decode, agent, source, cache_budget) = (
                shared.clone(),
                send.clone(),
                decode.clone(),
                agent.clone(),
                source.clone(),
                cache_budget.clone(),
            );
            std::thread::spawn(move || {
                work(&shared, &send, &*decode, &agent, &source, cache_budget.as_deref())
            });
        }
        Self { shared, results }
    }

    /// Replaces the wanted list. Higher priority is fetched first; tiles already in flight finish.
    pub fn want(&self, mut keys: Vec<(TileKey, f32)>) {
        keys.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut queue = self.shared.queue.lock().unwrap_or_else(|p| p.into_inner());
        queue.wanted = keys;
        drop(queue);
        self.shared.ready.notify_all();
    }

    pub fn in_flight(&self, key: TileKey) -> bool {
        self.shared.queue.lock().unwrap_or_else(|p| p.into_inner()).in_flight.contains(&key)
    }

    /// Everything that finished since the last call.
    pub fn poll(&self) -> Vec<(TileKey, Result<T, WorldError>)> {
        self.results.try_iter().collect()
    }
}

impl<T> Drop for Fetcher<T> {
    fn drop(&mut self) {
        self.shared.queue.lock().unwrap_or_else(|p| p.into_inner()).shutdown = true;
        self.shared.ready.notify_all();
    }
}

fn work<T>(
    shared: &Shared,
    send: &Sender<(TileKey, Result<T, WorldError>)>,
    decode: &Decode<T>,
    agent: &ureq::Agent,
    source: &TileSource,
    cache_budget: Option<&CacheBudget>,
) {
    loop {
        let key = {
            let mut queue = shared.queue.lock().unwrap_or_else(|p| p.into_inner());
            loop {
                if queue.shutdown {
                    return;
                }
                let next = loop {
                    match queue.wanted.pop() {
                        Some((key, _)) if queue.in_flight.contains(&key) => continue,
                        other => break other.map(|(key, _)| key),
                    }
                };
                if let Some(key) = next {
                    queue.in_flight.insert(key);
                    break key;
                }
                queue = shared.ready.wait(queue).unwrap_or_else(|p| p.into_inner());
            }
        };
        let result = fetch(agent, source, key, cache_budget).and_then(|bytes| decode(key, &bytes));
        let delivered = send.send((key, result)).is_ok();
        shared.queue.lock().unwrap_or_else(|p| p.into_inner()).in_flight.remove(&key);
        if !delivered {
            return;
        }
    }
}

fn fetch(
    agent: &ureq::Agent,
    source: &TileSource,
    key: TileKey,
    cache_budget: Option<&CacheBudget>,
) -> Result<Vec<u8>, WorldError> {
    if key.z > source.max_zoom {
        return Err(WorldError::Tile("zoom beyond the source"));
    }
    let relative = PathBuf::from(key.z.to_string()).join(key.x.to_string()).join(key.y.to_string());
    if let Some(cache) = &source.cache
        && let Ok(bytes) = std::fs::read(cache.join(&relative))
    {
        return Ok(bytes);
    }
    let url = source
        .url
        .replace("{z}", &key.z.to_string())
        .replace("{x}", &key.x.to_string())
        .replace("{y}", &key.y.to_string());
    let mut response = agent.get(&url).call().map_err(|e| WorldError::Fetch(e.to_string()))?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_TILE_BYTES)
        .read_to_vec()
        .map_err(|e| WorldError::Fetch(e.to_string()))?;
    if let Some(cache) = &source.cache {
        let path = cache.join(&relative);
        if let Some(folder) = path.parent()
            && std::fs::create_dir_all(folder).is_ok()
        {
            // Write then rename, so a reader never sees half a tile.
            let partial = path.with_extension("partial");
            if std::fs::write(&partial, &bytes).is_ok()
                && std::fs::rename(&partial, &path).is_ok()
                && let Some(budget) = cache_budget
            {
                budget.written(bytes.len() as u64);
            }
        }
    }
    Ok(bytes)
}

/// Remembers failed tiles and when they may be asked for again.
pub struct Backoff<K = TileKey> {
    failures: HashMap<K, (u32, Instant)>,
}

impl<K> Default for Backoff<K> {
    fn default() -> Self {
        Self { failures: HashMap::new() }
    }
}

impl<K: Eq + Hash> Backoff<K> {
    pub fn failed(&mut self, key: K) {
        self.failed_at(key, Instant::now());
    }

    pub(crate) fn failed_at(&mut self, key: K, now: Instant) {
        let entry = self.failures.entry(key).or_insert((0, now));
        entry.0 = entry.0.saturating_add(1);
        let wait = FIRST_RETRY.saturating_mul(1 << entry.0.min(8)).min(LAST_RETRY);
        entry.1 = now + wait;
    }

    pub fn succeeded(&mut self, key: K) {
        self.failures.remove(&key);
    }

    pub fn may_ask(&self, key: K) -> bool {
        self.may_ask_at(key, Instant::now())
    }

    pub(crate) fn may_ask_at(&self, key: K, now: Instant) -> bool {
        self.failures.get(&key).is_none_or(|(_, after)| now >= *after)
    }

    pub fn gave_up(&self, key: K) -> bool {
        self.failures.get(&key).is_some_and(|(count, _)| *count >= 6)
    }
}

/// Streams elevation into a [`WorldTerrain`]. Arrived tiles go into a working snapshot, which is
/// published whole, so readers keep the snapshot they pinned.
pub struct ElevationStream {
    fetcher: Fetcher<TerrainTile>,
    working: SurfaceSnapshot,
    terrain: Arc<WorldTerrain>,
    backoff: Backoff,
}

impl ElevationStream {
    pub fn new(initial: SurfaceSnapshot, cache_root: Option<PathBuf>) -> Self {
        let terrain = Arc::new(WorldTerrain::new(initial.clone()));
        Self {
            fetcher: Fetcher::new(terrarium(cache_root), 4, TerrainTile::from_png),
            working: initial,
            terrain,
            backoff: Backoff::default(),
        }
    }

    pub fn terrain(&self) -> Arc<WorldTerrain> {
        self.terrain.clone()
    }

    /// Asks for these tiles, most wanted first, and returns how many are still to come. Keys deeper
    /// than the contact zoom ask for their ancestor at the contact zoom; resident and backed-off
    /// tiles are skipped.
    pub fn want(&mut self, keys: impl IntoIterator<Item = (TileKey, f32)>) -> usize {
        let mut best: HashMap<TileKey, f32> = HashMap::new();
        for (key, priority) in keys {
            let key = ancestor(key, CONTACT_ZOOM);
            if self.working.tiles().contains_key(&key) || !self.backoff.may_ask(key) {
                continue;
            }
            let entry = best.entry(key).or_insert(priority);
            *entry = entry.max(priority);
        }
        let count = best.len();
        self.fetcher.want(best.into_iter().collect());
        count
    }

    /// Takes in arrived tiles and publishes a new snapshot if any arrived. Returns whether it did.
    pub fn pump(&mut self) -> bool {
        let mut changed = false;
        for (key, result) in self.fetcher.poll() {
            match result.and_then(|tile| self.working.insert_tile(Arc::new(tile))) {
                Ok(()) => {
                    self.backoff.succeeded(key);
                    changed = true;
                }
                Err(error) => {
                    log::warn!("elevation tile {} failed: {error}", key.name());
                    self.backoff.failed(key);
                }
            }
        }
        if changed {
            self.terrain.publish(self.working.clone());
        }
        changed
    }
}

/// The tile at `zoom` that contains `key`, or `key` itself when it is no deeper.
pub fn ancestor(key: TileKey, zoom: u8) -> TileKey {
    if key.z <= zoom {
        return key;
    }
    let shift = key.z - zoom;
    TileKey { z: zoom, x: key.x >> shift, y: key.y >> shift }
}
