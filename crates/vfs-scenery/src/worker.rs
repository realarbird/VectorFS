use crate::*;
use glam::DVec3;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use vfs_world::{WorldTerrain, tiles::TileKey, vector::VectorTile};
#[derive(Clone, Debug, Default)]
pub struct SceneryStatus {
    pub wanted: usize,
    pub pending: usize,
    pub prepared_tiles: usize,
    pub gpu_tiles: usize,
    pub gpu_bytes: usize,
    pub deferred_tiles: usize,
    pub evictions: u64,
    pub buildings: usize,
    pub last_build_micros: u64,
    pub last_mesh: MeshStats,
    pub cpu_error: Option<String>,
    pub gpu_error: Option<String>,
}
struct State {
    serial: u64,
    inputs: BTreeMap<TileKey, Arc<VectorTile>>,
    focus: Option<DVec3>,
    camera: Option<DVec3>,
    retry: BTreeSet<TileKey>,
    stop: bool,
    status: SceneryStatus,
}
struct Shared {
    state: Mutex<State>,
    ready: Condvar,
}
pub(crate) struct Ready {
    pub tile: Arc<VectorTile>,
    pub result: Result<BuildingMesh>,
}
/// Input handle shared with the application. `want` replaces/coalesces the active tile set;
/// all projection, surface sampling, validation and meshing happen on its single worker.
pub struct SceneryLink {
    shared: Arc<Shared>,
    results: Mutex<Receiver<Ready>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}
impl SceneryLink {
    pub fn new(world: Arc<WorldTerrain>) -> Result<Arc<Self>> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                serial: 0,
                inputs: BTreeMap::new(),
                focus: None,
                camera: None,
                retry: BTreeSet::new(),
                stop: false,
                status: SceneryStatus::default(),
            }),
            ready: Condvar::new(),
        });
        let (send, results) = mpsc::sync_channel(2);
        let work = Arc::clone(&shared);
        let thread =
            thread::Builder::new().name("building-mesher".into()).spawn(move || run(work, world, send))?;
        Ok(Arc::new(Self { shared, results: Mutex::new(results), thread: Mutex::new(Some(thread)) }))
    }
    pub fn want(&self, tiles: impl IntoIterator<Item = Arc<VectorTile>>) -> Result<()> {
        let mut inputs = BTreeMap::new();
        let mut generation = None;
        for tile in tiles {
            if tile.key.z != 14 || TileKey::new(tile.key.z, tile.key.x, tile.key.y).is_err() {
                return Err(SceneryError::Invalid("wanted key"));
            }
            if generation.as_ref().is_some_and(|g| g != &tile.generation) {
                return Err(SceneryError::Invalid("mixed scenery generations"));
            }
            generation = Some(tile.generation.clone());
            inputs.insert(tile.key, tile);
            if inputs.len() > MAX_TILES {
                return Err(SceneryError::Limit("wanted tiles"));
            }
        }
        let mut s = self.shared.state.lock().unwrap();
        if s.inputs.len() == inputs.len()
            && s.inputs.iter().all(|(k, v)| inputs.get(k).is_some_and(|t| Arc::ptr_eq(t, v)))
        {
            return Ok(());
        }
        s.inputs = inputs;
        s.serial = s.serial.wrapping_add(1);
        s.status.wanted = s.inputs.len();
        s.status.pending = s.inputs.len();
        self.shared.ready.notify_all();
        Ok(())
    }
    pub fn status(&self) -> SceneryStatus {
        self.shared.state.lock().unwrap().status.clone()
    }
    /// Prioritize building around this ECEF point. Set each frame from the aircraft position.
    /// Without an explicit focus, the geometry pass follows its current camera instead.
    pub fn set_focus(&self, focus: DVec3) -> Result<()> {
        if !focus.is_finite() {
            return Err(SceneryError::Invalid("nonfinite scenery focus"));
        }
        self.shared.state.lock().unwrap().focus = Some(focus);
        Ok(())
    }
    pub(crate) fn snapshot(&self, camera: DVec3) -> (u64, BTreeMap<TileKey, Arc<VectorTile>>, DVec3) {
        let mut s = self.shared.state.lock().unwrap();
        s.camera = Some(camera);
        (s.serial, s.inputs.clone(), s.focus.unwrap_or(camera))
    }
    pub(crate) fn retry(&self, key: TileKey) {
        let mut s = self.shared.state.lock().unwrap();
        if s.inputs.contains_key(&key) && s.retry.insert(key) {
            s.status.pending = (s.status.pending + 1).min(s.inputs.len());
        }
        self.shared.ready.notify_all();
    }
    pub(crate) fn poll(&self) -> Option<Ready> {
        self.results.lock().unwrap().try_recv().ok()
    }
    pub(crate) fn gpu_status(
        &self,
        tiles: usize,
        bytes: usize,
        buildings: usize,
        deferred: usize,
        evictions: u64,
        error: Option<String>,
    ) {
        let mut s = self.shared.state.lock().unwrap();
        s.status.gpu_tiles = tiles;
        s.status.gpu_bytes = bytes;
        s.status.deferred_tiles = deferred;
        s.status.evictions = evictions;
        s.status.buildings = buildings;
        s.status.gpu_error = error;
    }
    pub fn shutdown(&self) {
        self.shared.state.lock().unwrap().stop = true;
        self.shared.ready.notify_all();
        if let Some(t) = self.thread.lock().unwrap().take() {
            let _ = t.join();
        }
    }
}
impl Drop for SceneryLink {
    fn drop(&mut self) {
        self.shutdown();
    }
}
struct Built {
    tile: Arc<VectorTile>,
    stamp: Option<SurfaceStamp>,
}
fn run(shared: Arc<Shared>, world: Arc<WorldTerrain>, send: SyncSender<Ready>) {
    let mut built: BTreeMap<TileKey, Built> = BTreeMap::new();
    let mut last_surface = world.snapshot();
    loop {
        let (inputs, focus) = {
            let mut s = shared.state.lock().unwrap();
            if s.stop {
                return;
            }
            for key in std::mem::take(&mut s.retry) {
                built.remove(&key);
            }
            (s.inputs.clone(), s.focus.or(s.camera))
        };
        built.retain(|k, b| inputs.get(k).is_some_and(|t| Arc::ptr_eq(t, &b.tile)));
        let surface = world.snapshot();
        if !Arc::ptr_eq(&surface, &last_surface) {
            built.retain(|_, b| b.stamp.as_ref().is_none_or(|stamp| !stamp.outdated(&surface)));
            last_surface = Arc::clone(&surface);
        }
        {
            let mut s = shared.state.lock().unwrap();
            s.status.prepared_tiles = built.len();
            s.status.pending = inputs.len() - built.len();
        }
        let Some(tile) = inputs
            .iter()
            .filter(|(k, _)| !built.contains_key(k))
            .min_by(|(a, _), (b, _)| {
                let distance = |k| focus.map_or(0.0, |f| crate::mesh::tile_centre(k).distance_squared(f));
                distance(**a).total_cmp(&distance(**b)).then(a.cmp(b))
            })
            .map(|(_, t)| Arc::clone(t))
        else {
            let s = shared.state.lock().unwrap();
            if s.stop {
                return;
            }
            let _ = shared.ready.wait_timeout(s, Duration::from_millis(100)).unwrap();
            continue;
        };
        let result = build_buildings(&tile, &surface);
        let stamp = result.as_ref().ok().map(|m| m.stamp.clone());
        if stamp.as_ref().is_some_and(|s| s.outdated(&world.snapshot())) {
            continue;
        }
        if let Ok(m) = &result {
            let mut s = shared.state.lock().unwrap();
            s.status.last_build_micros = m.build_micros;
            s.status.last_mesh = m.stats;
            s.status.cpu_error = None;
        } else if let Err(e) = &result {
            shared.state.lock().unwrap().status.cpu_error = Some(e.to_string());
        }
        let mut ready = Ready { tile: Arc::clone(&tile), result };
        loop {
            {
                let s = shared.state.lock().unwrap();
                if s.stop {
                    return;
                }
                if !s.inputs.get(&tile.key).is_some_and(|t| Arc::ptr_eq(t, &tile)) {
                    break;
                }
            }
            if stamp.as_ref().is_some_and(|s| s.outdated(&world.snapshot())) {
                break;
            }
            match send.try_send(ready) {
                Ok(()) => {
                    built.insert(tile.key, Built { tile, stamp });
                    break;
                }
                Err(TrySendError::Disconnected(_)) => return,
                Err(TrySendError::Full(r)) => {
                    ready = r;
                    let s = shared.state.lock().unwrap();
                    if s.stop {
                        return;
                    }
                    let _ = shared.ready.wait_timeout(s, Duration::from_millis(25)).unwrap();
                }
            }
        }
    }
}
