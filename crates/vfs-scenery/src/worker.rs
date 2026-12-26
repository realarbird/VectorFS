use crate::{
    airside::{FoundBuildings, airside},
    *,
};
use glam::DVec3;
use std::sync::Weak;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use vfs_world::{
    SurfaceSnapshot, WaterFloors, WorldTerrain,
    stream::ancestor,
    tiles::{CONTACT_ZOOM, TileKey},
    vector::{FAR_SEA_ZOOM, VECTOR_ZOOM, VectorTile},
};
/// How long a tile waits at most while the ground is still arriving
/// (`SceneryLink::set_ground_settling`): one on ground that may yet refine for its first build,
/// and a built one whose ground changed to be built again, its old mesh drawn meanwhile. Built as
/// each level of the ground lands, KBOS's 90 tiles took 213 builds in a capture flight, some near
/// the start 14 times (Antigravity's KJAC diagnosis found the same). The wait bounds how long a
/// flight that never stops fetching ground keeps a tile from being built; in a capture flight the
/// ground never settled, and 30 s took longer than 10. An estimate.
const GROUND_PATIENCE: Duration = Duration::from_secs(10);
/// Whether a tile stands on ground that won't refine: a far-sea tile on none, a z14 tile on its own
/// contact-zoom elevation tile (the two zooms are one).
fn final_ground(surface: &SurfaceSnapshot, key: TileKey) -> bool {
    key.z == FAR_SEA_ZOOM
        || (key.z >= CONTACT_ZOOM && surface.tiles().contains_key(&ancestor(key, CONTACT_ZOOM)))
}
#[derive(Clone, Debug, Default)]
pub struct SceneryStatus {
    pub wanted: usize,
    pub pending: usize,
    pub prepared_tiles: usize,
    pub gpu_tiles: usize,
    /// Of them, those built far off (mesh.rs's `Detail::Far`).
    pub far_tiles: usize,
    pub gpu_bytes: usize,
    pub deferred_tiles: usize,
    pub evictions: u64,
    pub buildings: usize,
    /// Streetlamps in the resident tiles.
    pub lamps: usize,
    /// Trees in the resident tiles.
    pub trees: usize,
    pub last_build_micros: u64,
    /// Tiles built since the mesher started, and builds thrown away because the ground changed
    /// under them before they were handed over (each is built again on the new ground).
    pub builds: u64,
    pub discarded: u64,
    pub last_mesh: MeshStats,
    pub cpu_error: Option<String>,
    pub gpu_error: Option<String>,
}
struct State {
    serial: u64,
    /// Bumped when the exclusion masks change, so every tile is built again and results built
    /// before are dropped.
    exclusion_serial: u64,
    /// Bumped when the near region changes, so the far-sea tiles, which alone read it, are built
    /// again and their results built before are dropped (buildings-along-the-route.md).
    near_serial: u64,
    exclusions: Arc<[ExclusionPolygon]>,
    /// The near region's z14 tiles, whose sea the far-sea tiles leave to them.
    near: Arc<BTreeSet<TileKey>>,
    /// Whether the ground is still arriving, as the application last said.
    ground_settling: bool,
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
    pub exclusion_serial: u64,
    pub near_serial: u64,
    pub result: Result<BuildingMesh>,
}
/// Input handle shared with the application. `want` replaces/coalesces the active tile set;
/// all projection, surface sampling, validation and meshing happen on its single worker.
pub struct SceneryLink {
    shared: Arc<Shared>,
    results: Mutex<Receiver<Ready>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    floors: Arc<WaterFloors>,
    /// Calendar day of the year (0 to 365, Jan 1 = 0) stored as `f32::to_bits()`, read into
    /// each tile's draw uniform without rebuilding tiles.
    day_of_year: AtomicU32,
}
impl SceneryLink {
    pub fn new(world: Arc<WorldTerrain>) -> Result<Arc<Self>> {
        Self::with_floors(world, WaterFloors::new())
    }
    /// Like [`Self::new`], handing each near tile's drawn water to `floors` as its mesh goes to
    /// the pass, and dropping the water of tiles no longer wanted, for the terrain to hold its
    /// ground under (vfs-world's `water_floors`).
    pub fn with_floors(world: Arc<WorldTerrain>, floors: Arc<WaterFloors>) -> Result<Arc<Self>> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                serial: 0,
                exclusion_serial: 0,
                near_serial: 0,
                exclusions: Arc::from([]),
                near: Arc::default(),
                ground_settling: false,
                inputs: BTreeMap::new(),
                focus: None,
                camera: None,
                retry: BTreeSet::new(),
                stop: false,
                status: SceneryStatus::default(),
            }),
            ready: Condvar::new(),
        });
        // As many finished meshes as the pass may upload in a frame wait for it, so the mesher
        // builds on while a slow frame renders. With room for two, a software renderer's frames,
        // a second or so apart, held the mesher to two builds a frame, about 1.4 a second, where
        // it builds a KBOS tile in 30 ms idle.
        let (send, results) = mpsc::sync_channel(crate::pass::MAX_TILE_UPLOADS);
        let work = Arc::clone(&shared);
        let water = Arc::clone(&floors);
        let thread = thread::Builder::new()
            .name("building-mesher".into())
            .spawn(move || run(work, world, send, water))?;
        Ok(Arc::new(Self {
            shared,
            results: Mutex::new(results),
            thread: Mutex::new(Some(thread)),
            floors,
            day_of_year: AtomicU32::new(SUMMER_DAY_OF_YEAR.to_bits()),
        }))
    }
    /// Sets the calendar day of the year (0 to 365, Jan 1 = 0) used for seasonal tree foliage.
    /// Applies on the next frame's draw uniform without rebuilding any tiles.
    pub fn set_day_of_year(&self, day: f32) {
        let wrapped = if day.is_finite() { day.rem_euclid(365.0) } else { SUMMER_DAY_OF_YEAR };
        self.day_of_year.store(wrapped.to_bits(), Ordering::Relaxed);
    }
    /// Current calendar day of the year (0 to 365, Jan 1 = 0) for seasonal tree foliage.
    pub fn day_of_year(&self) -> f32 {
        f32::from_bits(self.day_of_year.load(Ordering::Relaxed))
    }
    /// The drawn water of the tiles built, for the terrain.
    pub fn floors(&self) -> Arc<WaterFloors> {
        Arc::clone(&self.floors)
    }
    /// Replaces the active building exclusion footprints. Passing an equal list is a no-op;
    /// otherwise wanted tiles are rebuilt on the worker against the new mask.
    pub fn set_exclusions(&self, exclusions: Vec<ExclusionPolygon>) -> Result<()> {
        if exclusions.len() > MAX_EXCLUSIONS {
            return Err(SceneryError::Limit("exclusions"));
        }
        let mut s = self.shared.state.lock().unwrap();
        if s.exclusions.as_ref() == exclusions.as_slice() {
            return Ok(());
        }
        s.exclusions = Arc::from(exclusions);
        s.exclusion_serial = s.exclusion_serial.wrapping_add(1);
        s.serial = s.serial.wrapping_add(1);
        s.status.pending = s.inputs.len();
        self.shared.ready.notify_all();
        Ok(())
    }
    /// Sets the near region's z14 tiles (`VectorRegion::around`, `VectorRegion::route`), whose sea
    /// the far-sea tiles leave to them. Passing an equal set is a no-op; otherwise the far-sea
    /// tiles are built again, and only they: no other tile reads the set.
    pub fn set_near(&self, near: impl IntoIterator<Item = TileKey>) -> Result<()> {
        let mut keys = BTreeSet::new();
        for key in near {
            if key.z != VECTOR_ZOOM || TileKey::new(key.z, key.x, key.y).is_err() {
                return Err(SceneryError::Invalid("near key"));
            }
            keys.insert(key);
            if keys.len() > MAX_TILES {
                return Err(SceneryError::Limit("near tiles"));
            }
        }
        let mut s = self.shared.state.lock().unwrap();
        if *s.near == keys {
            return Ok(());
        }
        s.near = Arc::new(keys);
        s.near_serial = s.near_serial.wrapping_add(1);
        s.serial = s.serial.wrapping_add(1);
        let far = s.inputs.keys().filter(|k| k.z == FAR_SEA_ZOOM).count();
        s.status.pending = (s.status.pending + far).min(s.inputs.len());
        self.shared.ready.notify_all();
        Ok(())
    }
    /// Whether elevation is still arriving. While it is, a tile on ground that may yet refine
    /// waits, up to `GROUND_PATIENCE`, rather than be built once for each level that lands; a tile
    /// on its own contact-zoom raster, or on none (the far sea), is built at once.
    pub fn set_ground_settling(&self, settling: bool) {
        let mut s = self.shared.state.lock().unwrap();
        if s.ground_settling != settling {
            s.ground_settling = settling;
            self.shared.ready.notify_all();
        }
    }
    pub fn want(&self, tiles: impl IntoIterator<Item = Arc<VectorTile>>) -> Result<()> {
        let mut inputs = BTreeMap::new();
        let mut generation = None;
        for tile in tiles {
            if !matches!(tile.key.z, VECTOR_ZOOM | FAR_SEA_ZOOM)
                || TileKey::new(tile.key.z, tile.key.x, tile.key.y).is_err()
            {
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
    /// The serial, the wanted tiles, the focus, and the exclusion and near serials a result must
    /// match to be drawn.
    pub(crate) fn snapshot(
        &self,
        camera: DVec3,
    ) -> (u64, BTreeMap<TileKey, Arc<VectorTile>>, DVec3, (u64, u64)) {
        let mut s = self.shared.state.lock().unwrap();
        s.camera = Some(camera);
        (s.serial, s.inputs.clone(), s.focus.unwrap_or(camera), (s.exclusion_serial, s.near_serial))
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
    /// Sets the status the GPU side reports: its residents, their bytes, buildings and lamps,
    /// deferred tiles, evictions and error.
    pub(crate) fn gpu_status(&self, report: impl FnOnce(&mut SceneryStatus)) {
        report(&mut self.shared.state.lock().unwrap().status);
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
    detail: Detail,
    stamp: Option<SurfaceStamp>,
    /// The neighbours its bridges and its surf looked to, as they were when it was built.
    neighbours: Vec<(TileKey, Option<Arc<VectorTile>>)>,
    /// Its airport buildings (airside.rs), and all the neighbours they were last told from, which it doesn't
    /// keep.
    airside: FoundBuildings,
    around: Vec<(TileKey, Option<Weak<VectorTile>>)>,
}
/// The tiles around `key` that are at hand.
fn around(key: TileKey, inputs: &BTreeMap<TileKey, Arc<VectorTile>>) -> Vec<&VectorTile> {
    key.neighbours().filter_map(|k| inputs.get(&k).map(|t| t.as_ref())).collect()
}
/// All the tiles around `key`, there or not, to tell later whether one has changed.
fn seen_around(
    key: TileKey,
    inputs: &BTreeMap<TileKey, Arc<VectorTile>>,
) -> Vec<(TileKey, Option<Weak<VectorTile>>)> {
    key.neighbours().map(|k| (k, inputs.get(&k).map(Arc::downgrade))).collect()
}
fn run(shared: Arc<Shared>, world: Arc<WorldTerrain>, send: SyncSender<Ready>, floors: Arc<WaterFloors>) {
    let mut built: BTreeMap<TileKey, Built> = BTreeMap::new();
    let mut last_surface = world.snapshot();
    let mut last_exclusion_serial = 0_u64;
    let mut last_near_serial = 0_u64;
    // Since when each tile waiting for its ground to settle has waited, and the tiles to build again
    // because their ground changed.
    let mut waiting: BTreeMap<TileKey, Instant> = BTreeMap::new();
    let mut stale: BTreeSet<TileKey> = BTreeSet::new();
    // The detail each wanted tile is to be built at, by its distance from the focus (mesh.rs's
    // `detail_for`).
    let mut details: BTreeMap<TileKey, Detail> = BTreeMap::new();
    loop {
        let (inputs, focus, exclusions, near, exclusion_serial, near_serial, settling) = {
            let mut s = shared.state.lock().unwrap();
            if s.stop {
                return;
            }
            for key in std::mem::take(&mut s.retry) {
                built.remove(&key);
            }
            (
                s.inputs.clone(),
                s.focus.or(s.camera),
                Arc::clone(&s.exclusions),
                Arc::clone(&s.near),
                s.exclusion_serial,
                s.near_serial,
                s.ground_settling,
            )
        };
        if exclusion_serial != last_exclusion_serial {
            built.clear();
            stale.clear();
            last_exclusion_serial = exclusion_serial;
        }
        if near_serial != last_near_serial {
            built.retain(|k, _| k.z != FAR_SEA_ZOOM);
            last_near_serial = near_serial;
        }
        // Whether the masks and the near region `tile` was built for are still the current ones.
        let current = |s: &State, key: TileKey| {
            s.exclusion_serial == exclusion_serial && (key.z != FAR_SEA_ZOOM || s.near_serial == near_serial)
        };
        built.retain(|k, b| inputs.get(k).is_some_and(|t| Arc::ptr_eq(t, &b.tile)));
        floors.retain(|k| inputs.contains_key(k));
        // A tile whose bridges or surf looked to a neighbour that has since arrived or changed is
        // built again, as one whose ground changed is. So is one whose airport buildings its neighbours
        // now tell otherwise.
        built.retain(|k, b| {
            let current = b.neighbours.iter().all(|(n, seen)| match (inputs.get(n), seen) {
                (Some(now), Some(then)) => Arc::ptr_eq(now, then),
                (now, then) => now.is_none() && then.is_none(),
            }) && {
                let same = b.around.iter().all(|(n, seen)| match (inputs.get(n), seen) {
                    (Some(now), Some(then)) => Arc::as_ptr(now) == then.as_ptr(),
                    (now, then) => now.is_none() && then.is_none(),
                });
                same || {
                    b.around = seen_around(*k, &inputs);
                    airside(&b.tile, &around(*k, &inputs)) == b.airside
                }
            };
            if !current {
                stale.insert(*k);
            }
            current
        });
        let surface = world.snapshot();
        if !Arc::ptr_eq(&surface, &last_surface) {
            built.retain(|k, b| {
                let current = b.stamp.as_ref().is_none_or(|stamp| !stamp.outdated(&surface));
                if !current {
                    stale.insert(*k);
                }
                current
            });
            last_surface = Arc::clone(&surface);
        }
        // A tile whose detail the focus has moved across is built again at the other; its old mesh
        // is drawn meanwhile.
        details.retain(|k, _| inputs.contains_key(k));
        if let Some(focus) = focus {
            for &key in inputs.keys() {
                let detail = crate::mesh::detail_for(key, focus, details.get(&key).copied());
                details.insert(key, detail);
            }
        }
        built.retain(|k, b| details.get(k).is_none_or(|d| *d == b.detail));
        let now = Instant::now();
        waiting.retain(|k, _| inputs.contains_key(k) && !built.contains_key(k));
        stale.retain(|k| inputs.contains_key(k) && !built.contains_key(k));
        {
            let mut s = shared.state.lock().unwrap();
            if s.exclusion_serial == exclusion_serial && s.near_serial == near_serial {
                s.status.prepared_tiles = built.len();
                s.status.pending = inputs.len() - built.len();
            }
        }
        // While the ground arrives, a tile's first build on final ground goes at once. A tile on
        // ground that may yet refine, and one to build again because its ground changed (the old
        // mesh stays drawn meanwhile), waits until the ground has settled, or GROUND_PATIENCE: a
        // tile at KBOS's south-west corner was built 14 times as the ground past its edges, under
        // its buildings' and roads' ends, came in level by level.
        let Some(tile) = inputs
            .iter()
            .filter(|(k, _)| !built.contains_key(k))
            .filter(|(k, _)| {
                let waits = settling && (stale.contains(*k) || !final_ground(&surface, **k));
                !waits || now.duration_since(*waiting.entry(**k).or_insert(now)) >= GROUND_PATIENCE
            })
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
            if s.exclusion_serial != exclusion_serial || s.near_serial != near_serial {
                continue;
            }
            let _ = shared.ready.wait_timeout(s, Duration::from_millis(100)).unwrap();
            continue;
        };
        let detail = details.get(&tile.key).copied().unwrap_or_default();
        let result = if tile.key.z == FAR_SEA_ZOOM {
            build_far_sea(&tile, &surface, &near)
        } else {
            build_scenery_at(&tile, &around(tile.key, &inputs), &surface, &exclusions, detail)
        };
        let stamp = result.as_ref().ok().map(|m| m.stamp.clone());
        let neighbours: Vec<(TileKey, Option<Arc<VectorTile>>)> = result
            .as_ref()
            .map(|m| m.neighbours.iter().map(|&k| (k, inputs.get(&k).cloned())).collect())
            .unwrap_or_default();
        let airside = result.as_ref().map(|m| m.airside.clone()).unwrap_or_default();
        let around = if tile.key.z == FAR_SEA_ZOOM { Vec::new() } else { seen_around(tile.key, &inputs) };
        let water = result.as_ref().ok().map(|m| m.floors.clone());
        if stamp.as_ref().is_some_and(|s| s.outdated(&world.snapshot())) {
            let mut s = shared.state.lock().unwrap();
            s.status.builds += 1;
            s.status.discarded += 1;
            continue;
        }
        {
            let mut s = shared.state.lock().unwrap();
            s.status.builds += 1;
            if !current(&s, tile.key) {
                continue;
            }
            if let Ok(m) = &result {
                s.status.last_build_micros = m.build_micros;
                s.status.last_mesh = m.stats;
                s.status.cpu_error = None;
            } else if let Err(e) = &result {
                s.status.cpu_error = Some(e.to_string());
            }
        }
        let mut ready = Ready { tile: Arc::clone(&tile), exclusion_serial, near_serial, result };
        loop {
            {
                let s = shared.state.lock().unwrap();
                if s.stop {
                    return;
                }
                if !current(&s, tile.key) || !s.inputs.get(&tile.key).is_some_and(|t| Arc::ptr_eq(t, &tile)) {
                    break;
                }
            }
            if stamp.as_ref().is_some_and(|s| s.outdated(&world.snapshot())) {
                break;
            }
            match send.try_send(ready) {
                Ok(()) => {
                    if let Some(water) = water {
                        floors.set(tile.key, water);
                    }
                    built.insert(tile.key, Built { tile, detail, stamp, neighbours, airside, around });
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
