use super::{
    cache::Disk,
    client::{Client, Clock, WallClock},
    *,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileOrigin {
    Network,
    NetworkNoStore,
    Cache { validated: u64 },
    LocalPack,
}
#[derive(Debug)]
pub struct VectorArrival {
    pub key: TileKey,
    pub result: Result<Arc<VectorTile>>,
    pub origin: Option<TileOrigin>,
}
/// Construct on the UI thread; all IO, HTTP, cache walks, decode and eviction run on one worker.
/// One HTTP request per stream, and at most two process-wide, meet the approved concurrency cap.
pub enum VectorConfig {
    Public { cache_directory: PathBuf, region: VectorRegion, offline: bool, limits: CacheLimits },
    Local { directory: PathBuf, region: VectorRegion },
}
impl VectorConfig {
    pub fn public(cache_directory: PathBuf, region: VectorRegion) -> Result<Self> {
        Ok(Self::Public { cache_directory, region, offline: false, limits: CacheLimits::from_env()? })
    }
}
/// Results the channel holds at most, and `poll` takes at most at once.
const RESULTS: usize = 8;
struct Queue {
    region: VectorRegion,
    epoch: u64,
    wanted: Vec<(TileKey, f32)>,
    resident: HashSet<TileKey>,
    /// The tile the worker is loading, until it hands the result to the channel.
    inflight: Option<(u64, TileKey)>,
    /// Results in the channel `poll` has yet to take, so the worker loads the next tile meanwhile
    /// rather than one tile a poll, and never loads one of these again.
    delivered: HashSet<(u64, TileKey)>,
    shutdown: bool,
    last_error: Option<String>,
    /// Why the worker never started, for good: no tile will come (m8-linked-cache.md).
    stopped: Option<String>,
    /// Tiles that failed since they last arrived, and when each may be asked for again.
    failed: HashMap<TileKey, Again>,
    refresh_source: bool,
}
/// When a failed tile may be asked for again (docs/design/m8-vector-retry.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Again {
    /// Its `failures`th failure in a row got no answer, so asking again costs the hour's budget
    /// nothing: at `at`, on the terrain streams' schedule.
    At { failures: u32, at: u64 },
    /// Not until the region or the source changes: the failure may have cost the budget.
    Never,
}
impl Again {
    fn after(error: &VectorError, before: Option<Again>, now: u64) -> Self {
        match error {
            VectorError::Unreached(_) => {
                let failures = match before {
                    Some(Again::At { failures, .. }) => failures.saturating_add(1),
                    _ => 1,
                };
                let wait = u64::try_from(crate::stream::retry_wait(failures).as_millis()).unwrap_or(u64::MAX);
                Again::At { failures, at: now.saturating_add(wait) }
            }
            _ => Again::Never,
        }
    }
    fn due(self, now: u64) -> bool {
        matches!(self, Again::At { at, .. } if at <= now)
    }
}
struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}
struct Completed {
    epoch: u64,
    arrival: VectorArrival,
}
#[derive(Debug)]
pub struct VectorStatus {
    pub resident_tiles: usize,
    pub resident_bytes: usize,
    pub queued: usize,
    pub in_flight: bool,
    /// The last failure's text, while any tile there's room for is still failed; a setup failure's,
    /// for good.
    pub last_error: Option<String>,
    /// The tiles the last `want` asked for that have failed since they last arrived, whether or
    /// not they're due to be asked for again (docs/design/m8-data-status-2.md,
    /// m8-vector-retry.md). After a setup failure, all of them.
    pub failing: usize,
    /// The tiles the last `want` asked for that there is no room for: farther than those kept.
    pub no_room: usize,
}
pub struct VectorStream {
    shared: Arc<Shared>,
    results: Receiver<Completed>,
    thread: Option<JoinHandle<()>>,
    tiles: HashMap<TileKey, Arc<VectorTile>>,
    /// What the last `want` ranked each tile it asked for.
    ranks: HashMap<TileKey, f32>,
    /// The bytes of every tile of the region that has arrived, kept or not, so that one there is no
    /// room for isn't loaded over and over to find that out (m8-map-tiles-memory.md).
    sizes: HashMap<TileKey, usize>,
    failing: usize,
    no_room: usize,
}
impl VectorStream {
    pub fn new(config: VectorConfig) -> Result<Self> {
        let region = match &config {
            VectorConfig::Public { region, .. } | VectorConfig::Local { region, .. } => region.clone(),
        };
        Self::spawn(region, move |shared, send| run(shared, send, config))
    }
    /// A stream on `client`, for tests that drive the public source through a fake transport.
    #[cfg(test)]
    pub(super) fn with_client(region: VectorRegion, client: Client) -> Result<Self> {
        Self::spawn(region, move |shared, send| work(shared, send, Source::Public(client)))
    }
    fn spawn(
        region: VectorRegion,
        worker: impl FnOnce(Arc<Shared>, SyncSender<Completed>) + Send + 'static,
    ) -> Result<Self> {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                region,
                epoch: 0,
                wanted: Vec::new(),
                resident: HashSet::new(),
                inflight: None,
                delivered: HashSet::new(),
                shutdown: false,
                last_error: None,
                stopped: None,
                failed: HashMap::new(),
                refresh_source: false,
            }),
            ready: Condvar::new(),
        });
        let (send, results) = mpsc::sync_channel(RESULTS);
        let work = Arc::clone(&shared);
        let thread =
            thread::Builder::new().name("vector-scenery".into()).spawn(move || worker(work, send))?;
        Ok(Self {
            shared,
            results,
            thread: Some(thread),
            tiles: HashMap::new(),
            ranks: HashMap::new(),
            sizes: HashMap::new(),
            failing: 0,
            no_room: 0,
        })
    }
    /// Replaces queued demand; coalesces keys and discards work outside the explicit region.
    pub fn want(&mut self, keys: impl IntoIterator<Item = (TileKey, f32)>) -> usize {
        self.want_at(keys, WallClock.now())
    }
    /// `want` at `now`, in milliseconds since the epoch. A failed tile is queued again only once
    /// it's due, and counted failing until it arrives (m8-vector-retry.md). One that has been found
    /// too big for the room that nearer tiles leave is queued again only once they leave enough.
    fn want_at(&mut self, keys: impl IntoIterator<Item = (TileKey, f32)>, now: u64) -> usize {
        let mut q = self.shared.queue.lock().unwrap();
        let mut best: HashMap<TileKey, f32> = HashMap::new();
        let mut failing = HashSet::new();
        self.ranks.clear();
        for (key, priority) in keys {
            if !priority.is_finite() {
                continue;
            }
            let Ok(key) = vector_key(key) else {
                continue;
            };
            if !q.region.keys.contains(&key) {
                continue;
            }
            let rank = self.ranks.entry(key).or_insert(priority);
            *rank = rank.max(priority);
            if let Some(&again) = q.failed.get(&key) {
                failing.insert(key);
                if !again.due(now) {
                    continue;
                }
            }
            if self
                .tiles
                .get(&key)
                .is_some_and(|t| t.reusable_until.is_some_and(|until| until <= WallClock.now()))
            {
                self.tiles.remove(&key);
                q.resident.remove(&key);
            }
            if self.tiles.contains_key(&key) {
                continue;
            }
            let e = best.entry(key).or_insert(priority);
            *e = e.max(priority);
        }
        // One there's no room for isn't asked for, so its last failure is no news.
        let mut no_room: HashSet<TileKey> = best.keys().chain(&failing).copied().collect();
        no_room.retain(|&key| !self.has_room(key));
        best.retain(|key, _| !no_room.contains(key));
        failing.retain(|key| !no_room.contains(key));
        (self.failing, self.no_room) = (failing.len(), no_room.len());
        q.wanted = best.into_iter().collect();
        q.wanted.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let n = q.wanted.len();
        self.shared.ready.notify_all();
        n
    }
    /// Changes only scenery demand; stale worker results cannot publish into this region.
    pub fn set_region(&mut self, region: VectorRegion) {
        let mut q = self.shared.queue.lock().unwrap();
        q.epoch = q.epoch.wrapping_add(1);
        q.region = region;
        q.delivered.clear();
        q.wanted.clear();
        q.resident.clear();
        q.last_error = None;
        q.failed.clear();
        self.tiles.clear();
        self.sizes.clear();
        self.shared.ready.notify_all();
    }
    /// How far `key` stands from being kept, by the last `want`: the least wanted farthest, and one
    /// it didn't ask for past them all. The far sea's few small tiles stand nearest, as they do on
    /// the graphics card: they hold the sea to the horizon, and by distance would be the first to go.
    fn standing(&self, key: TileKey) -> f64 {
        if key.z == FAR_SEA_ZOOM {
            return f64::NEG_INFINITY;
        }
        self.ranks.get(&key).map_or(f64::INFINITY, |&rank| -f64::from(rank))
    }
    /// Whether `key`'s tile, of `bytes`, has room once every tile that stands farther goes.
    fn fits(&self, key: TileKey, bytes: usize) -> bool {
        let at = (self.standing(key), key);
        let nearer = self.tiles.iter().filter(|(k, _)| {
            let d = self.standing(**k);
            d.total_cmp(&at.0).then(k.cmp(&&at.1)).is_lt()
        });
        let (count, used) = nearer.fold((0, 0), |(n, sum), (_, t)| (n + 1, sum + t.decoded_bytes));
        count < MAX_RESIDENT_TILES && used + bytes <= MAX_RESIDENT_BYTES
    }
    /// Whether `key`'s tile would be kept if it came, as far as its size is known.
    fn has_room(&self, key: TileKey) -> bool {
        self.sizes.get(&key).is_none_or(|&bytes| self.fits(key, bytes))
    }
    /// The tiles to drop for `key`'s, of `bytes`: the farthest, and only ones farther than it. None
    /// if that isn't room enough.
    fn victims(&self, key: TileKey, bytes: usize) -> Option<Vec<TileKey>> {
        let others = || self.tiles.iter().filter(|(k, _)| **k != key);
        let plan = |limit, bytes, size: fn(&VectorTile) -> usize| {
            let used = others().map(|(_, t)| size(t)).sum();
            let residents = others().map(|(k, t)| (*k, size(t), self.standing(*k)));
            crate::residency::make_room(used, limit, key, bytes, self.standing(key), residents)
        };
        let by_bytes = plan(MAX_RESIDENT_BYTES, bytes, |t| t.decoded_bytes)?;
        let by_count = plan(MAX_RESIDENT_TILES, 1, |_| 1)?;
        // Both go farthest first, so the longer holds the other.
        Some(if by_bytes.len() > by_count.len() { by_bytes } else { by_count })
    }
    /// Moves the region without starting it again (buildings-along-the-route.md): tiles resident
    /// in both regions stay, and so do their failure records, so a tile that failed for good is
    /// asked for again only once it has left the region and come back. A result on its way for a
    /// tile the new region holds is delivered; one for a tile it doesn't isn't. Call `want` again.
    pub fn move_region(&mut self, region: VectorRegion) {
        let mut q = self.shared.queue.lock().unwrap();
        let keys = &region.keys;
        q.wanted.retain(|(k, _)| keys.contains(k));
        q.resident.retain(|k| keys.contains(k));
        q.failed.retain(|k, _| keys.contains(k));
        if q.failed.is_empty() {
            q.last_error = None;
        }
        self.tiles.retain(|k, _| keys.contains(k));
        self.sizes.retain(|k, _| keys.contains(k));
        q.region = region;
        self.shared.ready.notify_all();
    }
    /// Explicitly accept a freshly discovered public generation. Clears published scenery and
    /// stale results, keeping the hour's request budget and disk history. Call `want` again.
    pub fn refresh_source(&mut self) {
        let mut q = self.shared.queue.lock().unwrap();
        q.epoch = q.epoch.wrapping_add(1);
        q.refresh_source = true;
        q.delivered.clear();
        q.wanted.clear();
        q.failed.clear();
        q.resident.clear();
        q.last_error = None;
        self.tiles.clear();
        self.sizes.clear();
        self.shared.ready.notify_all();
    }
    pub fn tile(&self, key: TileKey) -> Option<Arc<VectorTile>> {
        self.tiles
            .get(&vector_key(key).ok()?)
            .filter(|t| t.reusable_until.is_none_or(|until| until > WallClock.now()))
            .map(Arc::clone)
    }
    pub fn status(&self) -> VectorStatus {
        let q = self.shared.queue.lock().unwrap();
        VectorStatus {
            resident_tiles: self.tiles.len(),
            resident_bytes: self.tiles.values().map(|t| t.decoded_bytes).sum(),
            queued: q.wanted.len(),
            in_flight: q.inflight.is_some(),
            last_error: q.stopped.clone().or_else(|| {
                (q.last_error.clone())
                    .filter(|_| q.failed.is_empty() || q.failed.keys().any(|&key| self.has_room(key)))
            }),
            failing: if q.stopped.is_some() { q.wanted.len() } else { self.failing },
            no_room: self.no_room,
        }
    }
    /// Takes at most eight results. No IO or decode is performed by this nonblocking call.
    pub fn poll(&mut self) -> Vec<VectorArrival> {
        self.poll_at(WallClock.now())
    }
    /// `poll` at `now`, in milliseconds since the epoch: when a failed tile may be asked for again
    /// counts from it.
    fn poll_at(&mut self, now: u64) -> Vec<VectorArrival> {
        let mut out = Vec::new();
        for _ in 0..RESULTS {
            let Ok(done) = self.results.try_recv() else {
                break;
            };
            let mut q = self.shared.queue.lock().unwrap();
            if q.inflight == Some((done.epoch, done.arrival.key)) {
                q.inflight = None;
            }
            q.delivered.remove(&(done.epoch, done.arrival.key));
            if done.epoch != q.epoch || !q.region.keys.contains(&done.arrival.key) {
                self.shared.ready.notify_all();
                continue;
            }
            q.wanted.retain(|(k, _)| *k != done.arrival.key);
            if done.arrival.result.is_ok() {
                q.failed.remove(&done.arrival.key);
                // The last failure's text stands while any tile is still failed
                // (m8-vector-retry.md, "Follow-up: the stale last error").
                if q.failed.is_empty() {
                    q.last_error = None;
                }
            }
            if let Ok(tile) = &done.arrival.result {
                self.sizes.insert(tile.key, tile.decoded_bytes);
                if done.arrival.origin != Some(TileOrigin::NetworkNoStore)
                    && let Some(victims) = self.victims(tile.key, tile.decoded_bytes)
                {
                    for victim in victims {
                        self.tiles.remove(&victim);
                        q.resident.remove(&victim);
                    }
                    self.tiles.insert(tile.key, Arc::clone(tile));
                    q.resident.insert(tile.key);
                }
            } else if let Err(e) = &done.arrival.result {
                q.last_error = Some(e.to_string());
                let before = q.failed.get(&done.arrival.key).copied();
                q.failed.insert(done.arrival.key, Again::after(e, before, now));
            }
            out.push(done.arrival);
            self.shared.ready.notify_all();
        }
        out
    }
    pub fn shutdown(&mut self) {
        self.shared.queue.lock().unwrap().shutdown = true;
        self.shared.ready.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
impl Drop for VectorStream {
    fn drop(&mut self) {
        self.shutdown();
    }
}
enum Source {
    Public(Client),
    Local(LocalPack),
}
/// A tile's inner tries: how many have failed, and when the next may go.
type Retries = HashMap<(u64, TileKey), (u8, u64)>;
/// What the worker does with a load's result (`error` is `None` for a tile): `Some(until)` holds
/// the tile and tries it again then; `None` sends the result out. A failure on the network is
/// tried four times, held 2, 4 and 8 s; the rate gate's `Deferred` holds without counting.
/// A result that goes out ends the tile's tries, so its next failure starts from the first
/// (m8-vector-retry.md, "Review polish").
fn after_load(
    retries: &mut Retries,
    epoch: u64,
    key: TileKey,
    error: Option<&VectorError>,
    now: u64,
) -> Option<u64> {
    let tries = retries.get(&(epoch, key)).map_or(0, |r| r.0);
    let held = match error {
        Some(VectorError::Deferred(until)) => Some((tries, *until)),
        Some(
            e @ (VectorError::Http(_)
            | VectorError::Unreached(_)
            | VectorError::Io(_)
            | VectorError::RetryAfter(_)),
        ) => {
            let tries = tries.saturating_add(1);
            (tries < 4).then(|| {
                let backoff = now.saturating_add(1000 * (1 << tries));
                match e {
                    VectorError::RetryAfter(until) => (tries, backoff.max(*until)),
                    _ => (tries, backoff),
                }
            })
        }
        _ => None,
    };
    match held {
        Some((tries, until)) => {
            retries.insert((epoch, key), (tries, until));
            Some(until)
        }
        None => {
            retries.remove(&(epoch, key));
            None
        }
    }
}
fn run(shared: Arc<Shared>, send: SyncSender<Completed>, config: VectorConfig) {
    let source = match config {
        VectorConfig::Public { cache_directory, offline, limits, .. } => {
            Disk::new(cache_directory.join(super::cache::CACHE_DIR), limits)
                .map(|d| Source::Public(Client::new(d, offline)))
        }
        VectorConfig::Local { directory, .. } => LocalPack::open(directory).map(Source::Local),
    };
    match source {
        Ok(source) => work(shared, send, source),
        Err(e) => shared.queue.lock().unwrap().stopped = Some(e.to_string()),
    }
}
/// The worker's loop: loads the wanted tiles from `source` one at a time and hands them out.
fn work(shared: Arc<Shared>, send: SyncSender<Completed>, mut source: Source) {
    let mut retries = Retries::new();
    loop {
        let (epoch, key, region, refresh_source) = {
            let mut q = shared.queue.lock().unwrap();
            loop {
                if q.shutdown {
                    return;
                }
                let now = WallClock.now();
                retries.retain(|(epoch, key), _| *epoch == q.epoch && q.wanted.iter().any(|(k, _)| k == key));
                if q.inflight.is_none()
                    && let Some((key, _)) = q.wanted.iter().find(|(k, _)| {
                        !q.resident.contains(k)
                            && !q.delivered.contains(&(q.epoch, *k))
                            && retries.get(&(q.epoch, *k)).is_none_or(|(_, until)| *until <= now)
                    })
                {
                    let key = *key;
                    let epoch = q.epoch;
                    q.inflight = Some((epoch, key));
                    let refresh_source = std::mem::take(&mut q.refresh_source);
                    break (epoch, key, q.region.clone(), refresh_source);
                }
                q = shared.ready.wait_timeout(q, Duration::from_millis(100)).unwrap().0;
            }
        };
        if refresh_source && let Source::Public(c) = &mut source {
            c.refresh_source();
        }
        let loaded = match &mut source {
            Source::Public(c) => c.load(&region, key),
            Source::Local(p) => p
                .read(key)
                .and_then(|b| decode_tile(key, &p.generation, &b))
                .map(|t| (t, TileOrigin::LocalPack)),
        };
        if after_load(&mut retries, epoch, key, loaded.as_ref().err(), WallClock.now()).is_some() {
            let mut q = shared.queue.lock().unwrap();
            if q.inflight == Some((epoch, key)) {
                q.inflight = None;
            }
            continue;
        }
        let arrival = match loaded {
            Ok((tile, origin)) => VectorArrival { key, result: Ok(Arc::new(tile)), origin: Some(origin) },
            Err(e) => VectorArrival { key, result: Err(e), origin: None },
        };
        let mut completed = Completed { epoch, arrival };
        loop {
            let mut q = shared.queue.lock().unwrap();
            if q.shutdown {
                return;
            }
            if q.epoch != epoch || !q.wanted.iter().any(|(k, _)| *k == key) {
                if q.inflight == Some((epoch, key)) {
                    q.inflight = None;
                }
                break;
            }
            // Sent under the lock, so `poll` cannot take the result before it is marked delivered.
            match send.try_send(completed) {
                Ok(()) => {
                    if q.inflight == Some((epoch, key)) {
                        q.inflight = None;
                    }
                    q.delivered.insert((epoch, key));
                    break;
                }
                Err(TrySendError::Disconnected(_)) => return,
                Err(TrySendError::Full(c)) => {
                    completed = c;
                    let _ = shared.ready.wait_timeout(q, Duration::from_millis(25)).unwrap();
                }
            }
        }
    }
}
#[cfg(test)]
mod tests;
