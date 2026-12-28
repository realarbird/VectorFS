//! Background tile fetching. A few worker threads take the most wanted tile, read it from the disk
//! cache, the seed (m8-offline-seed.md) or over HTTPS, decode it off the caller's thread and hand
//! the result back. Callers replace the wanted list every frame, so stale requests never reach the
//! network.
pub(crate) mod cache;
mod north;

use crate::airports::Airport;
use crate::error::WorldError;
use crate::seed::SeedLayer;
use crate::surface::{SurfaceSnapshot, WorldTerrain};
use crate::tiles::{CONTACT_ZOOM, TerrainTile, TileKey};
use cache::CacheBudget;
use north::{Elevation, ask};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::path::{Path, PathBuf};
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
    /// A read-only folder of tiles in the cache's layout, read on a cache miss before the network
    /// and never written (m8-offline-seed.md). `None` for no seed.
    pub seed: Option<PathBuf>,
}

impl TileSource {
    fn url_of(&self, key: TileKey) -> String {
        self.url
            .replace("{z}", &key.z.to_string())
            .replace("{x}", &key.x.to_string())
            .replace("{y}", &key.y.to_string())
    }

    /// What Terrarium's cache folder may hold.
    fn budget(&self) -> Option<Arc<CacheBudget>> {
        let root = self.cache.as_ref().filter(|_| self.name == "terrarium")?;
        Some(CacheBudget::for_root(root.clone(), cache::limit_from_env(), "Terrarium"))
    }
}

/// Terrarium's folder under the cache root.
pub(crate) const TERRARIUM_DIR: &str = "terrarium";
/// The Terrarium elevation's credit, for a credits page (NOTICE.md): Mapzen's hosted tiles, then
/// each source's required line, as tilezen/joerd's `docs/attribution.md` gives them.
pub const ATTRIBUTION: &[&str] = &[
    "Elevation: Mapzen Terrain Tiles (Terrarium), on AWS Open Data",
    "ArcticDEM terrain data DEM(s) were created from DigitalGlobe, Inc., imagery and funded under National Science Foundation awards 1043681, 1559691, and 1542736;",
    "Australia terrain data © Commonwealth of Australia (Geoscience Australia) 2017;",
    "Austria terrain data © offene Daten Österreichs – Digitales Geländemodell (DGM) Österreich;",
    "Canada terrain data contains information licensed under the Open Government Licence – Canada;",
    "Europe terrain data produced using Copernicus data and information funded by the European Union - EU-DEM layers;",
    "Global ETOPO1 terrain data U.S. National Oceanic and Atmospheric Administration",
    "Mexico terrain data source: INEGI, Continental relief, 2016;",
    "New Zealand terrain data Copyright 2011 Crown copyright (c) Land Information New Zealand and the New Zealand Government (All rights reserved);",
    "Norway terrain data © Kartverket;",
    "United Kingdom terrain data © Environment Agency copyright and/or database right 2015. All rights reserved;",
    "United States 3DEP (formerly NED) and global GMTED2010 and SRTM terrain data courtesy of the U.S. Geological Survey.",
];

/// Terrarium's tile URL, `{z}`, `{x}` and `{y}` to be replaced.
pub const TERRARIUM_URL: &str = "https://elevation-tiles-prod.s3.amazonaws.com/terrarium/{z}/{x}/{y}.png";

/// Mapzen Terrarium elevation on AWS open data. Its terms allow caching. The cache and the seed
/// each keep it in their `terrarium` folder.
pub fn terrarium(cache_root: Option<PathBuf>, seed_root: Option<PathBuf>) -> TileSource {
    TileSource {
        name: "terrarium",
        url: TERRARIUM_URL,
        max_zoom: 15,
        cache: cache_root.map(|root| root.join(TERRARIUM_DIR)),
        seed: seed_root.map(|root| root.join(TERRARIUM_DIR)),
    }
}

/// A tile's path under a source's cache or seed folder: `<z>/<x>/<y>`.
pub fn tile_path(key: TileKey) -> PathBuf {
    PathBuf::from(key.z.to_string()).join(key.x.to_string()).join(key.y.to_string())
}

type Load<T> = dyn Fn(TileKey) -> Result<T, WorldError> + Send + Sync;

struct Queue {
    /// Highest priority last, so workers pop from the end.
    wanted: Vec<(TileKey, f32)>,
    in_flight: HashSet<TileKey>,
    /// Results in the channel that `poll` has yet to take. Workers don't load these again, as the
    /// vector worker's `delivered` (m8-fetch-once.md).
    delivered: HashSet<TileKey>,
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
        let agent = agent();
        let cache_budget = source.budget();
        let seed = source.seed.clone().map(|root| SeedLayer::new(root, source.name));
        Self::with_loader(workers, move |key| {
            load(&source, key, cache_budget.as_deref(), seed.as_ref(), &decode, &|url| download(&agent, url))
        })
    }

    /// Workers that each take the most wanted tile and `load` it, however it is had: for sources
    /// that are not one URL a tile.
    pub fn with_loader(
        workers: usize,
        load: impl Fn(TileKey) -> Result<T, WorldError> + Send + Sync + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                wanted: Vec::new(),
                in_flight: HashSet::new(),
                delivered: HashSet::new(),
                shutdown: false,
            }),
            ready: Condvar::new(),
        });
        let (send, results) = channel();
        let load: Arc<Load<T>> = Arc::new(load);
        for _ in 0..workers.max(1) {
            let (shared, send, load) = (shared.clone(), send.clone(), load.clone());
            std::thread::spawn(move || work(&shared, &send, &*load));
        }
        Self { shared, results }
    }

    /// Replaces the wanted list. Higher priority is fetched first; tiles already in flight finish,
    /// and tiles finished but not yet polled aren't fetched again.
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

    /// Everything that finished since the last call. Those keys leave the wanted list too: the
    /// caller decides afresh whether to ask for them again.
    pub fn poll(&self) -> Vec<(TileKey, Result<T, WorldError>)> {
        let results: Vec<_> = self.results.try_iter().collect();
        if !results.is_empty() {
            let polled: HashSet<TileKey> = results.iter().map(|(key, _)| *key).collect();
            let mut queue = self.shared.queue.lock().unwrap_or_else(|p| p.into_inner());
            queue.delivered.retain(|key| !polled.contains(key));
            queue.wanted.retain(|(key, _)| !polled.contains(key));
        }
        results
    }
}

impl<T> Drop for Fetcher<T> {
    fn drop(&mut self) {
        self.shared.queue.lock().unwrap_or_else(|p| p.into_inner()).shutdown = true;
        self.shared.ready.notify_all();
    }
}

/// An HTTPS client for world data: the platform's certificates, a timeout and our user agent.
pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(crate::tls_config())
        .timeout_global(Some(REQUEST_TIMEOUT))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

fn work<T>(shared: &Shared, send: &Sender<(TileKey, Result<T, WorldError>)>, load: &Load<T>) {
    loop {
        let key = {
            let mut queue = shared.queue.lock().unwrap_or_else(|p| p.into_inner());
            loop {
                if queue.shutdown {
                    return;
                }
                let next = loop {
                    match queue.wanted.pop() {
                        Some((key, _))
                            if queue.in_flight.contains(&key) || queue.delivered.contains(&key) =>
                        {
                            continue;
                        }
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
        let result = load(key);
        // Under the lock, so no `want` sees the key neither in flight nor delivered.
        let delivered = {
            let mut queue = shared.queue.lock().unwrap_or_else(|p| p.into_inner());
            queue.in_flight.remove(&key);
            queue.delivered.insert(key);
            send.send((key, result)).is_ok()
        };
        if !delivered {
            return;
        }
    }
}

/// How a tile's bytes are decoded, and how a URL's bytes are had: the loader's two seams.
type Decode<'a, T> = dyn Fn(TileKey, &[u8]) -> Result<T, WorldError> + 'a;
type Get<'a> = dyn Fn(&str) -> Result<Vec<u8>, WorldError> + 'a;

/// A tile from the cache, else the seed, else the network by `get`, decoded. A seed hit is
/// returned as a cache hit is, writing nothing and counting nothing; a seed file that doesn't
/// decode is passed over to the network, with one warning. What the network sends is kept in the
/// cache.
fn load<T>(
    source: &TileSource,
    key: TileKey,
    cache_budget: Option<&CacheBudget>,
    seed: Option<&SeedLayer>,
    decode: &Decode<'_, T>,
    get: &Get<'_>,
) -> Result<T, WorldError> {
    if key.z > source.max_zoom {
        return Err(WorldError::Tile("zoom beyond the source"));
    }
    let relative = tile_path(key);
    if let Some(cache) = &source.cache
        && let Ok(bytes) = std::fs::read(cache.join(&relative))
    {
        return decode(key, &bytes);
    }
    if let Some(seed) = seed
        && let Some(bytes) = seed.read(&relative)
    {
        match decode(key, &bytes) {
            Ok(tile) => {
                seed.hit(&relative);
                return Ok(tile);
            }
            Err(e) => {
                seed.damaged(&relative, e);
            }
        }
    }
    let bytes = get(&source.url_of(key))?;
    if let Some(cache) = &source.cache {
        keep(&cache.join(&relative), &bytes, cache_budget);
    }
    decode(key, &bytes)
}

/// A tile's bytes over HTTPS.
pub(crate) fn download(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, WorldError> {
    body(&mut reply(agent, url)?)
}

/// What the server answers for `url`.
fn reply(agent: &ureq::Agent, url: &str) -> Result<ureq::http::Response<ureq::Body>, WorldError> {
    agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(404) => WorldError::NoSuchTile,
        e => WorldError::Fetch(e.to_string()),
    })
}

fn body(response: &mut ureq::http::Response<ureq::Body>) -> Result<Vec<u8>, WorldError> {
    response
        .body_mut()
        .with_config()
        .limit(MAX_TILE_BYTES)
        .read_to_vec()
        .map_err(|e| WorldError::Fetch(e.to_string()))
}

/// Writes a fetched tile into the cache, counting it against the budget.
fn keep(path: &Path, bytes: &[u8], cache_budget: Option<&CacheBudget>) {
    if let Some(folder) = path.parent()
        && std::fs::create_dir_all(folder).is_ok()
    {
        // Write then rename, so a reader never sees half a tile.
        let partial = path.with_added_extension("partial");
        if std::fs::write(&partial, bytes).is_ok()
            && std::fs::rename(&partial, path).is_ok()
            && let Some(budget) = cache_budget
        {
            budget.written(bytes.len() as u64);
        }
    }
}

/// How long after its `failures`th failure a tile may be asked for again: 4 s after the first,
/// doubling to 120 s. The vector worker asks again on the same schedule (m8-vector-retry.md).
pub(crate) fn retry_wait(failures: u32) -> Duration {
    FIRST_RETRY.saturating_mul(1 << failures.min(8)).min(LAST_RETRY)
}

/// Remembers failed tiles and when they may be asked for again. A tile is never given up: a
/// connection that was gone for long comes back too (docs/design/m8-back-after-an-outage.md).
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

    /// [`Self::failed`] at `now`, for a test that can't wait.
    pub fn failed_at(&mut self, key: K, now: Instant) {
        let entry = self.failures.entry(key).or_insert((0, now));
        entry.0 = entry.0.saturating_add(1);
        entry.1 = now + retry_wait(entry.0);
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

    /// Whether `key` has failed since it last succeeded, whether or not its retry is due
    /// (m8-data-status.md).
    pub fn failing(&self, key: K) -> bool {
        self.failures.contains_key(&key)
    }
}

/// Streams elevation into a [`WorldTerrain`]. Arrived tiles go into a working snapshot, which is
/// published whole, so readers keep the snapshot they pinned.
pub struct ElevationStream {
    fetcher: Fetcher<TerrainTile>,
    working: SurfaceSnapshot,
    /// The keys of `working`'s tiles, for `want`'s check per wanted tile: a hash lookup is a few
    /// times cheaper than the sorted map's. `working` gains tiles only in `pump`.
    resident: HashSet<TileKey>,
    terrain: Arc<WorldTerrain>,
    backoff: Backoff,
    /// Wanted tiles that failed since they last succeeded, as of the last `want`.
    failing: usize,
    /// The last failure's text.
    last_error: Option<String>,
}

impl ElevationStream {
    /// Terrarium's tiles, from the cache under `cache_root`, then the seed under `seed_root`, then
    /// the network.
    pub fn new(initial: SurfaceSnapshot, cache_root: Option<PathBuf>, seed_root: Option<PathBuf>) -> Self {
        let agent = agent();
        let elevation =
            Elevation::new(terrarium(cache_root, seed_root), initial.shared_geoid(), move |url| {
                ask(&agent, url)
            });
        Self::with_fetcher(initial, Fetcher::with_loader(4, move |key| elevation.load(key)))
    }

    /// A stream whose tiles come from `load`, for tests.
    #[cfg(test)]
    pub(crate) fn with_loader(
        initial: SurfaceSnapshot,
        load: impl Fn(TileKey) -> Result<TerrainTile, WorldError> + Send + Sync + 'static,
    ) -> Self {
        Self::with_fetcher(initial, Fetcher::with_loader(1, load))
    }

    fn with_fetcher(initial: SurfaceSnapshot, fetcher: Fetcher<TerrainTile>) -> Self {
        let terrain = Arc::new(WorldTerrain::new(initial.clone()));
        Self {
            fetcher,
            resident: initial.tiles().keys().copied().collect(),
            working: initial,
            terrain,
            backoff: Backoff::default(),
            failing: 0,
            last_error: None,
        }
    }

    /// Wanted tiles that failed since they last succeeded, as of the last `want`, and the last
    /// failure's text (m8-data-status.md).
    pub fn failing(&self) -> (usize, Option<&str>) {
        (self.failing, self.last_error.as_deref())
    }

    pub fn terrain(&self) -> Arc<WorldTerrain> {
        self.terrain.clone()
    }

    /// Replaces the airport's runway and offline pavement patches, publishing atomically.
    /// The terrain handle, resident DEM tiles and in-flight fetches are retained. Pinned readers
    /// keep the previous airport until they take another snapshot. Invalid runways publish nothing.
    pub fn set_airport(&mut self, airport: &Airport) -> Result<(), WorldError> {
        self.working.set_airport(airport)?;
        self.terrain.publish(self.working.clone());
        Ok(())
    }

    /// As `set_airport`, with a generated layout in place of the airport's bake, publishing
    /// atomically. A layout that doesn't validate publishes nothing.
    pub fn set_airport_generated(
        &mut self,
        airport: &Airport,
        generated: &crate::pavement::GeneratedPavement,
    ) -> Result<(), WorldError> {
        self.working.set_airport_generated(airport, generated)?;
        self.terrain.publish(self.working.clone());
        Ok(())
    }

    /// Asks for these tiles, most wanted first, and returns how many are still to come. Keys deeper
    /// than the contact zoom ask for their ancestor at the contact zoom; resident and backed-off
    /// tiles are skipped.
    pub fn want(&mut self, keys: impl IntoIterator<Item = (TileKey, f32)>) -> usize {
        let mut best: HashMap<TileKey, f32> = HashMap::new();
        let mut failing = HashSet::new();
        let now = Instant::now();
        for (key, priority) in keys {
            let key = ancestor(key, CONTACT_ZOOM);
            if self.resident.contains(&key) {
                continue;
            }
            if self.backoff.failing(key) {
                failing.insert(key);
            }
            if !self.backoff.may_ask_at(key, now) {
                continue;
            }
            let entry = best.entry(key).or_insert(priority);
            *entry = entry.max(priority);
        }
        self.failing = failing.len();
        let count = best.len();
        self.fetcher.want(best.into_iter().collect());
        count
    }

    /// Takes in arrived tiles and publishes a new snapshot if any arrived. Returns whether it did.
    pub fn pump(&mut self) -> bool {
        let mut changed = false;
        for (key, result) in self.fetcher.poll() {
            let inserted = result.and_then(|tile| {
                let resident = tile.key;
                self.working.insert_tile(Arc::new(tile)).map(|()| resident)
            });
            match inserted {
                Ok(resident) => {
                    self.resident.insert(resident);
                    self.backoff.succeeded(key);
                    changed = true;
                }
                Err(error) => {
                    // Per tile at debug: `DataStatus` in the app says once that elevation is missing.
                    log::debug!("elevation tile {} failed: {error}", key.name());
                    self.last_error = Some(error.to_string());
                    self.backoff.failed(key);
                }
            }
        }
        debug_assert_eq!(self.resident.len(), self.working.tiles().len());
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

#[cfg(test)]
mod seed_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airports::{Runway, find_airport};
    use crate::geoid::Geoid;
    use crate::surface::HeldSurface;
    use crate::tiles::TILE_SIZE;
    use std::path::Path;
    use vfs_core::types::{TerrainSampler, TerrainSurface};

    type Arrival = (TileKey, Result<TerrainTile, WorldError>);

    /// m8-imagery-gaps.md, gates 2 and 3: only a 404 says there's no such tile.
    #[test]
    fn a_tile_the_server_hasnt_got_is_told_from_one_that_failed_to_come() {
        use std::io::{Read, Write};
        let agent: ureq::Agent = ureq::Agent::config_builder().proxy(None).build().into();
        let get = |reply: &'static str| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/18/1/1", listener.local_addr().unwrap());
            std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]);
                stream.write_all(reply.as_bytes()).unwrap();
            });
            download(&agent, &url)
        };
        assert_eq!(get("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi").unwrap(), b"hi");
        let missing = get("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        assert!(matches!(missing, Err(WorldError::NoSuchTile)), "{missing:?}");
        for reply in [
            "HTTP/1.1 500 Oops\r\nContent-Length: 0\r\n\r\n",
            "HTTP/1.1 410 Gone\r\nContent-Length: 0\r\n\r\n",
            "",
        ] {
            let failed = get(reply);
            assert!(matches!(failed, Err(WorldError::Fetch(_))), "{reply:?}: {failed:?}");
        }
    }

    fn surface() -> SurfaceSnapshot {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap();
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        surface.insert_tile(Arc::new(tile(TileKey::new(0, 0, 0).unwrap(), 100.0))).unwrap();
        surface
    }

    fn tile(key: TileKey, height: f32) -> TerrainTile {
        TerrainTile::from_heights(key, vec![height; TILE_SIZE * TILE_SIZE]).unwrap()
    }

    fn with_airport(mut surface: SurfaceSnapshot, airport: &Airport) -> SurfaceSnapshot {
        surface.set_airport(airport).unwrap();
        surface
    }

    /// Feed completed worker results deterministically, without network requests or worker timing.
    fn stream(initial: SurfaceSnapshot) -> (ElevationStream, Sender<Arrival>) {
        let (send, results) = channel();
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                wanted: Vec::new(),
                in_flight: HashSet::new(),
                delivered: HashSet::new(),
                shutdown: false,
            }),
            ready: Condvar::new(),
        });
        let terrain = Arc::new(WorldTerrain::new(initial.clone()));
        (
            ElevationStream {
                fetcher: Fetcher { shared, results },
                resident: initial.tiles().keys().copied().collect(),
                working: initial,
                terrain,
                backoff: Backoff::default(),
                failing: 0,
                last_error: None,
            },
            send,
        )
    }

    fn runway_samples_match(actual: &SurfaceSnapshot, expected: &SurfaceSnapshot, runways: &[Runway]) {
        for runway in runways {
            for t in [0.0, 0.5, 1.0] {
                let lat = runway.lat + (runway.end_lat - runway.lat) * t;
                let lon = runway.lon + (runway.end_lon - runway.lon) * t;
                assert_eq!(actual.sample(lat, lon), expected.sample(lat, lon), "runway {} at {t}", runway.id);
                assert_eq!(actual.sample(lat, lon).surface, TerrainSurface::Asphalt);
            }
        }
    }

    #[test]
    fn airport_switch_preserves_tiles_stream_and_pinned_readers() {
        let old_airport = find_airport("KJAC").unwrap();
        let new_airport = find_airport("KBOS").unwrap();
        let base = surface();
        let expected = with_airport(base.clone(), &new_airport);
        let (mut stream, _send) = stream(with_airport(base, &old_airport));
        let terrain = stream.terrain();
        let before = terrain.snapshot();
        let old_runway = &old_airport.runways[0];
        let old_sample = before.sample(old_runway.lat, old_runway.lon);
        let pending = TileKey::new(14, 10, 10).unwrap();
        stream.fetcher.want(vec![(pending, 7.0)]);
        stream.backoff.failed(pending);
        let retry = stream.backoff.failures[&pending];
        let in_flight = TileKey::new(14, 11, 10).unwrap();
        stream.fetcher.shared.queue.lock().unwrap().in_flight.insert(in_flight);

        stream.set_airport(&new_airport).unwrap();
        let after = terrain.snapshot();
        assert!(Arc::ptr_eq(&terrain, &stream.terrain()));
        assert_eq!(after.revision, before.revision.wrapping_add(1));
        assert_ne!(after.patch_hash(), before.patch_hash());
        assert_eq!(after.patch_hash(), expected.patch_hash());
        assert_eq!(after.tiles().len(), before.tiles().len());
        for (key, tile) in before.tiles() {
            assert!(Arc::ptr_eq(tile, &after.tiles()[key]), "DEM raster {} was replaced", key.name());
        }
        assert_eq!(before.sample(old_runway.lat, old_runway.lon), old_sample);
        assert_eq!(after.sample(old_runway.lat, old_runway.lon).height_msl, 100.0);
        runway_samples_match(&after, &expected, &new_airport.runways);
        assert_eq!(stream.fetcher.shared.queue.lock().unwrap().wanted, vec![(pending, 7.0)]);
        assert_eq!(stream.backoff.failures[&pending], retry);
        assert!(stream.fetcher.in_flight(in_flight));
        assert!(!stream.pump(), "an airport switch needs no later arrival to publish");
        assert!(Arc::ptr_eq(&after, &terrain.snapshot()));
    }

    #[test]
    fn invalid_airport_leaves_working_and_published_surface_unchanged() {
        let old_airport = find_airport("KJAC").unwrap();
        let (mut stream, _send) = stream(with_airport(surface(), &old_airport));
        let before = stream.terrain().snapshot();
        let mut invalid = find_airport("KBOS").unwrap();
        // Fail after a valid patch has been staged, to catch partial replacement.
        invalid.runways[1].width = f64::NAN;
        assert!(stream.set_airport(&invalid).is_err());
        assert!(Arc::ptr_eq(&before, &stream.terrain().snapshot()));
        assert_eq!(stream.working.revision, before.revision);
        assert_eq!(stream.working.patch_hash(), before.patch_hash());
        runway_samples_match(&stream.working, &before, &old_airport.runways);
    }

    #[test]
    fn empty_airport_clears_patches_and_preserves_held_data() {
        let airport = find_airport("KJAC").unwrap();
        let mut initial = surface();
        initial.remove_tile(TileKey::new(0, 0, 0).unwrap());
        initial.set_fallback(Some(HeldSurface { height_msl: 1234.0, tile_key: "held".into() })).unwrap();
        initial = with_airport(initial, &airport);
        let (mut stream, _send) = stream(initial);
        let before = stream.terrain().snapshot();
        let empty = Airport { runways: Vec::new(), ..airport.clone() };
        stream.set_airport(&empty).unwrap();
        let after = stream.terrain().snapshot();
        assert_eq!(after.revision, before.revision.wrapping_add(1));
        assert_eq!(after.patch_hash(), "");
        assert!(after.tiles().is_empty());
        for runway in &airport.runways {
            assert_eq!(after.resolved_msl(runway.lat, runway.lon, CONTACT_ZOOM), None);
            assert_eq!(after.sample(runway.lat, runway.lon).height_msl, 1234.0);
            assert_eq!(after.sample(runway.lat, runway.lon).tile_key, "held");
            assert!(before.resolved_msl(runway.lat, runway.lon, CONTACT_ZOOM).is_some());
        }
    }

    #[test]
    fn resident_tiles_are_not_asked_for_whether_they_started_resident_or_arrived() {
        let (mut stream, send) = stream(surface());
        let root = TileKey::new(0, 0, 0).unwrap();
        let key = TileKey::at(43.6f64.to_radians(), (-110.7f64).to_radians(), CONTACT_ZOOM).unwrap();
        let deeper = TileKey { z: CONTACT_ZOOM + 2, x: key.x << 2, y: key.y << 2 };
        assert_eq!(
            stream.want([(root, 1.0), (key, 1.0), (deeper, 0.5)]),
            1,
            "only the contact tile is missing"
        );
        send.send((key, Ok(tile(key, 50.0)))).unwrap();
        assert!(stream.pump());
        assert_eq!(stream.want([(root, 1.0), (key, 1.0), (deeper, 0.5)]), 0);
        assert!(stream.fetcher.shared.queue.lock().unwrap().wanted.is_empty());
    }

    #[test]
    fn tile_arrival_after_switch_cannot_restore_previous_airport_patches() {
        let old_airport = find_airport("KJAC").unwrap();
        let new_airport = find_airport("KBOS").unwrap();
        let base = surface();
        let expected = with_airport(base.clone(), &new_airport);
        let (mut stream, send) = stream(with_airport(base, &old_airport));
        stream.set_airport(&new_airport).unwrap();
        let switched = stream.terrain().snapshot();
        let old_runway = &old_airport.runways[0];
        let key = TileKey::at(old_runway.lat, old_runway.lon, CONTACT_ZOOM).unwrap();
        send.send((key, Ok(tile(key, 321.0)))).unwrap();
        assert!(stream.pump());
        let after = stream.terrain().snapshot();
        assert_eq!(after.revision, switched.revision.wrapping_add(1));
        assert_eq!(after.patch_hash(), switched.patch_hash());
        assert_eq!(after.sample(old_runway.lat, old_runway.lon).height_msl, 321.0);
        assert_eq!(switched.sample(old_runway.lat, old_runway.lon).height_msl, 100.0);
        let root = TileKey::new(0, 0, 0).unwrap();
        assert!(Arc::ptr_eq(&after.tiles()[&root], &switched.tiles()[&root]));
        runway_samples_match(&after, &expected, &new_airport.runways);
    }

    /// Each key's loads, counted by a fetcher test's loader.
    #[derive(Default)]
    struct Loads(Mutex<HashMap<TileKey, u32>>);

    impl Loads {
        fn add(&self, key: TileKey) {
            *self.0.lock().unwrap().entry(key).or_default() += 1;
        }
        fn count(&self, key: TileKey) -> u32 {
            self.0.lock().unwrap().get(&key).copied().unwrap_or(0)
        }
    }

    /// Waits for `done`, failing after 10 s.
    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// m8-fetch-once.md, gate 1.
    #[test]
    fn a_finished_tile_asked_for_again_before_it_is_polled_is_loaded_once() {
        let loads = Arc::new(Loads::default());
        let fetcher = {
            let loads = Arc::clone(&loads);
            Fetcher::with_loader(1, move |key| {
                loads.add(key);
                Ok(key)
            })
        };
        let k = TileKey::new(14, 1, 1).unwrap();
        let sentinel = TileKey::new(14, 2, 2).unwrap();
        fetcher.want(vec![(k, 1.0)]);
        wait_until("k's load", || loads.count(k) == 1 && !fetcher.in_flight(k));
        fetcher.want(vec![(k, 2.0), (sentinel, 1.0)]);
        wait_until("the sentinel's load", || loads.count(sentinel) == 1 && !fetcher.in_flight(sentinel));
        assert_eq!(loads.count(k), 1, "k was loaded again before its first result was polled");
        let polled: Vec<TileKey> = fetcher
            .poll()
            .into_iter()
            .map(|(key, result)| {
                assert_eq!(result.unwrap(), key);
                key
            })
            .collect();
        assert_eq!(polled, vec![k, sentinel]);
        fetcher.want(vec![(k, 1.0)]);
        wait_until("k's load once polled and asked for again", || {
            loads.count(k) == 2 && !fetcher.in_flight(k)
        });
    }

    /// m8-fetch-once.md, gate 2.
    #[test]
    fn a_tile_polled_while_it_is_still_queued_is_not_loaded_from_the_queue() {
        let loads = Arc::new(Loads::default());
        let blocker = TileKey::new(14, 3, 3).unwrap();
        let (release, released) = channel::<()>();
        let released = Mutex::new(released);
        let fetcher = {
            let loads = Arc::clone(&loads);
            Fetcher::with_loader(1, move |key| {
                loads.add(key);
                if key == blocker {
                    released.lock().unwrap().recv().unwrap();
                }
                Ok(key)
            })
        };
        let k = TileKey::new(14, 1, 1).unwrap();
        let sentinel = TileKey::new(14, 2, 2).unwrap();
        fetcher.want(vec![(k, 1.0)]);
        wait_until("k's load", || loads.count(k) == 1 && !fetcher.in_flight(k));
        fetcher.want(vec![(blocker, 3.0), (k, 2.0), (sentinel, 1.0)]);
        wait_until("the blocker's load to start", || loads.count(blocker) == 1);
        let polled: Vec<TileKey> = fetcher.poll().into_iter().map(|(key, _)| key).collect();
        assert_eq!(polled, vec![k]);
        release.send(()).unwrap();
        wait_until("the sentinel's load", || loads.count(sentinel) == 1 && !fetcher.in_flight(sentinel));
        assert_eq!(loads.count(k), 1, "k was loaded from the queue after it was polled");
    }

    /// m8-data-status.md, gate 1: `failing` holds from the first failure to the next success,
    /// whether or not the retry is due.
    #[test]
    fn backoff_failing_lasts_from_a_failure_to_a_success() {
        let key = TileKey::new(14, 3, 3).unwrap();
        let now = Instant::now();
        let mut backoff = Backoff::default();
        assert!(!backoff.failing(key));
        backoff.failed_at(key, now);
        assert!(backoff.failing(key) && !backoff.may_ask_at(key, now));
        assert!(backoff.may_ask_at(key, now + Duration::from_secs(4)));
        assert!(backoff.failing(key), "still failing once its retry is due");
        backoff.succeeded(key);
        assert!(!backoff.failing(key));
    }

    /// m8-data-status.md, gate 1: the elevation stream counts the wanted tiles that are failing.
    #[test]
    fn the_elevation_stream_counts_wanted_tiles_that_are_failing() {
        let [a, b, c] =
            [(14, 10, 10), (14, 11, 10), (14, 12, 10)].map(|(z, x, y)| TileKey::new(z, x, y).unwrap());
        let a_succeeds = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut stream = {
            let a_succeeds = Arc::clone(&a_succeeds);
            ElevationStream::with_loader(surface(), move |key| {
                if key == c || (key == a && a_succeeds.load(std::sync::atomic::Ordering::SeqCst)) {
                    Ok(tile(key, 50.0))
                } else {
                    Err(WorldError::Tile("offline"))
                }
            })
        };
        let all = [(a, 1.0), (b, 1.0), (c, 1.0)];
        assert_eq!(stream.want(all), 3);
        assert_eq!(stream.failing(), (0, None), "nothing has failed yet");

        let start = Instant::now();
        while !(stream.resident.contains(&c) && stream.backoff.failing(a) && stream.backoff.failing(b)) {
            assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for the first results");
            stream.pump();
            std::thread::sleep(Duration::from_millis(1));
        }
        stream.want(all);
        assert_eq!(stream.failing(), (2, Some("invalid terrain tile: offline")));

        // a's retry is due 4 s after its failure; then it loads.
        a_succeeds.store(true, std::sync::atomic::Ordering::SeqCst);
        while !stream.resident.contains(&a) {
            assert!(start.elapsed() < Duration::from_secs(15), "timed out waiting for a's retry");
            stream.want(all);
            stream.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
        stream.want(all);
        assert_eq!(stream.failing().0, 1, "b alone");

        stream.want([(c, 1.0)]);
        assert_eq!(stream.failing().0, 0, "b is no longer wanted");
    }
}
