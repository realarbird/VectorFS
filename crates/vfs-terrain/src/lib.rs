//! Streamed terrain: a Web Mercator quadtree drawn as ECEF meshes with satellite imagery.
//!
//! Heights come from the same [`SurfaceSnapshot`] physics samples, runway patches included, so the
//! drawn ground and the ground the wheels touch agree to the mesh spacing. Nodes split by
//! screen-space size, and a node is replaced by its children only once all of them can draw, so
//! the ground never shows holes while tiles stream in. Nodes in use are kept, so it never falls back
//! to a coarser node either.

mod bc7;
mod imagery;
mod landcover;
mod mesh;
mod room;
pub mod season;

use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Vec4};
use vfs_render::{
    FrameView, GeometryPass, Gpu, Hot, Reloads, SNOW_MAP_WGSL, Shader, VIEW_WGSL, depth_state,
    gbuffer_targets,
};
use vfs_world::tiles::TileKey;
use vfs_world::{SurfaceSnapshot, WaterFloors, WorldTerrain};

use room::Room;

pub use imagery::ATTRIBUTION;

const SHADER: Shader = vfs_render::shader!("shaders/terrain.wgsl");
const ROOT_ZOOM: u8 = 2;
const MAX_ZOOM: u8 = 18;
/// A node splits when one grid cell would cover more pixels than this. Eight cells span one
/// imagery texel row, so this also keeps imagery near one texel per pixel.
const SPLIT_PIXELS: f64 = 7.0;
/// The draws a frame has room for at first, the camera's nodes and those only shadows draw. A window of
/// more pixels needs more, and [`Draws`] makes room.
const FIRST_DRAWS: usize = 3072;
/// Uniform slots must sit on this alignment for dynamic offsets.
const DRAW_STRIDE: u64 = 256;
/// How long a frame spends building terrain nodes, by default: about a third of a 60 Hz frame
/// over a second's frames. A capture waiting for the ground to settle can allow more
/// ([`TerrainLink::set_build_time`]), as its frames come a second apart on a software renderer.
pub const BUILD_TIME: Duration = Duration::from_millis(6);
/// Built nodes kept: twice those in use, within these limits (docs/design/m8-ground-pieces.md). None used
/// in the last two frames is let go, so more are kept while more are in use.
const ROOM: std::ops::RangeInclusive<usize> = 4000..=12_000;
const TIMES: f32 = 2.0;
/// Polar radius: the horizon test uses the smallest sphere inside the ellipsoid.
const OCCLUDER_RADIUS: f64 = 6_356_752.0;
/// Heights every terrain surface lies between, metres above the ellipsoid.
const ANY_HEIGHT: (f64, f64) = (-500.0, 9000.0);
/// Most spheres kept at [`ANY_HEIGHT`] before they're all dropped: as many as a map holds in 0.4 MB. One
/// more and it takes twice that.
const MAX_WIDE: usize = 7_168;
/// Ground the camera doesn't draw casts at this many shadow texels per grid cell, coarser than the
/// view's own detail: it is never a receiver, and its shadows reach the view from far off.
const CASTER_SPLIT_TEXELS: f64 = 32.0;
/// Coarser than this many times its split size, an unseen node would cast its own approximation
/// of the ground over a large area, so it waits for its children instead.
const CASTER_COARSEST: f64 = 4.0;
/// Fraction of the previous cascade's split inside which a drawn node never samples this cascade
/// (radial distance is a conservative stand-in for view-axis depth, with 10% margin for lifted
/// edge fallthrough).
const CASTER_SPLIT_MARGIN: f64 = 0.9;
/// Build priority of nodes only shadows want: behind everything the camera wants.
const CASTER_PRIORITY: f64 = 0.5;
/// A terrain caster is drawn into a shadow map with the strided grid ([`mesh::coarse_surface_indices`])
/// only where that moves its surface by at most this many of the map's texels
/// ([`mesh::coarse_error`]): flat ground then casts with a quarter of the triangles, while ridges and
/// steep ground keep their shape, so lit ground can't shadow itself by more than the bias allows
/// and a far ridge's shadow keeps its edge. 0.5 was no faster and showed in low-sun views.
const COARSE_ERROR_TEXELS: f32 = 0.25;
/// The fraction of a node's priority its neighbours' elevation is asked for at ([`elevation_wants`]).
const NEIGHBOUR_PRIORITY: f32 = 0.5;
/// The period the ground's detail repeats with in ECEF, metres, each way (terrain.wgsl's
/// DETAIL_PERIOD_M): a multiple of every octave's cell, so that a node's centre taken modulo it,
/// in double precision here, carries the pattern on unbroken from node to node.
const DETAIL_PERIOD_M: f64 = 4096.0;
/// The longest wavelength of the near-ground detail (terrain.wgsl's DETAIL_LONGEST_M), which
/// fades in at 1.5 pixels a wavelength: where a node's ground spans more than this a pixel, no
/// detail shows on it, so it doesn't ask for land cover.
const DETAIL_LONGEST_M: f64 = 4.0;
const COVER_FOOTPRINT_M: f64 = DETAIL_LONGEST_M / 1.5;
/// A node with no imagery yet draws the neutral ground, with nothing finer to keep: its texels,
/// metres, as large as the coarsest detail and more.
const NEUTRAL_TEXEL_M: f64 = 1.0e4;

/// What the terrain shares with whoever streams elevation: the published surface it reads, and
/// the elevation tiles it would like next.
pub struct TerrainLink {
    pub world: Arc<WorldTerrain>,
    wanted: Mutex<Vec<(TileKey, f32)>>,
    /// Nodes waiting for a mesh plus imagery tiles still to arrive, as of the last frame.
    pending: AtomicUsize,
    /// The same, in its parts: nodes left unbuilt, imagery tiles asked for, imagery tiles waiting
    /// to upload, and land-cover tiles asked for or waiting to upload.
    parts: Mutex<[usize; 4]>,
    /// Imagery and land-cover tiles the last frame wanted that are failing.
    failing: Mutex<Failing>,
    /// How long a frame may spend building nodes, microseconds.
    build_time: AtomicU64,
    /// The scenery's drawn water, which the nodes hold their ground under (vfs-world's
    /// `water_floors`; docs/design/water-ground.md).
    floors: Arc<WaterFloors>,
}

impl TerrainLink {
    pub fn new(world: Arc<WorldTerrain>) -> Arc<Self> {
        Arc::new(Self {
            world,
            wanted: Mutex::new(Vec::new()),
            pending: AtomicUsize::new(usize::MAX),
            parts: Mutex::new([0; 4]),
            failing: Mutex::new(Failing::default()),
            build_time: AtomicU64::new(BUILD_TIME.as_micros() as u64),
            floors: WaterFloors::new(),
        })
    }

    /// The water floors the nodes read, for the scenery to write.
    pub fn floors(&self) -> Arc<WaterFloors> {
        Arc::clone(&self.floors)
    }

    /// Elevation tiles the renderer asked for last frame, with priorities.
    pub fn take_wanted(&self) -> Vec<(TileKey, f32)> {
        std::mem::take(&mut *self.wanted.lock().unwrap_or_else(|p| p.into_inner()))
    }

    /// Work the last frame could not finish: unbuilt nodes and missing imagery. Zero once the
    /// view has settled, apart from tiles that failed and are waiting to be retried.
    pub fn pending(&self) -> usize {
        self.pending.load(Ordering::Relaxed)
    }

    /// Lets each frame spend `time` building nodes ([`BUILD_TIME`] by default).
    pub fn set_build_time(&self, time: Duration) {
        self.build_time.store(time.as_micros() as u64, Ordering::Relaxed);
    }

    /// [`pending`](Self::pending) in its parts, for a log: unbuilt nodes, imagery tiles asked
    /// for, imagery tiles waiting to upload, and land-cover tiles asked for or waiting to upload.
    pub fn pending_parts(&self) -> [usize; 4] {
        *self.parts.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Imagery and land-cover tiles the last frame wanted that failed since they last succeeded,
    /// with each one's last failure (m8-data-status.md).
    pub fn failing(&self) -> Failing {
        self.failing.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

/// Tiles a frame wanted that failed since they last succeeded, whether or not their retry is due,
/// and each source's last failure.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Failing {
    pub imagery: usize,
    pub imagery_error: Option<String>,
    pub cover: usize,
    pub cover_error: Option<String>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawUniform {
    origin: [f32; 4],
    imagery: [f32; 4],
    /// xyz: the node's centre, ECEF modulo `DETAIL_PERIOD_M`; w: its imagery's texel, metres.
    detail: [f32; 4],
    /// Maps the node's texture coordinates into its land-cover tile, as `imagery` does.
    cover: [f32; 4],
    /// Maps the node's texture coordinates into repeats of the detail materials (`material`).
    material: [f32; 4],
}

/// The detail materials repeat 2^DETAIL_ZOOM times around the world along Web Mercator's x and y:
/// some 2.4 m at the equator and 1.7 m at Jackson Hole, a repeat being a little less than a set
/// covers. The coordinates are continuous from node to node and conformal, so the sets tile without
/// seams or stretching; each node's offset is wrapped every DETAIL_WRAP repeats, exactly, as it is
/// a whole number, so they stay precise in single floats.
const DETAIL_ZOOM: u8 = 24;
const DETAIL_WRAP: u64 = 1024;

/// A node's `[scale, scale, offset_u, offset_v]` from its 0..1 texture coordinates into detail
/// material repeats.
fn material(key: TileKey) -> [f32; 4] {
    let depth = DETAIL_ZOOM.saturating_sub(key.z);
    let scale = 1_u64 << depth;
    let (u, v) = ((u64::from(key.x) * scale) % DETAIL_WRAP, (u64::from(key.y) * scale) % DETAIL_WRAP);
    [scale as f32, scale as f32, u as f32, v as f32]
}

/// The detail part of a node's draw uniform: its centre wrapped, and the size of the texels of the
/// imagery tile `source` it draws, metres, on the ground at the node.
fn detail(centre: DVec3, source: Option<TileKey>) -> [f32; 4] {
    let wrapped = DVec3::new(
        centre.x.rem_euclid(DETAIL_PERIOD_M),
        centre.y.rem_euclid(DETAIL_PERIOD_M),
        centre.z.rem_euclid(DETAIL_PERIOD_M),
    );
    let texel = source.map_or(NEUTRAL_TEXEL_M, |source| {
        let lat = (centre.z / centre.length()).asin();
        std::f64::consts::TAU * vfs_core::geodesy::WGS84_A * lat.cos()
            / (f64::from(1_u32 << source.z) * f64::from(imagery::SIZE))
    });
    wrapped.as_vec3().extend(texel as f32).to_array()
}

struct Mesh {
    buffer: wgpu::Buffer,
    centre: DVec3,
    min_height: f32,
    max_height: f32,
    /// The sphere round it between those heights ([`Terrain::bounds_between`]), kept since the choosing
    /// asks for it several times a frame (docs/design/m8-kept-bounds.md).
    bounds: (DVec3, f64),
    sources: mesh::Sources,
    /// The water floors it read, with their hashes.
    floors: Vec<(TileKey, Option<u64>)>,
    /// The last frame that built it or asked for it ([`Pieces`]).
    last_used: Cell<u64>,
    /// How far drawing it coarse into a shadow map would move its surface, metres
    /// (`mesh::coarse_error`).
    coarse_error: f32,
    /// The last of the ground's [`Changes`] it was compared with, or built after.
    compared: Cell<u64>,
    outdated: Cell<bool>,
    /// The runways it was built with, for the check in [`Terrain::outdated`].
    #[cfg(debug_assertions)]
    runways: String,
}

/// How often the ground has changed, and at which of the changes its runways, its elevation and the
/// water floors did last.
#[derive(Default)]
struct Changes {
    count: u64,
    runways: u64,
    elevation: u64,
    floors: u64,
}

struct DrawItem {
    mesh: TileKey,
    imagery: Option<TileKey>,
    cover: Option<TileKey>,
}

/// One frame's traversal results.
#[derive(Default)]
struct Visit {
    draws: Vec<(TileKey, f64)>,
    builds: Vec<(TileKey, f64)>,
    /// Unbuilt nodes out of sight whose parent waits for them. They need no imagery.
    beside: Vec<(TileKey, f64)>,
    /// Built nodes in sight that wait for one beside them: their parent is still drawn for all four.
    waiting: Vec<TileKey>,
}

struct Camera {
    eye: DVec3,
    planes: [Vec4; 4],
    pixels_per_radian: f64,
    horizon: Option<f64>,
}

impl Camera {
    /// Whether a sphere is in view: inside the frustum's sides and not beyond the horizon.
    fn sees(&self, centre: DVec3, radius: f64) -> bool {
        let relative = (centre - self.eye).as_vec3();
        if self.planes.iter().any(|p| p.truncate().dot(relative) + p.w < -radius as f32) {
            return false;
        }
        match self.horizon {
            Some(horizon) => {
                let beyond = ((centre.length() + radius).powi(2) - OCCLUDER_RADIUS.powi(2)).max(0.0).sqrt();
                centre.distance(self.eye) - radius <= horizon + beyond
            }
            None => true,
        }
    }
}

/// One terrain cascade's shadow casters, split by index resolution.
#[derive(Default)]
struct CascadeCasters {
    /// Full 32x32 surface grid (`mesh::SURFACE_INDICES`).
    full: Vec<(TileKey, u32)>,
    /// Strided 16x16 surface grid (`mesh::COARSE_SURFACE_INDICES`).
    coarse: Vec<(TileKey, u32)>,
}

impl CascadeCasters {
    fn clear(&mut self) {
        self.full.clear();
        self.coarse.clear();
    }
}

/// Each draw's [`DrawUniform`], a slot of [`DRAW_STRIDE`] bytes for each, bound at its offset. All of a
/// frame's draws fit: it doubles until they do (docs/design/m8-ground-full-screen.md).
struct Draws {
    layout: wgpu::BindGroupLayout,
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    room: usize,
}

impl Draws {
    fn new(device: &wgpu::Device, layout: wgpu::BindGroupLayout, room: usize) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain draws"),
            size: room as u64 * DRAW_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("terrain draws"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: NonZeroU64::new(size_of::<DrawUniform>() as u64),
                }),
            }],
        });
        Self { layout, buffer, group, room }
    }

    /// Writes a frame's uniforms, the first in slot 0, once there's room for all of them.
    fn write(&mut self, gpu: &Gpu, uniforms: &[u8]) {
        let room = room_for(self.room, uniforms.len() / DRAW_STRIDE as usize);
        if room > self.room {
            log::info!("terrain: room for {room} draws a frame from now on");
            *self = Self::new(&gpu.device, self.layout.clone(), room);
        }
        if !uniforms.is_empty() {
            gpu.queue.write_buffer(&self.buffer, 0, uniforms);
        }
    }
}

/// `room`, doubled until `draws` fit.
fn room_for(mut room: usize, draws: usize) -> usize {
    while room < draws {
        room *= 2;
    }
    room
}

pub struct Terrain {
    link: Arc<TerrainLink>,
    pipelines: Hot<Pipelines>,
    indices: wgpu::Buffer,
    coarse_indices: wgpu::Buffer,
    index_count: u32,
    uniforms: Draws,
    imagery: imagery::Imagery,
    cover: landcover::LandCover,
    meshes: HashMap<TileKey, Mesh>,
    /// The spheres round nodes at [`ANY_HEIGHT`], which never change, by node.
    wide: RefCell<HashMap<TileKey, (DVec3, f64)>>,
    /// How many built nodes this frame has used so far, but those it built.
    used: Cell<usize>,
    room: Room,
    draws: Vec<DrawItem>,
    /// Per terrain cascade, the nodes drawn into it and their uniform slots.
    casters: [CascadeCasters; 3],
    /// Nodes the last frame's cascades wanted built, behind the camera's own.
    caster_builds: Vec<TileKey>,
    /// The ground this frame draws. A node built on what has changed since is built again when it's
    /// next drawn ([`Self::outdated`]).
    surface: Arc<SurfaceSnapshot>,
    surface_revision: Option<u64>,
    /// Runway patches of the ground this frame draws. Changing airport changes heights without
    /// changing any elevation tile, so every mesh is rebuilt.
    patch_hash: String,
    /// The water floors' revision when they were last looked at.
    floors_revision: u64,
    changes: Changes,
    frame: u64,
}

impl Terrain {
    /// Terrain with imagery, land cover cached under `cache` when there is one and read from the
    /// seed under `seed` on a cache miss, and the detail materials baked under `assets` when they
    /// are there.
    pub fn new(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        link: Arc<TerrainLink>,
        cache: Option<std::path::PathBuf>,
        seed: Option<std::path::PathBuf>,
        assets: Option<&std::path::Path>,
    ) -> Self {
        let cover = landcover::LandCover::new(gpu, cache, seed, assets);
        Self::with(gpu, view_layout, link, imagery::Imagery::new(gpu), cover)
    }

    fn with(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        link: Arc<TerrainLink>,
        imagery: imagery::Imagery,
        cover: landcover::LandCover,
    ) -> Self {
        let device = &gpu.device;
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain draw"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(size_of::<DrawUniform>() as u64),
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain"),
            bind_group_layouts: &[
                Some(view_layout),
                Some(&draw_layout),
                Some(imagery.layout()),
                Some(cover.layout()),
            ],
            immediate_size: 0,
        });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain shadow"),
            bind_group_layouts: &[Some(view_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let pipelines = Hot::new(
            gpu,
            "terrain",
            vec![VIEW_WGSL.into(), SNOW_MAP_WGSL.into(), SHADER.into()],
            move |gpu, source| pipelines(&gpu.device, &layout, &shadow_layout, source),
        );
        let indices = mesh::indices();
        let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain indices"),
            size: (indices.len() * 4) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&index_buffer, 0, bytemuck::cast_slice(&indices));
        let coarse_indices = mesh::coarse_surface_indices();
        let coarse_index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain coarse shadow indices"),
            size: (coarse_indices.len() * 4) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&coarse_index_buffer, 0, bytemuck::cast_slice(&coarse_indices));

        let surface = link.world.snapshot();
        let mut terrain = Self {
            link,
            pipelines,
            indices: index_buffer,
            coarse_indices: coarse_index_buffer,
            index_count: indices.len() as u32,
            uniforms: Draws::new(device, draw_layout, FIRST_DRAWS),
            imagery,
            cover,
            meshes: HashMap::new(),
            wide: RefCell::default(),
            used: Cell::new(0),
            room: Room::new(TIMES, ROOM, Instant::now()),
            draws: Vec::new(),
            casters: Default::default(),
            caster_builds: Vec::new(),
            surface: Arc::clone(&surface),
            surface_revision: None,
            patch_hash: String::new(),
            floors_revision: 0,
            changes: Changes::default(),
            frame: 0,
        };
        // The roots must always be able to draw, so the ground is never missing.
        for key in roots() {
            terrain.build(gpu, &surface, key);
        }
        terrain
    }

    fn build(&mut self, gpu: &Gpu, surface: &SurfaceSnapshot, key: TileKey) {
        let built = match mesh::build(surface, &self.link.floors, key) {
            Ok(built) => built,
            Err(error) => {
                log::warn!("terrain node {} failed to build: {error}", key.name());
                return;
            }
        };
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain node"),
            size: (built.vertices.len() * size_of::<mesh::Vertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&built.vertices));
        self.meshes.insert(
            key,
            Mesh {
                buffer,
                centre: built.centre,
                min_height: built.min_height,
                max_height: built.max_height,
                bounds: Self::bounds_between(key, (f64::from(built.min_height), f64::from(built.max_height))),
                sources: built.sources,
                floors: built.floors,
                last_used: Cell::new(self.frame),
                coarse_error: built.coarse_error,
                compared: Cell::new(self.changes.count),
                outdated: Cell::new(false),
                #[cfg(debug_assertions)]
                runways: surface.patch_hash().to_owned(),
            },
        );
    }

    /// Takes note of what of the ground has changed since the last frame.
    fn note_changes(&mut self) {
        self.surface = self.link.world.snapshot();
        let next = self.changes.count + 1;
        if self.surface_revision != Some(self.surface.revision) {
            self.surface_revision = Some(self.surface.revision);
            self.changes.elevation = next;
            if self.patch_hash != self.surface.patch_hash() {
                self.surface.patch_hash().clone_into(&mut self.patch_hash);
                self.changes.runways = next;
            }
        }
        let floors = self.link.floors.revision();
        if self.floors_revision != floors {
            self.floors_revision = floors;
            self.changes.floors = next;
        }
        self.changes.count = self.changes.elevation.max(self.changes.floors);
    }

    /// Whether the ground has changed under a node since it was built. It's compared when it's asked
    /// for, and once for each change: with the many kept out of view, comparing them all took 6 ms of a
    /// frame (docs/design/m8-ground-pieces.md).
    fn outdated(&self, key: TileKey, mesh: &Mesh) -> bool {
        let last = mesh.compared.replace(self.changes.count);
        if last < self.changes.count && !mesh.outdated.get() {
            let floors_moved = || mesh.floors.iter().any(|&(tile, hash)| self.link.floors.hash(tile) != hash);
            mesh.outdated.set(
                last < self.changes.runways
                    || last < self.changes.elevation && mesh::outdated(&self.surface, key, &mesh.sources)
                    || last < self.changes.floors && floors_moved(),
            );
        }
        #[cfg(debug_assertions)]
        if !mesh.outdated.get() {
            self.check_current(key, mesh);
        }
        mesh.outdated.get()
    }

    /// That a node said to be as the ground is now really is, compared again from the start.
    #[cfg(debug_assertions)]
    fn check_current(&self, key: TileKey, mesh: &Mesh) {
        assert_eq!(mesh.runways, self.surface.patch_hash(), "{key:?}: another airport's runways");
        assert!(!mesh::outdated(&self.surface, key, &mesh.sources), "{key:?}: other elevation");
        let same = mesh.floors.iter().all(|&(tile, hash)| self.link.floors.hash(tile) == hash);
        // The scenery may have changed them since the frame began, and then the next frame sees it.
        let changed_since = self.link.floors.revision() != self.floors_revision;
        assert!(same || changed_since, "{key:?}: other water floors");
    }

    /// The mesh of the node at `key`, if it's built. Asking for it counts as using it.
    fn used_mesh(&self, key: TileKey) -> Option<&Mesh> {
        let mesh = self.meshes.get(&key)?;
        if mesh.last_used.replace(self.frame) != self.frame {
            self.used.set(self.used.get() + 1);
        }
        Some(mesh)
    }

    /// At a frame's end, lets go what there's no room for.
    fn tidy(&mut self, now: Instant) {
        let room = self.room.next(self.used.take(), now);
        if self.meshes.len() > room {
            let built = self.meshes.iter().map(|(key, mesh)| (*key, mesh.last_used.get()));
            for key in let_go(built, self.frame, self.meshes.len() - room) {
                self.meshes.remove(&key);
            }
        }
    }

    /// Height range for culling a node: its own mesh, else its nearest built ancestor's.
    fn height_range(&self, key: TileKey) -> (f64, f64) {
        (0..=key.z)
            .rev()
            .find_map(|z| self.meshes.get(&vfs_world::stream::ancestor(key, z)))
            .map_or(ANY_HEIGHT, |m| (f64::from(m.min_height), f64::from(m.max_height)))
    }

    fn bounds_between(key: TileKey, (low, high): (f64, f64)) -> (DVec3, f64) {
        let (lat, lon) = mesh::grid_point(key, 0.5, 0.5);
        let centre = mesh::ecef(lat, lon, 0.5 * (low + high));
        let mut radius: f64 = 0.0;
        for v in [0.0, 0.5, 1.0] {
            for u in [0.0, 0.5, 1.0] {
                let (lat, lon) = mesh::grid_point(key, u, v);
                for height in [low, high] {
                    radius = radius.max(mesh::ecef(lat, lon, height).distance(centre));
                }
            }
        }
        // Coarse nodes bulge between the sampled points.
        let margin = if key.z < 6 { 1.15 } else { 1.02 };
        (centre, radius * margin)
    }

    /// Chooses each cascade's casters for this frame, giving nodes the camera doesn't draw their own
    /// uniform slots after the camera's, and queues the builds the cascades want for next frame.
    fn select_casters(&mut self, view: &FrameView, camera: &[(TileKey, f64)], uniforms: &mut Vec<u8>) {
        for list in &mut self.casters {
            list.clear();
        }
        let Some(cascades) = view.cascades else { return };
        let drawn: HashMap<TileKey, u32> =
            camera.iter().enumerate().map(|(slot, (key, _))| (*key, slot as u32)).collect();
        let node = |key: TileKey| caster_node(self, key);
        let selected: Vec<SelectedCasters> = (0..3)
            .map(|i| {
                let volume = CasterVolume {
                    eye: view.eye_ecef,
                    matrix: cascades.matrices[i],
                    texel: f64::from(cascades.texels[i]),
                };
                if i == 0 {
                    let ancestors = ancestors_of(&drawn);
                    select_casters(&volume, &drawn, &ancestors, &node)
                } else {
                    let near_cutoff = CASTER_SPLIT_MARGIN * f64::from(vfs_render::CASCADE_SPLITS[i - 1]);
                    let (cascade_drawn, cascade_ancestors) =
                        cascade_receivers(view.eye_ecef, near_cutoff, &drawn, &node);
                    select_casters(&volume, &cascade_drawn, &cascade_ancestors, &node)
                }
            })
            .collect();
        let mut extra: HashMap<TileKey, u32> = HashMap::new();
        let meshes = &self.meshes;
        let casters = &mut self.casters;
        let mut push_caster = |key: TileKey, cascade: usize| {
            let slot = match (drawn.get(&key), extra.get(&key)) {
                (Some(slot), _) | (None, Some(slot)) => *slot,
                (None, None) => {
                    let slot = uniforms.len() / DRAW_STRIDE as usize;
                    let Some(mesh) = meshes.get(&key) else { return };
                    let uniform = DrawUniform {
                        origin: (mesh.centre - view.eye_ecef).as_vec3().extend(0.0).to_array(),
                        imagery: [1.0, 1.0, 0.0, 0.0],
                        detail: detail(mesh.centre, None),
                        cover: [0.0; 4],
                        material: [0.0; 4],
                    };
                    uniforms.resize(uniforms.len() + DRAW_STRIDE as usize, 0);
                    let at = slot * DRAW_STRIDE as usize;
                    uniforms[at..at + size_of::<DrawUniform>()].copy_from_slice(bytemuck::bytes_of(&uniform));
                    extra.insert(key, slot as u32);
                    slot as u32
                }
            };
            // Any caster, drawn by the camera or not, goes in coarse where that moves its surface by
            // no more than COARSE_ERROR_TEXELS of the cascade's texels.
            let mut coarse = false;
            if let Some(mesh) = meshes.get(&key) {
                coarse = mesh.coarse_error <= COARSE_ERROR_TEXELS * cascades.texels[cascade];
            }
            let list = &mut casters[cascade];
            if coarse { list.coarse.push((key, slot)) } else { list.full.push((key, slot)) }
        };
        for (i, sel) in selected.into_iter().enumerate() {
            for key in sel.receivers.into_iter().chain(sel.extras) {
                push_caster(key, i);
            }
            self.caster_builds.extend(sel.wants);
        }
    }
}

/// The built nodes as the choosing sees them: the terrain's meshes, or a test's stand-in. Asking
/// whether a node is built or current counts as using it, so that [`let_go`] keeps it.
trait Pieces {
    fn built(&self, key: TileKey) -> bool;
    /// Built on current heights ([`heights_current`]).
    fn current(&self, key: TileKey) -> bool;
    /// The sphere round a node, by its own heights if it's built, else its nearest built ancestor's.
    fn bounds(&self, key: TileKey) -> (DVec3, f64);
    /// The sphere round a node at any height there is ([`ANY_HEIGHT`]).
    fn widest(&self, key: TileKey) -> (DVec3, f64) {
        Terrain::bounds_between(key, ANY_HEIGHT)
    }
}

impl Pieces for Terrain {
    fn built(&self, key: TileKey) -> bool {
        self.used_mesh(key).is_some()
    }

    fn current(&self, key: TileKey) -> bool {
        let mesh = self.used_mesh(key);
        let outdated = mesh.is_some_and(|mesh| self.outdated(key, mesh));
        heights_current(mesh.map(|mesh| &mesh.sources), outdated)
    }

    fn bounds(&self, key: TileKey) -> (DVec3, f64) {
        let Some(mesh) = self.meshes.get(&key) else {
            return Self::bounds_between(key, self.height_range(key));
        };
        debug_assert_eq!(mesh.bounds, Self::bounds_between(key, self.height_range(key)), "{key:?}");
        mesh.bounds
    }

    fn widest(&self, key: TileKey) -> (DVec3, f64) {
        let mut wide = self.wide.borrow_mut();
        if wide.len() >= MAX_WIDE && !wide.contains_key(&key) {
            wide.clear();
        }
        let bounds = *wide.entry(key).or_insert_with(|| Self::bounds_between(key, ANY_HEIGHT));
        debug_assert_eq!(bounds, Self::bounds_between(key, ANY_HEIGHT), "{key:?}");
        bounds
    }
}

/// Whether the node at `key` is in view: by its own `bounds`, or at any height where they may be wrong.
fn in_sight(pieces: &impl Pieces, key: TileKey, bounds: (DVec3, f64), camera: &Camera) -> bool {
    let (centre, radius) = if pieces.current(key) { bounds } else { pieces.widest(key) };
    camera.sees(centre, radius)
}

/// Chooses the nodes to draw from `key` down, and those to build. A node is replaced by its children
/// once all four are built, those out of sight too. All four are then in use, so they are there the
/// next frame, and ground once drawn fine never falls back to a coarse node for want of a child
/// (docs/design/m8-ground-flash-mend.md).
fn visit(pieces: &impl Pieces, key: TileKey, camera: &Camera, out: &mut Visit) {
    let (centre, radius) = pieces.bounds(key);
    if !in_sight(pieces, key, (centre, radius), camera) {
        return;
    }
    let distance = (centre.distance(camera.eye) - radius).max(1.0);
    let pixels = mesh::spacing(key) * camera.pixels_per_radian / distance;
    if key.z < MAX_ZOOM && pixels > SPLIT_PIXELS {
        // Each is asked for, whatever the others are: that keeps it.
        let children = children(key).map(|child| (child, pieces.built(child)));
        if children.iter().all(|(_, built)| *built) {
            for (child, _) in children {
                visit(pieces, child, camera, out);
            }
            return;
        }
        for (child, built) in children {
            if built {
                if in_sight(pieces, child, pieces.bounds(child), camera) {
                    out.waiting.push(child);
                }
                continue;
            }
            // Out of sight only if it would be at any terrain height: an ancestor's heights may
            // predate its elevation.
            let (centre, radius) = pieces.widest(child);
            let list = if camera.sees(centre, radius) { &mut out.builds } else { &mut out.beside };
            list.push((child, pixels));
        }
    }
    if pieces.built(key) {
        out.draws.push((key, pixels));
    } else {
        out.builds.push((key, pixels));
    }
}

/// The nodes to let go, `excess` at most, of the built ones and the frames that last used them. A node
/// counts as used when any built node below it was, so none goes while one below it stays: those used
/// longest ago go first, and of two used in the same frame the finer. None used in the last two frames
/// goes, nor a root.
fn let_go(built: impl IntoIterator<Item = (TileKey, u64)>, frame: u64, excess: usize) -> Vec<TileKey> {
    let mut built: Vec<(TileKey, u64)> = built.into_iter().collect();
    // In a walk's order, each node comes right before all those below it. The walk keeps the ones above
    // where it is, and leaving one hands its latest use to the one above it.
    built.sort_by_cached_key(|(key, _)| walk_order(*key));
    let mut above: Vec<usize> = Vec::new();
    for i in 0..=built.len() {
        while let Some(&last) = above.last() {
            let under = |key: TileKey| vfs_world::stream::ancestor(key, built[last].0.z) == built[last].0;
            if built.get(i).is_some_and(|(key, _)| under(*key)) {
                break;
            }
            above.pop();
            if let Some(&up) = above.last() {
                built[up].1 = built[up].1.max(built[last].1);
            }
        }
        above.push(i);
    }
    let mut old: Vec<(u64, Reverse<u8>, TileKey)> = (built.into_iter())
        .filter(|&(key, used)| key.z > ROOT_ZOOM && used + 2 < frame)
        .map(|(key, used)| (used, Reverse(key.z), key))
        .collect();
    if old.len() > excess {
        old.select_nth_unstable(excess);
        old.truncate(excess);
    }
    old.sort_unstable();
    old.into_iter().map(|(.., key)| key).collect()
}

/// Sorts nodes as a walk down the tree meets them: by the place of their first corner along a curve that
/// goes through each node whole before the next, and the coarser first.
fn walk_order(key: TileKey) -> (u64, u8) {
    let spread = |v: u32| {
        let halves = [
            (16, 0x0000_ffff_0000_ffff),
            (8, 0x00ff_00ff_00ff_00ff),
            (4, 0x0f0f_0f0f_0f0f_0f0f),
            (2, 0x3333_3333_3333_3333),
            (1, 0x5555_5555_5555_5555),
        ];
        halves.iter().fold(u64::from(v << (31 - key.z)), |v, (by, mask)| (v | v << by) & mask)
    };
    (spread(key.x) | spread(key.y) << 1, key.z)
}

/// What caster selection needs to know about a node.
#[derive(Clone, Copy, Debug)]
struct CasterNode {
    /// Built on current heights, so it may cast.
    current: bool,
    centre: DVec3,
    radius: f64,
}

fn caster_node(pieces: &impl Pieces, key: TileKey) -> CasterNode {
    let current = pieces.current(key);
    let (centre, radius) = if current { pieces.bounds(key) } else { pieces.widest(key) };
    CasterNode { current, centre, radius }
}

/// One terrain cascade as a caster volume: its light view-projection for eye-relative positions
/// (an orthographic box, x and y in -1 to 1 and depth 0 to 1) and its texel size.
struct CasterVolume {
    eye: DVec3,
    matrix: Mat4,
    texel: f64,
}

impl CasterVolume {
    /// Whether a sphere touches the box. The map is affine, so a sphere's reach along each output
    /// axis is its radius times that row's length.
    fn touches(&self, centre: DVec3, radius: f64) -> bool {
        let p = (centre - self.eye).as_vec3().extend(1.0);
        let r = radius as f32;
        let reach = |row: Vec4| r * row.truncate().length();
        let (x, y, z) = (self.matrix.row(0), self.matrix.row(1), self.matrix.row(2));
        (x.dot(p)).abs() <= 1.0 + reach(x)
            && (y.dot(p)).abs() <= 1.0 + reach(y)
            && z.dot(p) >= -reach(z)
            && z.dot(p) <= 1.0 + reach(z)
    }
}

/// The elevation a node's mesh reads, each with how much it is wanted: its own tile at its
/// elevation zoom ([`mesh::elevation_key`]) at `priority`, and the eight tiles round that one at
/// [`NEIGHBOUR_PRIORITY`] of it, whose heights its edges and corners sample wherever they are
/// resident (the surface's bilinear taps across a tile's edge, and the edge normals). With its own
/// tile alone asked for, a neighbour's heights were read only if some earlier frame had happened
/// to ask for them, so the ground a view settled on depended on the order its elevation arrived
/// in: the bench's KBOS shots differed between runs along the far skyline. Asking for all nine
/// makes a node's mesh the same however its view was reached.
fn elevation_wants(key: TileKey, priority: f32) -> impl Iterator<Item = (TileKey, f32)> {
    let own = mesh::elevation_key(key);
    std::iter::once((own, priority)).chain(own.neighbours().map(move |k| (k, priority * NEIGHBOUR_PRIORITY)))
}

/// The elevation `nodes` read ([`elevation_wants`]), each tile once at the most any of them wants
/// it: nodes past the contact zoom share their contact-zoom ancestor's tile, so it and the tiles
/// round it are listed once for all of them rather than once each.
fn elevation_for(nodes: impl IntoIterator<Item = (TileKey, f32)>) -> Vec<(TileKey, f32)> {
    let mut own: BTreeMap<TileKey, f32> = BTreeMap::new();
    for (key, priority) in nodes {
        let wanted = own.entry(mesh::elevation_key(key)).or_insert(priority);
        *wanted = wanted.max(priority);
    }
    own.into_iter().flat_map(|(key, priority)| elevation_wants(key, priority)).collect()
}

fn ancestors_of(drawn: &HashMap<TileKey, u32>) -> HashSet<TileKey> {
    let mut ancestors = HashSet::new();
    for &key in drawn.keys() {
        let mut key = key;
        while let Some(up) = parent(key) {
            if !ancestors.insert(up) {
                break;
            }
            key = up;
        }
    }
    ancestors
}

/// Drawn nodes whose farthest point from `eye` reaches at least `near_cutoff` (so they may sample
/// this cascade), together with their ancestors. Nodes wholly nearer fall through to the cascade's
/// own `CASTER_SPLIT_TEXELS` detail instead of forcing fine camera splits into coarse cascades.
fn cascade_receivers(
    eye: DVec3,
    near_cutoff: f64,
    drawn: &HashMap<TileKey, u32>,
    node: &dyn Fn(TileKey) -> CasterNode,
) -> (HashMap<TileKey, u32>, HashSet<TileKey>) {
    let filtered: HashMap<TileKey, u32> = drawn
        .iter()
        .filter(|&(&key, _)| {
            let n = node(key);
            n.centre.distance(eye) + n.radius >= near_cutoff
        })
        .map(|(&k, &slot)| (k, slot))
        .collect();
    let ancestors = ancestors_of(&filtered);
    (filtered, ancestors)
}

/// One cascade's selected casters and build requests.
#[derive(Default)]
struct SelectedCasters {
    /// Camera-drawn nodes that receive this cascade.
    receivers: Vec<TileKey>,
    /// Unseen or fall-through nodes chosen at the cascade's own detail (not receivers of this cascade).
    extras: Vec<TileKey>,
    /// Nodes the cascade wants built for a later frame.
    wants: Vec<TileKey>,
}

/// The nodes to draw into one cascade, and nodes it wants built. Ground the camera draws casts from
/// the node it is drawn with, so a receiver's caster is its own mesh, or that mesh's strided grid
/// only where `Terrain::select_casters` finds it within `COARSE_ERROR_TEXELS`: lit ground can't
/// shadow itself. Ground it doesn't draw, sunward or beside the view, casts at the cascade's own detail from
/// built nodes on current heights. Selection never depends on the camera's frustum.
fn select_casters(
    volume: &CasterVolume,
    drawn: &HashMap<TileKey, u32>,
    ancestors: &HashSet<TileKey>,
    node: &dyn Fn(TileKey) -> CasterNode,
) -> SelectedCasters {
    fn visit(
        key: TileKey,
        volume: &CasterVolume,
        drawn: &HashMap<TileKey, u32>,
        ancestors: &HashSet<TileKey>,
        node: &dyn Fn(TileKey) -> CasterNode,
        out: &mut SelectedCasters,
    ) {
        let here = node(key);
        if !volume.touches(here.centre, here.radius) {
            return;
        }
        if drawn.contains_key(&key) {
            out.receivers.push(key);
            return;
        }
        if ancestors.contains(&key) {
            for child in children(key) {
                visit(child, volume, drawn, ancestors, node, out);
            }
            return;
        }
        let texels = mesh::spacing(key) / volume.texel;
        if key.z < MAX_ZOOM && texels > CASTER_SPLIT_TEXELS {
            // Each is asked for, whatever the others are: that keeps it.
            let kids = children(key).map(|child| (child, node(child)));
            if kids.iter().all(|(_, c)| c.current || !volume.touches(c.centre, c.radius)) {
                for (child, _) in kids {
                    visit(child, volume, drawn, ancestors, node, out);
                }
                return;
            }
            out.wants.extend(kids.into_iter().filter(|(_, c)| !c.current).map(|(child, _)| child));
            if texels > CASTER_SPLIT_TEXELS * CASTER_COARSEST {
                return;
            }
        }
        if here.current {
            out.extras.push(key);
        } else {
            out.wants.push(key);
        }
    }
    let mut out = SelectedCasters::default();
    for root in roots() {
        visit(root, volume, drawn, ancestors, node, &mut out);
    }
    out
}

fn parent(key: TileKey) -> Option<TileKey> {
    (key.z > ROOT_ZOOM).then(|| TileKey { z: key.z - 1, x: key.x / 2, y: key.y / 2 })
}

/// Whether a node may be culled on its own mesh's heights. Only while they are current: a mesh
/// built before its elevation arrived, or outdated since, can sit kilometres from the ground it
/// will show, and culling on it hides the node for good, since a culled node neither asks for
/// elevation nor gets rebuilt. Detail still follows the mesh's heights, so this widens only what
/// is drawn.
fn heights_current(built: Option<&mesh::Sources>, stale: bool) -> bool {
    !stale && built.is_some_and(mesh::has_elevation)
}

fn roots() -> impl Iterator<Item = TileKey> {
    let n = 1_u32 << ROOT_ZOOM;
    (0..n).flat_map(move |y| (0..n).map(move |x| TileKey { z: ROOT_ZOOM, x, y }))
}

fn children(key: TileKey) -> [TileKey; 4] {
    let (z, x, y) = (key.z + 1, key.x * 2, key.y * 2);
    [
        TileKey { z, x, y },
        TileKey { z, x: x + 1, y },
        TileKey { z, x, y: y + 1 },
        TileKey { z, x: x + 1, y: y + 1 },
    ]
}

/// Side planes of the frustum in eye-relative space; near and far are not needed.
fn side_planes(view_proj: glam::Mat4) -> [Vec4; 4] {
    let (r0, r1, r3) = (view_proj.row(0), view_proj.row(1), view_proj.row(3));
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1].map(|p| p / p.truncate().length())
}

impl GeometryPass for Terrain {
    fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipelines.refresh(gpu, reloads);
    }

    fn prepare(&mut self, gpu: &Gpu, view: &FrameView) {
        self.frame += 1;
        self.note_changes();
        self.imagery.pump(gpu, self.frame);
        self.cover.pump(gpu, self.frame);

        let eye = view.eye_ecef;
        let horizon = (eye.length() > OCCLUDER_RADIUS)
            .then(|| (eye.length_squared() - OCCLUDER_RADIUS * OCCLUDER_RADIUS).sqrt());
        let camera = Camera {
            eye,
            planes: side_planes(view.view_proj),
            pixels_per_radian: f64::from(view.pixels_per_radian()),
            horizon,
        };
        let mut visit = Visit::default();
        for root in roots() {
            self::visit(self, root, &camera, &mut visit);
        }

        // Within a time budget, first refresh drawn meshes whose heights are out of date, since
        // they show the wrong ground, then build the most wanted new nodes.
        let outdated = |key| self.meshes.get(&key).is_some_and(|mesh| self.outdated(key, mesh));
        let mut work: Vec<(TileKey, f64)> =
            visit.draws.iter().filter(|(key, _)| outdated(*key)).copied().collect();
        work.sort_by(|a, b| b.1.total_cmp(&a.1));
        visit.builds.sort_by(|a, b| b.1.total_cmp(&a.1));
        visit.builds.dedup_by_key(|b| b.0);
        // Their parent waits for the ones out of sight as much, so they go in by size too.
        let mut builds = visit.builds.clone();
        builds.extend_from_slice(&visit.beside);
        builds.sort_by(|a, b| b.1.total_cmp(&a.1));
        work.extend_from_slice(&builds);
        // Then what last frame's cascades wanted, if the camera doesn't want it already.
        let queued: HashSet<TileKey> = work.iter().map(|w| w.0).collect();
        let mut caster_builds = std::mem::take(&mut self.caster_builds);
        caster_builds.sort_unstable();
        caster_builds.dedup();
        let caster_work: Vec<(TileKey, f64)> =
            caster_builds.iter().filter(|k| !queued.contains(k)).map(|k| (*k, CASTER_PRIORITY)).collect();
        work.extend_from_slice(&caster_work);
        let surface = Arc::clone(&self.surface);
        let started = Instant::now();
        let budget = Duration::from_micros(self.link.build_time.load(Ordering::Relaxed));
        let mut unbuilt = 0;
        for (key, _) in &work {
            if started.elapsed() > budget {
                unbuilt += 1;
                continue;
            }
            self.build(gpu, &surface, *key);
        }

        let mut imagery_wanted = Vec::new();
        let mut cover_wanted = Vec::new();
        let (mut imagery_failing, mut cover_failing) = (HashSet::new(), HashSet::new());
        for (key, pixels) in visit.draws.iter().chain(&visit.builds) {
            if let Some(missing) = self.imagery.missing(*key) {
                imagery_wanted.push((missing, *pixels as f32));
            }
            imagery_failing.extend(self.imagery.failing(*key));
            let cover_fine = mesh::spacing(*key) / pixels < COVER_FOOTPRINT_M;
            if let Some(missing) = self.cover.missing(*key)
                && cover_fine
            {
                cover_wanted.push((missing, *pixels as f32));
            }
            if cover_fine {
                cover_failing.extend(self.cover.failing(*key));
            }
        }
        // Asked for once: what comes before its node is drawn, or even built, stays for it.
        for key in visit.draws.iter().chain(&visit.builds).map(|(key, _)| key).chain(&visit.waiting) {
            self.imagery.keep_wanted(*key, self.frame);
        }
        *self.link.failing.lock().unwrap_or_else(|p| p.into_inner()) = Failing {
            imagery: imagery_failing.len(),
            imagery_error: self.imagery.last_error().map(str::to_owned),
            cover: cover_failing.len(),
            cover_error: self.cover.last_error().map(str::to_owned),
        };
        // Shadow-only nodes and those out of sight need heights but never imagery.
        let elevation = elevation_for(
            visit
                .draws
                .iter()
                .chain(&visit.builds)
                .chain(&caster_work)
                .map(|(key, priority)| (*key, *priority as f32))
                .chain(visit.beside.iter().map(|(key, _)| (*key, CASTER_PRIORITY as f32))),
        );
        for wanted in [&mut imagery_wanted, &mut cover_wanted] {
            wanted.sort_by_key(|w| w.0);
            wanted.dedup_by(|a, b| {
                let same = a.0 == b.0;
                if same {
                    b.1 = b.1.max(a.1);
                }
                same
            });
        }
        let parts = [
            unbuilt,
            imagery_wanted.len(),
            self.imagery.uploading(),
            cover_wanted.len() + self.cover.uploading(),
        ];
        *self.link.parts.lock().unwrap_or_else(|p| p.into_inner()) = parts;
        self.link.pending.store(parts.iter().sum(), Ordering::Relaxed);
        self.imagery.want(imagery_wanted);
        self.cover.want(cover_wanted);
        *self.link.wanted.lock().unwrap_or_else(|p| p.into_inner()) = elevation;

        self.draws.clear();
        let mut uniforms = vec![0_u8; visit.draws.len() * DRAW_STRIDE as usize];
        for (slot, (key, _)) in visit.draws.iter().enumerate() {
            let Some(mesh) = self.meshes.get(key) else { continue };
            let origin = (mesh.centre - eye).as_vec3();
            let best = self.imagery.best(*key);
            if let Some((source, _)) = best {
                self.imagery.touch(source, self.frame);
            }
            let cover = self.cover.window(*key);
            if let Some((source, _)) = cover {
                self.cover.touch(source, self.frame);
            }
            let uniform = DrawUniform {
                origin: origin.extend(0.0).to_array(),
                imagery: best.map_or([1.0, 1.0, 0.0, 0.0], |(_, transform)| transform),
                detail: detail(mesh.centre, best.map(|(source, _)| source)),
                // Without land cover, the neutral group's one texel of no data.
                cover: cover.map_or([0.0, 0.0, 0.0, 0.0], |(_, transform)| transform),
                material: material(*key),
            };
            let at = slot * DRAW_STRIDE as usize;
            uniforms[at..at + size_of::<DrawUniform>()].copy_from_slice(bytemuck::bytes_of(&uniform));
            self.draws.push(DrawItem {
                mesh: *key,
                imagery: best.map(|(source, _)| source),
                cover: cover.map(|(source, _)| source),
            });
        }
        self.select_casters(view, &visit.draws, &mut uniforms);
        self.uniforms.write(gpu, &uniforms);

        self.tidy(Instant::now());
    }

    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>, target: vfs_render::ShadowTarget) {
        let vfs_render::ShadowTarget::Terrain(index) = target else { return };
        let Some(casters) = self.casters.get(index as usize) else { return };
        pass.set_pipeline(&self.pipelines.shadow);
        // The grid alone: a skirt standing above a coarser neighbour would cast a line of
        // shadow along the seam, many times longer than the crack it hides.
        for (list, index_buffer, count) in [
            (&casters.full, &self.indices, mesh::SURFACE_INDICES),
            (&casters.coarse, &self.coarse_indices, mesh::COARSE_SURFACE_INDICES),
        ] {
            if list.is_empty() {
                continue;
            }
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            for (key, slot) in list {
                let Some(mesh) = self.meshes.get(key) else { continue };
                pass.set_bind_group(1, &self.uniforms.group, &[(u64::from(*slot) * DRAW_STRIDE) as u32]);
                pass.set_vertex_buffer(0, mesh.buffer.slice(..));
                pass.draw_indexed(0..count, 0, 0..1);
            }
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipelines.draw);
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (slot, item) in self.draws.iter().enumerate() {
            let Some(mesh) = self.meshes.get(&item.mesh) else { continue };
            let imagery =
                item.imagery.and_then(|key| self.imagery.group(key)).unwrap_or(&self.imagery.neutral);
            pass.set_bind_group(1, &self.uniforms.group, &[(slot as u64 * DRAW_STRIDE) as u32]);
            let cover = item.cover.and_then(|key| self.cover.group(key)).unwrap_or(&self.cover.neutral);
            pass.set_bind_group(2, imagery, &[]);
            pass.set_bind_group(3, cover, &[]);
            pass.set_vertex_buffer(0, mesh.buffer.slice(..));
            pass.draw_indexed(0..self.index_count, 0, 0..1);
        }
    }
}

struct Pipelines {
    draw: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
}

fn pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shadow_layout: &wgpu::PipelineLayout,
    source: &str,
) -> Pipelines {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("terrain"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let draw = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("terrain"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<mesh::Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &gbuffer_targets(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(depth_state()),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    // The same ground into the sun's cascades: depth only, biased by slope so lit ground
    // doesn't shadow itself.
    let shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("terrain shadow"),
        layout: Some(shadow_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_shadow"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<mesh::Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3],
            })],
        },
        fragment: None,
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: vfs_render::SHADOW_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState { constant: 4, slope_scale: 3.0, clamp: 0.0 },
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    Pipelines { draw, shadow }
}

/// Gate BO1 of docs/design/m8-back-after-an-outage.md for one kind of tile: `ask` is given what has
/// failed, and says whether the tile at `key` is asked for and whether it's failing.
#[cfg(test)]
fn never_given_up(
    key: TileKey,
    mut ask: impl FnMut(vfs_world::stream::Backoff) -> (Option<TileKey>, Option<TileKey>),
) {
    use std::time::{Duration, Instant};
    for (failures, wait) in [(5, 64), (6, 120), (20, 120)] {
        for (ago, asked) in [(wait - 2, None), (wait + 1, Some(key))] {
            let last = Instant::now().checked_sub(Duration::from_secs(ago)).expect("up for two minutes");
            let mut failed = vfs_world::stream::Backoff::default();
            for _ in 0..failures {
                failed.failed_at(key, last);
            }
            assert_eq!(ask(failed), (asked, Some(key)), "{failures} failures, the last {ago} s ago");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shader hot reload looks for the shader where it was embedded from.
    #[test]
    fn hot_reload_finds_the_shader_it_was_built_from() {
        assert_eq!(std::fs::read_to_string(SHADER.path).unwrap(), SHADER.text);
    }

    /// A node asks for its own elevation and, at half as much, the eight tiles round it at its
    /// elevation zoom; a node finer than the contact zoom asks for its contact-zoom ancestor's.
    #[test]
    fn a_node_asks_for_the_elevation_round_its_own() {
        let wants = |key| elevation_wants(key, 6.0).map(|(k, p)| (k.name(), p)).collect::<Vec<_>>();
        let node = TileKey { z: 12, x: 1240, y: 1500 };
        let expected: Vec<(String, f32)> = std::iter::once(("12/1240/1500".to_owned(), 6.0))
            .chain(node.neighbours().map(|k| (k.name(), 3.0)))
            .collect();
        assert_eq!(wants(node), expected);
        assert_eq!(expected.len(), 9);
        let fine = TileKey { z: 17, x: 1240 * 32 + 9, y: 1500 * 32 + 31 };
        let contact = TileKey { z: 14, x: 1240 * 4 + 1, y: 1500 * 4 + 3 };
        assert_eq!(wants(fine)[0], (contact.name(), 6.0));
        assert!(wants(fine)[1..].iter().map(|(k, _)| k.clone()).eq(contact.neighbours().map(TileKey::name)));
    }

    /// Nodes sharing an elevation tile list it and the tiles round it once, at the most any of them
    /// wants it; taking each tile's most, as the stream does, gives what each asking for its own
    /// would have.
    #[test]
    fn nodes_sharing_an_elevation_tile_list_it_once() {
        let contact = TileKey { z: 14, x: 4960, y: 6000 };
        let child = |dx, dy| TileKey { z: 16, x: contact.x * 4 + dx, y: contact.y * 4 + dy };
        let east = TileKey { x: contact.x + 1, ..contact };
        let nodes = [(child(0, 0), 2.0), (child(3, 1), 6.0), (east, 4.0)];
        let listed = elevation_for(nodes);
        // Two elevation tiles, each with its eight, where the three nodes one by one list 27.
        assert_eq!(listed.len(), 18);
        let most = |list: &[(TileKey, f32)]| {
            let mut most: BTreeMap<TileKey, f32> = BTreeMap::new();
            for &(k, p) in list {
                let m = most.entry(k).or_insert(p);
                *m = m.max(p);
            }
            most
        };
        let one_by_one: Vec<(TileKey, f32)> =
            nodes.iter().flat_map(|&(k, p)| elevation_wants(k, p)).collect();
        assert_eq!(most(&listed), most(&one_by_one));
        assert_eq!(most(&listed)[&contact], 6.0);
        // East is wanted for itself (4) more than as the contact tile's neighbour (3).
        assert_eq!(most(&listed)[&east], 4.0);
        assert_eq!(most(&listed)[&TileKey { x: contact.x - 1, ..contact }], 3.0);
    }

    /// Sources with real elevation all around and `centre` at the node itself.
    fn sources(centre: Option<u8>) -> mesh::Sources {
        let mut sources = [Some(Some(10)); 9];
        sources[4] = Some(centre);
        sources
    }

    /// Gate GF3 of docs/design/m8-ground-flash-mend.md, on trees with gaps in them: no node goes while
    /// one below it stays, none in use goes, and the ones used longest ago go first.
    #[test]
    fn no_node_is_let_go_before_one_below_it() {
        let mut seed = 1_u32;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % n
        };
        const FRAME: u64 = 100;
        for excess in [0, 1, 7, 60, 10_000] {
            for _ in 0..40 {
                let mut built: HashMap<TileKey, u64> = roots().map(|root| (root, 1)).collect();
                for _ in 0..60 {
                    let z = 3 + next(9) as u8;
                    // Near one corner, so that many share the nodes above them.
                    let mut at =
                        Some(TileKey { z, x: next(1 << (z - 1).min(4)), y: next(1 << (z - 1).min(4)) });
                    while let Some(key) = at {
                        if next(5) > 0 {
                            built.entry(key).or_insert(u64::from(80 + next(21)));
                        }
                        at = parent(key);
                    }
                }
                let below = |key: TileKey, other: TileKey| {
                    other.z >= key.z && vfs_world::stream::ancestor(other, key.z) == key
                };
                // When a node or any below it was last used, the plain way.
                let used = |key: TileKey| {
                    *built.iter().filter(|(k, _)| below(key, **k)).map(|(_, u)| u).max().unwrap()
                };
                let gone = let_go(built.iter().map(|(k, u)| (*k, *u)), FRAME, excess);
                let set: HashSet<TileKey> = gone.iter().copied().collect();
                assert_eq!(set.len(), gone.len(), "one goes twice");
                let (mut newest_gone, mut oldest_kept) = (0, FRAME);
                for &key in built.keys() {
                    if set.contains(&key) {
                        assert!(key.z > ROOT_ZOOM, "a root goes");
                        assert!(
                            built.keys().all(|k| !below(key, *k) || set.contains(k)),
                            "{} goes first",
                            key.name()
                        );
                        newest_gone = newest_gone.max(used(key));
                    } else if key.z > ROOT_ZOOM {
                        oldest_kept = oldest_kept.min(used(key));
                    }
                }
                assert!(newest_gone + 2 < FRAME, "one in use goes");
                assert!(newest_gone <= oldest_kept, "one goes before an older one");
                assert!(
                    gone.len() == excess || (gone.len() < excess && oldest_kept + 2 >= FRAME),
                    "{excess} asked"
                );
            }
        }
    }

    /// The built nodes for a test: the frame each was last asked for in, all at some 2,000 m.
    struct Stand {
        built: HashMap<TileKey, Cell<u64>>,
        frame: u64,
    }

    impl Pieces for Stand {
        fn built(&self, key: TileKey) -> bool {
            self.built.get(&key).inspect(|used| used.set(self.frame)).is_some()
        }
        fn current(&self, key: TileKey) -> bool {
            self.built(key)
        }
        fn bounds(&self, key: TileKey) -> (DVec3, f64) {
            Terrain::bounds_between(key, (1_900.0, 2_150.0))
        }
    }

    /// A small picture's view, 1.2 rad wide and 0.8 high.
    fn looking(eye: DVec3, forward: glam::Vec3, up: glam::Vec3) -> Camera {
        let right = forward.cross(up).normalize();
        let up = right.cross(forward);
        // Inward, off its four sides.
        let side = |across: glam::Vec3, half: f32| (forward * half.sin() + across * half.cos()).extend(0.0);
        Camera {
            eye,
            planes: [side(right, 0.6), side(-right, 0.6), side(up, 0.4), side(-up, 0.4)],
            pixels_per_radian: 220.0,
            horizon: Some((eye.length_squared() - OCCLUDER_RADIUS * OCCLUDER_RADIUS).sqrt()),
        }
    }

    /// A node's bounds take over a microsecond to work out, and a frame chooses among a thousand and more. So
    /// each is asked for once: twice made the frame 1.5 ms longer (docs/design/m8-ground-pictures.md, GP7).
    #[test]
    fn choosing_asks_for_a_nodes_bounds_once() {
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        struct Counted(std::cell::RefCell<HashMap<TileKey, usize>>);
        impl Pieces for Counted {
            fn built(&self, key: TileKey) -> bool {
                key.z < 13 || key.z == 13 && !key.x.is_multiple_of(3)
            }
            fn current(&self, key: TileKey) -> bool {
                self.built(key)
            }
            fn bounds(&self, key: TileKey) -> (DVec3, f64) {
                *self.0.borrow_mut().entry(key).or_default() += 1;
                Terrain::bounds_between(key, (1_900.0, 2_150.0))
            }
        }
        let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
        let [north, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let eye = DVec3::from(to_ecef(lat, lon, 2_450.0));
        let camera = looking(eye, (north + down * 0.1).normalize().as_vec3(), -down.as_vec3());
        let (pieces, mut chosen) = (Counted(Default::default()), Visit::default());
        for root in roots() {
            visit(&pieces, root, &camera, &mut chosen);
        }
        assert!(chosen.draws.len() > 60 && !chosen.builds.is_empty() && !chosen.waiting.is_empty());
        let asked = pieces.0.into_inner();
        assert_eq!(asked.values().max(), Some(&1), "of {} nodes", asked.len());
    }

    /// Gate GF4 of docs/design/m8-ground-flash-mend.md: with only the nodes in use kept, a camera that
    /// flies, turns on the spot and looks round never draws a node that its children stood for the
    /// frame before, and no shadow cascade loses a node it went through.
    #[test]
    fn the_ground_never_falls_back_to_a_coarser_node() {
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        let half_diagonal = 0.6_f32;
        let mut stand = Stand { built: HashMap::new(), frame: 0 };
        let (mut replaced, mut cast) = (HashSet::new(), [const { Vec::<TileKey>::new() }; 3]);
        let (mut had, mut caster_builds) = (HashSet::new(), Vec::new());
        let (mut let_go_in_all, mut most_drawn, mut fine) = (0, 0, 0);
        for frame in 1..=700_u64 {
            stand.frame = frame;
            // Settling, then a flight north-east at 60 m a frame, a turn on the spot, and a flight on.
            let flown = 60.0 * (frame.clamp(150, 350) - 150 + frame.clamp(550, 700) - 550) as f64;
            let heading = (40.0 + 2.0 * (frame.clamp(350, 550) - 350) as f64) * DEG;
            let lat = 43.6 * DEG + flown * 0.7 / 6_370_000.0;
            let lon = -110.74 * DEG + flown * 0.7 / 4_600_000.0;
            let eye = DVec3::from(to_ecef(lat, lon, 2_450.0));
            let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
            let forward = (north * heading.cos() + east * heading.sin() + down * 0.1).normalize().as_vec3();
            let sun = (-north * 0.9 - down * 0.4).normalize().as_vec3();
            let camera = looking(eye, forward, -down.as_vec3());
            let mut chosen = Visit::default();
            for root in roots() {
                visit(&stand, root, &camera, &mut chosen);
            }
            for (key, pixels) in &chosen.draws {
                assert!(
                    key.z == MAX_ZOOM || *pixels <= SPLIT_PIXELS || !replaced.contains(key),
                    "frame {frame}: {} is drawn, and its children were the frame before",
                    key.name()
                );
                fine += usize::from(key.z > 12);
            }
            let drawn: HashMap<TileKey, u32> = chosen.draws.iter().map(|(key, _)| (*key, 0)).collect();
            replaced = ancestors_of(&drawn);
            most_drawn = most_drawn.max(drawn.len());

            let mut wants = std::mem::take(&mut caster_builds);
            for (i, far) in vfs_render::CASCADE_SPLITS.iter().enumerate().take(3) {
                let near = if i == 0 { 0.5 } else { vfs_render::CASCADE_SPLITS[i - 1] };
                let (matrix, texel) = vfs_render::cascade(eye, forward, sun, near, *far, half_diagonal);
                // A coarse map, as the picture is: fewer nodes, in less time.
                let volume = CasterVolume { eye, matrix, texel: 6.0 * f64::from(texel) };
                let node = |key: TileKey| caster_node(&stand, key);
                let (receivers, above) = if i == 0 {
                    (drawn.clone(), replaced.clone())
                } else {
                    cascade_receivers(eye, 0.9 * f64::from(near), &drawn, &node)
                };
                let selected = select_casters(&volume, &receivers, &above, &node);
                let before = ancestors_of(&cast[i].iter().map(|key| (*key, 0)).collect());
                for want in &selected.wants {
                    assert!(
                        !had.contains(want) || parent(*want).is_none_or(|up| !before.contains(&up)),
                        "frame {frame}, cascade {i}: {} was there the frame before",
                        want.name()
                    );
                }
                caster_builds.extend_from_slice(&selected.wants);
                cast[i] = [selected.receivers, selected.extras].concat();
            }

            // What was there for this frame's choosing, then a few more, and all not in use let go.
            had = stand.built.keys().copied().collect();
            let mut builds = [chosen.builds, chosen.beside].concat();
            builds.sort_by(|a, b| b.1.total_cmp(&a.1));
            wants.sort_unstable();
            for key in builds.into_iter().map(|(key, _)| key).chain(wants).take(12) {
                stand.built.insert(key, Cell::new(frame));
            }
            let excess = stand.built.len();
            for key in let_go(stand.built.iter().map(|(key, used)| (*key, used.get())), frame, excess) {
                stand.built.remove(&key);
                let_go_in_all += 1;
            }
        }
        assert!(most_drawn > 60 && fine > 1_000, "too little ground: {most_drawn} at the most, {fine} fine");
        assert!(let_go_in_all > 300, "only {let_go_in_all} let go");
    }

    /// The terrain's own part of GF4: what the choosing asks for counts as used, and nothing else.
    #[test]
    fn asking_for_a_built_node_keeps_it() {
        use vfs_world::geoid::Geoid;
        let Some(mut capture) = vfs_render::Capture::for_test(64, 64) else { return };
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap();
        let surface = SurfaceSnapshot::new(Arc::new(geoid));
        let link = TerrainLink::new(Arc::new(WorldTerrain::new(surface.clone())));
        capture.add_pass_with(|gpu, layout| {
            let (imagery, cover) = (imagery::Imagery::offline(gpu), landcover::LandCover::offline(gpu));
            let mut terrain = Terrain::with(gpu, layout, link, imagery, cover);
            let [a, b, c, unbuilt] = children(TileKey { z: 9, x: 98, y: 186 });
            for key in [a, b, c] {
                terrain.build(gpu, &surface, key);
            }
            terrain.frame = 5;
            assert!(terrain.built(a) && !terrain.built(unbuilt));
            // Built, though not on real heights.
            assert!(!terrain.current(b));
            terrain.bounds(c);
            assert_eq!([a, b, c].map(|key| terrain.meshes[&key].last_used.get()), [5, 5, 0]);
            Box::new(terrain)
        });
    }

    /// 21 in use, the roots with them, make room for 42: of 56 the 14 longest out of use go, once the room
    /// is down.
    #[test]
    fn there_is_room_for_twice_the_nodes_in_use() {
        use vfs_world::geoid::Geoid;
        let Some(mut capture) = vfs_render::Capture::for_test(64, 64) else { return };
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap();
        let surface = SurfaceSnapshot::new(Arc::new(geoid));
        let link = TerrainLink::new(Arc::new(WorldTerrain::new(surface.clone())));
        capture.add_pass_with(|gpu, layout| {
            let (imagery, cover) = (imagery::Imagery::offline(gpu), landcover::LandCover::offline(gpu));
            let mut terrain = Terrain::with(gpu, layout, link, imagery, cover);
            assert_eq!(terrain.room.limits(), 4_000..=12_000);
            let start = Instant::now();
            terrain.room = Room::new(TIMES, 3..=100, start);
            let keys: Vec<_> = (0..40).map(|x| TileKey { z: 11, x: 392 + x, y: 744 }).collect();
            for &key in &keys {
                terrain.build(gpu, &surface, key);
            }
            // All of them in one frame, asked for twice each, then the first five for two seconds.
            let mut kept = Vec::new();
            for i in 0..20 {
                terrain.frame += 1;
                let used = &keys[..if i == 0 { 40 } else { 5 }];
                for key in roots().chain(used.iter().copied()) {
                    assert!(terrain.built(key));
                    terrain.current(key);
                }
                terrain.tidy(start + i * Duration::from_millis(100));
                kept.push(terrain.meshes.len());
            }
            assert_eq!((roots().count(), kept[1], kept[19]), (16, 56, 42), "{kept:?}");
            assert!(keys[..5].iter().all(|&key| terrain.built(key)));
            Box::new(terrain)
        });
    }

    /// The spheres kept in the nodes and by node (docs/design/m8-kept-bounds.md) are the ones their
    /// heights give, through a node built again, one out of date and another airport.
    #[test]
    fn kept_bounds_follow_the_ground() {
        use vfs_world::geoid::Geoid;
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        let Some(mut capture) = vfs_render::Capture::for_test(64, 64) else { return };
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap();
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        let world = Arc::new(WorldTerrain::new(surface.clone()));
        let link = TerrainLink::new(Arc::clone(&world));
        capture.add_pass_with(|gpu, layout| {
            let (imagery, cover) = (imagery::Imagery::offline(gpu), landcover::LandCover::offline(gpu));
            let mut terrain = Terrain::with(gpu, layout, link, imagery, cover);
            let flat = |key, height: f32| {
                Arc::new(TerrainTile::from_heights(key, vec![height; TILE_SIZE * TILE_SIZE]).unwrap())
            };
            let own = |terrain: &Terrain, key| Terrain::bounds_between(key, terrain.height_range(key));
            let wide = |key| Terrain::bounds_between(key, ANY_HEIGHT);
            let chosen = |terrain: &Terrain, key| {
                let node = caster_node(terrain, key);
                (node.centre, node.radius)
            };
            let next = |terrain: &mut Terrain, surface: &SurfaceSnapshot| {
                world.publish(surface.clone());
                terrain.note_changes();
            };
            let [here, beside, ..] = children(TileKey { z: 11, x: 393, y: 746 });

            // On the plain, then a tile comes under it: out of date, and with other bounds once built again.
            terrain.build(gpu, &surface, here);
            let plain = terrain.bounds(here);
            assert_eq!((plain, chosen(&terrain, here)), (own(&terrain, here), wide(here)));
            let outdated = |terrain: &Terrain, key| terrain.outdated(key, &terrain.meshes[&key]);
            next(&mut terrain, &surface);
            assert!(!outdated(&terrain, here), "nothing has changed");
            surface.insert_tile(flat(here, 2_000.0)).unwrap();
            next(&mut terrain, &surface);
            assert!(outdated(&terrain, here), "the tile under it went unnoticed");
            terrain.build(gpu, &surface, here);
            assert_ne!(terrain.bounds(here), plain);
            assert_eq!(terrain.bounds(here), own(&terrain, here));
            assert_eq!(chosen(&terrain, here), own(&terrain, here), "current, so by its own heights");

            // A tile beside it: out of date again, so by any height until it's built again.
            surface.insert_tile(flat(beside, 2_600.0)).unwrap();
            next(&mut terrain, &surface);
            assert_eq!(chosen(&terrain, here), wide(here));
            // A view that looks up from just over a node, so that only ground higher than its own is in it.
            let over = |(centre, radius): (DVec3, f64)| {
                let up = centre.normalize();
                let planes = [up.as_vec3().extend(0.0); 4];
                Camera {
                    eye: centre + up * (radius + 100.0),
                    planes,
                    pixels_per_radian: 220.0,
                    horizon: None,
                }
            };
            let bounds = terrain.bounds(here);
            assert!(in_sight(&terrain, here, bounds, &over(bounds)), "its ground may be higher by now");
            terrain.build(gpu, &surface, here);
            assert_eq!(chosen(&terrain, here), own(&terrain, here));
            let bounds = terrain.bounds(here);
            assert!(!in_sight(&terrain, here, bounds, &over(bounds)), "it's known how high it is");

            // Another airport: every node is out of date.
            surface.set_airport(&vfs_world::airports::find_airport("KJAC").unwrap()).unwrap();
            next(&mut terrain, &surface);
            assert!(terrain.meshes.keys().all(|&key| outdated(&terrain, key)));
            assert_eq!(chosen(&terrain, here), wide(here));

            // The spheres by node: each its own, asked for once or again, and never more than the most.
            for key in roots().flat_map(children).chain(children(here)).chain([here, beside, here]) {
                assert_eq!(terrain.widest(key), wide(key), "{key:?}");
            }
            for x in 0..MAX_WIDE as u32 + 10 {
                terrain.widest(TileKey { z: 15, x, y: 11_000 });
                assert!(terrain.wide.borrow().len() <= MAX_WIDE);
            }
            assert_eq!(terrain.widest(here), wide(here));
            Box::new(terrain)
        });
    }

    /// docs/design/m8-ground-pieces.md: each way the ground changes, its nodes are compared with it once,
    /// when they're asked for, however long that is after.
    #[test]
    fn a_node_is_compared_with_the_ground_when_its_asked_for() {
        use vfs_world::geoid::Geoid;
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        use vfs_world::water_floors::FloorTriangle;
        let Some(mut capture) = vfs_render::Capture::for_test(64, 64) else { return };
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap();
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        let [here, beside, ..] = children(TileKey { z: 13, x: 1573, y: 2985 });
        let tile = |key, height: f32| {
            Arc::new(TerrainTile::from_heights(key, vec![height; TILE_SIZE * TILE_SIZE]).unwrap())
        };
        for key in [here, beside] {
            surface.insert_tile(tile(key, 2_000.0)).unwrap();
        }
        let world = Arc::new(WorldTerrain::new(surface.clone()));
        let link = TerrainLink::new(Arc::clone(&world));
        capture.add_pass_with(|gpu, layout| {
            let (imagery, cover) = (imagery::Imagery::offline(gpu), landcover::LandCover::offline(gpu));
            let mut terrain = Terrain::with(gpu, layout, Arc::clone(&link), imagery, cover);
            let next = |terrain: &mut Terrain, surface: &SurfaceSnapshot| {
                world.publish(surface.clone());
                terrain.note_changes();
            };
            next(&mut terrain, &surface);
            terrain.build(gpu, &surface, here);
            terrain.build(gpu, &surface, beside);
            assert!(terrain.current(here) && terrain.current(beside));

            // The one it lies beside goes. It's told at once, and also when asked only after another change.
            surface.remove_tile(beside);
            next(&mut terrain, &surface);
            assert!(!terrain.current(here), "the tile beside it went unnoticed");
            assert!(!terrain.current(here), "forgotten once it was told");
            surface.insert_tile(tile(TileKey { z: 13, x: 100, y: 100 }, 0.0)).unwrap();
            next(&mut terrain, &surface);
            assert!(!terrain.current(here) && !terrain.current(beside), "forgotten at the next change");

            // Gone and back while nobody asks: it's still the ground it was built on.
            surface.insert_tile(tile(beside, 2_000.0)).unwrap();
            next(&mut terrain, &surface);
            terrain.build(gpu, &surface, here);
            assert!(terrain.current(here));
            surface.remove_tile(beside);
            next(&mut terrain, &surface);
            surface.insert_tile(tile(beside, 2_000.0)).unwrap();
            next(&mut terrain, &surface);
            assert!(terrain.current(here), "built again for nothing");

            // Water drawn over it.
            let water = FloorTriangle {
                xy: [[0.0, 0.0], [4096.0, 0.0], [0.0, 4096.0]],
                msl: [1_990.0; 3],
                ocean: false,
            };
            link.floors.set(here, vec![water]);
            next(&mut terrain, &surface);
            assert!(!terrain.current(here), "the water went unnoticed");
            terrain.build(gpu, &surface, here);
            assert!(terrain.current(here));

            // What comes in the middle of a frame is the next one's: the shadows ask about the same ground
            // as the camera.
            surface.insert_tile(tile(TileKey { z: 13, x: 102, y: 100 }, 0.0)).unwrap();
            next(&mut terrain, &surface);
            let mut later = surface.clone();
            later.remove_tile(beside);
            world.publish(later);
            assert!(terrain.current(here), "one frame, two grounds");
            terrain.note_changes();
            assert!(!terrain.current(here));
            next(&mut terrain, &surface);
            terrain.build(gpu, &surface, here);

            // Another airport's runways, told only after one more change.
            surface.set_airport(&vfs_world::airports::find_airport("KJAC").unwrap()).unwrap();
            next(&mut terrain, &surface);
            surface.insert_tile(tile(TileKey { z: 13, x: 101, y: 100 }, 0.0)).unwrap();
            next(&mut terrain, &surface);
            assert!(!terrain.current(here), "the runways went unnoticed");
            terrain.build(gpu, &surface, here);
            assert!(terrain.current(here));
            Box::new(terrain)
        });
    }

    /// The same over 300 frames in which tiles, water and runways come and go, and each frame asks for some
    /// of the nodes only, as a view that turns does: one that's said to be current is as if it were built
    /// from the ground there is now, and one that isn't, isn't, or wasn't when it was last asked for.
    #[test]
    fn a_node_said_to_be_current_is_as_built_now() {
        use vfs_world::geoid::Geoid;
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        use vfs_world::water_floors::FloorTriangle;
        let Some(mut capture) = vfs_render::Capture::for_test(64, 64) else { return };
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap();
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        let world = Arc::new(WorldTerrain::new(surface.clone()));
        let link = TerrainLink::new(Arc::clone(&world));
        // Jackson Hole's airport and its 16 finest tiles, each at its own height. Those come and go. The
        // coarser ones under them stay: where one shows beside a finer one, what's under the finer one
        // reaches the corner between them, and `mesh::outdated` doesn't know of it.
        let square = |z: u8, x: u32, y: u32, n: u32| {
            (0..n * n).map(move |i| TileKey { z, x: x + i % n, y: y + i / n }).collect::<Vec<_>>()
        };
        let nodes = square(14, 3150, 5980, 4);
        let tile = |i: usize, key| {
            let heights = vec![1_900.0 + 10.0 * i as f32; TILE_SIZE * TILE_SIZE];
            Arc::new(TerrainTile::from_heights(key, heights).unwrap())
        };
        for (i, key) in square(13, 1574, 2989, 4).into_iter().enumerate() {
            surface.insert_tile(tile(20 + i, key)).unwrap();
        }
        let airport = vfs_world::airports::find_airport("KJAC").unwrap();
        capture.add_pass_with(|gpu, layout| {
            let (imagery, cover) = (imagery::Imagery::offline(gpu), landcover::LandCover::offline(gpu));
            let mut terrain = Terrain::with(gpu, layout, Arc::clone(&link), imagery, cover);
            let mut state = 0x2545_F491_4F6C_DD1D_u64;
            let mut below = |n: usize| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 33) as usize % n
            };
            let (mut told, mut current, mut again) = (HashSet::new(), 0, 0);
            let (mut airports, mut built_with) = (0, HashMap::new());
            for frame in 0..300 {
                match below(12) {
                    0..8 => {
                        let i = below(nodes.len());
                        if surface.tiles().contains_key(&nodes[i]) {
                            surface.remove_tile(nodes[i]);
                        } else {
                            surface.insert_tile(tile(i, nodes[i])).unwrap();
                        }
                    }
                    8..10 => {
                        let water = FloorTriangle {
                            xy: [[0.0, 0.0], [4096.0, 0.0], [0.0, 4096.0]],
                            msl: [1_800.0 + 5.0 * below(4) as f32; 3],
                            ocean: false,
                        };
                        let water = if below(3) == 0 { vec![] } else { vec![water] };
                        link.floors.set(nodes[below(nodes.len())], water);
                    }
                    10 if frame % 3 == 0 => {
                        airports += 1;
                        if surface.patch_hash().is_empty() {
                            surface.set_airport(&airport).unwrap();
                        } else {
                            surface.set_runways(&[]).unwrap();
                        }
                    }
                    _ => {}
                }
                world.publish(surface.clone());
                terrain.note_changes();
                // A quarter of them in view, and two in three of those that need it built again.
                let first = below(4);
                for &key in &nodes[4 * first..4 * first + 4] {
                    let Some(mesh) = terrain.meshes.get(&key) else { continue };
                    let now = mesh::build(&surface, &link.floors, key).unwrap();
                    let same = (now.centre, now.min_height, now.max_height, now.coarse_error)
                        == (mesh.centre, mesh.min_height, mesh.max_height, mesh.coarse_error)
                        && now.sources == mesh.sources
                        && now.floors == mesh.floors;
                    if terrain.outdated(key, mesh) {
                        let runways = built_with[&key] != airports;
                        assert!(
                            !same || runways || told.contains(&key),
                            "frame {frame}: {key:?} for nothing"
                        );
                        told.insert(key);
                        again += 1;
                    } else {
                        assert!(same, "frame {frame}: {key:?} isn't the ground there is");
                        assert!(!told.contains(&key), "frame {frame}: {key:?} was out of date");
                        current += 1;
                    }
                }
                for &key in &nodes[4 * first..4 * first + 4] {
                    let wanted = terrain.meshes.get(&key).is_none_or(|mesh| terrain.outdated(key, mesh));
                    if wanted && below(3) > 0 {
                        terrain.build(gpu, &surface, key);
                        told.remove(&key);
                        built_with.insert(key, airports);
                    }
                }
            }
            assert!(current > 200 && again > 200 && airports > 5, "{current}, {again}, {airports}");
            Box::new(terrain)
        });
    }

    /// Gate FS4 of docs/design/m8-ground-full-screen.md: a frame that needs more draws than there's room for
    /// makes room, for those only shadows draw too, and the picture is the one with room from the start.
    #[test]
    fn every_draw_fits_however_little_room_there_was() {
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        use vfs_render::{Capture, Exposure, FrameInputs};
        use vfs_world::geoid::Geoid;
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        /// The pass, with a look at it kept outside the capture.
        struct Watched(Arc<Mutex<Terrain>>);
        impl GeometryPass for Watched {
            fn prepare(&mut self, gpu: &Gpu, view: &FrameView) {
                self.0.lock().unwrap().prepare(gpu, view);
            }
            fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
                self.0.lock().unwrap().draw(pass);
            }
            fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>, target: vfs_render::ShadowTarget) {
                self.0.lock().unwrap().draw_shadow(pass, target);
            }
        }
        assert_eq!([0, 3, 4, 5, 8, 9, 100].map(|draws| room_for(4, draws)), [4, 4, 4, 8, 8, 16, 128]);
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let mut surface =
            SurfaceSnapshot::new(Arc::new(Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap()));
        // Heights, since only ground on real ones casts unseen.
        let flat = TerrainTile::from_heights(TileKey { z: 0, x: 0, y: 0 }, vec![0.0; TILE_SIZE * TILE_SIZE]);
        surface.insert_tile(Arc::new(flat.unwrap())).unwrap();
        let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
        let [north, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
        // Looking north and down a little, the sun low behind: ground out of sight casts into the view.
        let forward = (north * 0.97 + down * 0.24).normalize();
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, 400.0)),
            forward: forward.as_vec3(),
            up: (-down + forward * forward.dot(down)).normalize().as_vec3(),
            fov_y: 40f32.to_radians(),
            sun: (-north * 0.97 - down * 0.24).normalize().as_vec3(),
            exposure: Exposure::Manual(8.0),
            dt: 1.0 / 60.0,
        };
        // The picture, the camera's draws, those with the shadows' own, and the room there was at the end.
        let shown = |room: usize| {
            let mut capture = Capture::for_test(160, 120)?;
            let mut watched = None;
            let link = TerrainLink::new(Arc::new(WorldTerrain::new(surface.clone())));
            // Each frame builds all it wants, so that both runs have the same nodes in every frame.
            link.set_build_time(Duration::from_secs(60));
            capture.add_pass_with(|gpu, layout| {
                let (imagery, cover) = (imagery::Imagery::offline(gpu), landcover::LandCover::offline(gpu));
                let mut terrain = Terrain::with(gpu, layout, link, imagery, cover);
                terrain.uniforms = Draws::new(&gpu.device, terrain.uniforms.layout.clone(), room);
                let terrain = Arc::new(Mutex::new(terrain));
                watched = Some(terrain.clone());
                Box::new(Watched(terrain))
            });
            let picture = (0..24).map(|_| capture.frame(&inputs).expect("frame")).last()?;
            let terrain = watched.as_ref()?.lock().unwrap();
            let slots = terrain.casters.iter().flat_map(|c| c.full.iter().chain(&c.coarse).map(|d| d.1));
            let camera = terrain.draws.len();
            Some((picture, camera, camera.max(slots.max()? as usize + 1), terrain.uniforms.room))
        };
        let Some((roomy, camera, all, room)) = shown(FIRST_DRAWS) else { return };
        assert!(camera < all && all < room, "{camera} for the camera, {all} in all, room for {room}");
        // The camera's alone fit in the second.
        for first in [1, camera] {
            let (picture, _, needed, room) = shown(first).unwrap();
            assert_eq!((needed, room), (all, room_for(first, all)), "room for {first} at first");
            assert!(picture == roomy, "another picture with room for {first} at first");
        }
    }

    /// docs/design/m8-ground-pictures.md: a picture that arrives before its node is built is kept for it,
    /// however many are wanted. A view that stands still asks for each once.
    #[test]
    fn a_view_that_stands_still_asks_for_no_picture_twice() {
        use glam::camera::rh::{proj::directx::perspective_infinite_reverse, view::look_to_mat4};
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        use vfs_render::Capture;
        use vfs_world::geoid::Geoid;
        /// Fewer than the view wants.
        const ROOM: usize = 6;
        let Some(mut capture) = Capture::for_test(8, 8) else { return };
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let surface =
            SurfaceSnapshot::new(Arc::new(Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap()));
        let link = TerrainLink::new(Arc::new(WorldTerrain::new(surface)));
        // A node or two a frame, so the pictures come long before the nodes they're for.
        link.set_build_time(Duration::from_micros(20));
        let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
        let [north, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let forward = (north * 0.97 + down * 0.24).normalize().as_vec3();
        let (fov_y, output) = (40f32.to_radians(), (160, 120));
        let view = FrameView {
            eye_ecef: DVec3::from(to_ecef(lat, lon, 400.0)),
            view_proj: perspective_infinite_reverse(fov_y, 4.0 / 3.0, 0.1)
                * look_to_mat4(glam::Vec3::ZERO, forward, -down.as_vec3()),
            sun_ecef: -down.as_vec3(),
            frame: 0,
            viewport: output,
            output,
            fov_y,
            cascades: None,
            dt: 1.0 / 60.0,
        };
        let asked = Arc::new(Mutex::new(Vec::new()));
        capture.add_pass_with(|gpu, layout| {
            let imagery = imagery::Imagery::made_up(gpu, ROOM, asked.clone());
            let mut terrain =
                Terrain::with(gpu, layout, link.clone(), imagery, landcover::LandCover::offline(gpu));
            let (mut quiet, mut waited) = (0, 0);
            for _ in 0..5_000 {
                terrain.prepare(gpu, &view);
                gpu.queue.submit([]);
                let [unbuilt, wanted, uploading, _] = link.pending_parts();
                waited += usize::from(unbuilt > 0 && wanted == 0 && uploading == 0);
                quiet = if link.pending() == 0 { quiet + 1 } else { 0 };
                if quiet == 10 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(quiet, 10, "the view settles");
            assert!(waited > 5, "nodes wait to be built with their pictures there, in {waited} frames");
            Box::new(terrain)
        });
        let asked = asked.lock().unwrap();
        let different: HashSet<TileKey> = asked.iter().copied().collect();
        assert!(different.len() > 3 * ROOM, "{} wanted", different.len());
        assert_eq!(asked.len(), different.len(), "some were asked for again");
    }

    /// Codex's witness on 21ecf3d: ground sunward of the view and outside the camera's frustum
    /// shadows ground the camera sees. It must cast even though the camera never draws it, without
    /// overlapping the drawn receiver, and ground off the cascade must not.
    #[test]
    fn unseen_sunward_ground_casts_into_the_cascades() {
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
        let eye = DVec3::from(to_ecef(lat, lon, 2_300.0));
        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;
        // Looking north, a little down; the sun low in the south, behind the camera.
        let forward = (north * 0.97 - up * 0.24).normalize().as_vec3();
        let sun = (-north * 0.99 + up * 0.14).normalize().as_vec3();
        let half_diagonal = ((30.0f32.to_radians()).tan() * (1.0f32 + (16.0f32 / 9.0).powi(2)).sqrt()).atan();
        let point = |n: f64, e: f64| {
            let p = eye + north * n + east * e;
            let g = vfs_core::geodesy::from_ecef(p.to_array());
            (g.lat, g.lon)
        };
        let tile = |(lat, lon): (f64, f64), z: u8| TileKey::at(lat, lon, z).unwrap();
        let covers = |key: TileKey, at: (f64, f64)| tile(at, key.z) == key;
        let receiver = tile(point(1_000.0, 0.0), 14);
        let drawn = HashMap::from([(receiver, 0u32)]);
        let mut ancestors = HashSet::new();
        let mut key = receiver;
        while let Some(up) = parent(key) {
            ancestors.insert(up);
            key = up;
        }
        // Everything is built on current heights, as after streaming settles.
        let node = |key: TileKey| {
            let (centre, radius) = Terrain::bounds_between(key, (1_900.0, 2_150.0));
            CasterNode { current: true, centre, radius }
        };
        let sunward = point(-3_000.0, 0.0);
        let beside = point(1_000.0, -60_000.0);
        for (i, far) in vfs_render::CASCADE_SPLITS.iter().enumerate() {
            let near = if i == 0 { 0.5 } else { vfs_render::CASCADE_SPLITS[i - 1] };
            let (matrix, texel) = vfs_render::cascade(eye, forward, sun, near, *far, half_diagonal);
            let volume = CasterVolume { eye, matrix, texel: f64::from(texel) };
            let sel = select_casters(&volume, &drawn, &ancestors, &node);
            let total = sel.receivers.len() + sel.extras.len();
            assert!(sel.wants.is_empty(), "cascade {i}: everything is built");
            assert!(total < 600, "cascade {i}: {total} casters");
            if i == 0 {
                assert!(sel.receivers.contains(&receiver), "the drawn receiver casts as a receiver");
                assert!(!sel.extras.contains(&receiver), "the drawn receiver is not an extra");
            }
            assert!(
                sel.extras.iter().any(|k| covers(*k, sunward)),
                "cascade {i}: nothing casts from the sunward ground"
            );
            assert!(
                !sel.receivers.iter().chain(&sel.extras).any(|k| covers(*k, beside)),
                "cascade {i}: ground 60 km west casts"
            );
            // No caster overlaps the receiver unless it is the receiver.
            for k in sel.receivers.iter().chain(&sel.extras) {
                let overlaps = vfs_world::stream::ancestor(receiver, k.z.min(receiver.z))
                    == vfs_world::stream::ancestor(*k, k.z.min(receiver.z));
                assert!(!overlaps || *k == receiver, "cascade {i}: {} overlaps the receiver", k.name());
            }
        }
        // Unbuilt sunward ground is asked for rather than cast from far coarser ancestors.
        let unbuilt = |key: TileKey| CasterNode { current: key.z <= 6, ..node(key) };
        let (matrix, texel) =
            vfs_render::cascade(eye, forward, sun, 0.5, vfs_render::CASCADE_SPLITS[0], half_diagonal);
        let volume = CasterVolume { eye, matrix, texel: f64::from(texel) };
        let sel = select_casters(&volume, &drawn, &ancestors, &unbuilt);
        assert!(!sel.wants.is_empty());
        assert!(sel.receivers.iter().all(|k| *k == receiver));
        assert!(
            sel.extras
                .iter()
                .all(|k| mesh::spacing(*k) / f64::from(texel) <= CASTER_SPLIT_TEXELS * CASTER_COARSEST)
        );
    }

    #[test]
    fn far_cascades_prune_drawn_nodes_wholly_inside_nearer_splits() {
        let lat = 43.6_f64.to_radians();
        let lon = (-110.74_f64).to_radians();
        let eye = mesh::ecef(lat, lon, 2_100.0);
        let north_step = |metres: f64| lat + metres / 6_378_137.0;
        let near = TileKey::at(north_step(400.0), lon, 18).unwrap();
        let mid = TileKey::at(north_step(3_000.0), lon, 15).unwrap();
        let far = TileKey::at(north_step(12_000.0), lon, 12).unwrap();
        let drawn = HashMap::from([(near, 0), (mid, 1), (far, 2)]);
        let node = |key: TileKey| {
            let (centre, radius) = Terrain::bounds_between(key, (1_900.0, 2_100.0));
            CasterNode { current: true, centre, radius }
        };

        let c1_cutoff = CASTER_SPLIT_MARGIN * f64::from(vfs_render::CASCADE_SPLITS[0]);
        let (c1_drawn, c1_ancestors) = cascade_receivers(eye, c1_cutoff, &drawn, &node);
        assert!(!c1_drawn.contains_key(&near), "near z18 node is wholly inside c0");
        assert!(c1_drawn.contains_key(&mid), "mid node receives c1");
        assert!(c1_drawn.contains_key(&far), "far node stays beyond c0");
        assert!(
            !c1_ancestors.contains(&parent(near).unwrap()),
            "near node's z17 parent should not force c1 splits"
        );

        let c2_cutoff = CASTER_SPLIT_MARGIN * f64::from(vfs_render::CASCADE_SPLITS[1]);
        let (c2_drawn, c2_ancestors) = cascade_receivers(eye, c2_cutoff, &drawn, &node);
        assert!(!c2_drawn.contains_key(&near), "near node is wholly inside c1");
        assert!(!c2_drawn.contains_key(&mid), "mid node is wholly inside c1");
        assert!(c2_drawn.contains_key(&far), "far node receives c2");
        assert!(
            !c2_ancestors.contains(&parent(mid).unwrap()),
            "mid node's parent should not force c2 splits"
        );

        // In c1, the kept mid receiver lands in `receivers` while the pruned near ground falls
        // through to a coarser ancestor in `extras`.
        let [north, _, down] = vfs_core::geodesy::ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;
        let forward = (north * 0.98 - up * 0.2).normalize().as_vec3();
        let sun = (-north * 0.9 + up * 0.4).normalize().as_vec3();
        let half_diagonal = ((30.0f32.to_radians()).tan() * (1.0f32 + (16.0f32 / 9.0).powi(2)).sqrt()).atan();
        let (matrix, texel) = vfs_render::cascade(
            eye,
            forward,
            sun,
            vfs_render::CASCADE_SPLITS[0],
            vfs_render::CASCADE_SPLITS[1],
            half_diagonal,
        );
        let volume = CasterVolume { eye, matrix, texel: f64::from(texel) };
        let c1_sel = select_casters(&volume, &c1_drawn, &c1_ancestors, &node);
        assert!(c1_sel.receivers.contains(&mid), "mid node stays in c1 receivers");
        assert!(!c1_sel.receivers.contains(&near), "near node is pruned from c1 receivers");
        assert!(
            c1_sel.extras.iter().any(|&k| k.z < near.z && vfs_world::stream::ancestor(near, k.z) == k),
            "pruned near ground falls through to a coarser extra in c1"
        );
    }

    /// Neighbouring nodes' detail coordinates meet where the nodes do, and a child's are its
    /// parent's quarter, so the materials tile without seams; they stay whole numbers under the wrap.
    #[test]
    fn detail_material_coordinates_run_on_across_nodes() {
        let at = |key: TileKey, u: f32, v: f32| {
            let [su, sv, ou, ov] = material(key);
            ((u * su + ou).rem_euclid(DETAIL_WRAP as f32), (v * sv + ov).rem_euclid(DETAIL_WRAP as f32))
        };
        let key = TileKey::at(43.6_f64.to_radians(), (-110.74_f64).to_radians(), 17).unwrap();
        let east = TileKey { x: key.x + 1, ..key };
        let south = TileKey { y: key.y + 1, ..key };
        assert_eq!(at(key, 1.0, 0.3).0, at(east, 0.0, 0.3).0);
        assert_eq!(at(key, 0.3, 1.0).1, at(south, 0.3, 0.0).1);
        let child = TileKey { z: 18, x: key.x * 2 + 1, y: key.y * 2 };
        assert_eq!(at(child, 0.0, 0.5), at(key, 0.5, 0.25));
        // 128 repeats across a zoom-17 node, some 1.7 m each at Jackson Hole.
        assert_eq!(material(key)[0], 128.0);
        assert!(material(key)[2..].iter().all(|o| o.fract() == 0.0 && (0.0..1024.0).contains(o)));
    }

    /// The shader's detail period is the one node centres are wrapped by, and its longest
    /// wavelength the one that says which nodes want land cover.
    #[test]
    fn the_shader_wraps_the_detail_as_the_nodes_are() {
        let period = format!("const DETAIL_PERIOD_M: f32 = {DETAIL_PERIOD_M:.1};");
        assert!(SHADER.text.contains(&period), "{period}");
        let longest = format!("const DETAIL_LONGEST_M: f32 = {DETAIL_LONGEST_M:.1};");
        assert!(SHADER.text.contains(&longest), "{longest}");
    }

    /// The shader's calendar for the ground is season.rs's.
    #[test]
    fn the_shader_keeps_the_grounds_calendar() {
        use crate::season::*;
        let [a, b, c, d] = GROUND_PHENOLOGY;
        let lines = [
            format!("const GROUND_PHENOLOGY: vec4f = vec4f({a:.1}, {b:.1}, {c:.1}, {d:.1});"),
            format!("const SEASON_REF_LAT_DEG: f32 = {REF_LAT_DEG:.1};"),
            format!("const SEASON_LAT_CLAMP_DEG: f32 = {LAT_CLAMP_DEG:.1};"),
            format!("const SEASON_TROPIC: vec2f = vec2f({:.1}, {:.1});", TROPIC_DEG[0], TROPIC_DEG[1]),
            format!("const SPRING_DAYS_PER_DEG: f32 = {SPRING_DAYS_PER_DEG:.1};"),
            format!("const SPRING_DAYS_PER_100M: f32 = {SPRING_DAYS_PER_100M:.1};"),
            format!("const AUTUMN_DAYS_PER_DEG: f32 = {AUTUMN_DAYS_PER_DEG:.1};"),
            format!("const AUTUMN_DAYS_PER_100M: f32 = {AUTUMN_DAYS_PER_100M:.1};"),
        ];
        for line in lines {
            assert!(SHADER.text.contains(&line), "{line} not in terrain.wgsl");
        }
    }

    /// A node's detail uniform: its centre wrapped into the period, and its imagery's texels,
    /// about 0.43 m at zoom 18 at KJAC's latitude.
    #[test]
    fn a_nodes_detail_is_its_wrapped_centre_and_its_texels() {
        use vfs_core::geodesy::to_ecef;
        use vfs_core::math::DEG;
        let centre = DVec3::from(to_ecef(43.6 * DEG, -110.74 * DEG, 2_000.0));
        let [x, y, z, texel] = detail(centre, Some(TileKey::at(43.6 * DEG, -110.74 * DEG, 18).unwrap()));
        for (wrapped, full) in [x, y, z].into_iter().zip(centre.to_array()) {
            assert!((0.0..DETAIL_PERIOD_M as f32).contains(&wrapped));
            let back = (full - f64::from(wrapped)) / DETAIL_PERIOD_M;
            assert!((back - back.round()).abs() < 1e-6, "{full} wrapped to {wrapped}");
        }
        assert!((texel - 0.432).abs() < 0.002, "{texel}");
        assert_eq!(detail(centre, None)[3], NEUTRAL_TEXEL_M as f32);
    }

    /// Close to the ground the neutral ground, all one colour, shows a grain of its own; from
    /// 1 500 m up, where a pixel spans more than the coarsest grain, it is plain again.
    #[test]
    fn the_ground_has_grain_close_up_and_none_from_high_up() {
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        use vfs_core::types::TerrainSampler;
        use vfs_render::{Capture, Exposure, FrameInputs};
        use vfs_world::geoid::Geoid;
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        const SIZE: (u32, u32) = (160, 120);
        let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else { return };
        let geoid = Geoid::parse_pgm(
            &std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm"))
                .unwrap(),
        )
        .unwrap();
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        let flat =
            TerrainTile::from_heights(TileKey::new(0, 0, 0).unwrap(), vec![2_000.0; TILE_SIZE * TILE_SIZE]);
        surface.insert_tile(Arc::new(flat.unwrap())).unwrap();
        let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
        let ground = surface.sample(lat, lon).height_ellipsoid;
        let link = TerrainLink::new(Arc::new(WorldTerrain::new(surface)));
        capture.add_pass_with(|gpu, layout| {
            Box::new(Terrain::with(
                gpu,
                layout,
                link,
                imagery::Imagery::offline(gpu),
                landcover::LandCover::offline(gpu),
            ))
        });
        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;
        // The mean and spread of the luma in the bottom 40% of the frame, from `height` metres up
        // looking `pitch` degrees down to the north.
        let mut grain = |height: f64, pitch: f64| {
            let pitch = pitch.to_radians();
            let forward = north * pitch.cos() - up * pitch.sin();
            let inputs = FrameInputs {
                eye_ecef: DVec3::from(to_ecef(lat, lon, ground + height)),
                forward: forward.as_vec3(),
                up: (up - forward * forward.dot(up)).normalize().as_vec3(),
                fov_y: 40f32.to_radians(),
                sun: (up * 0.8 + east * 0.6).normalize().as_vec3(),
                exposure: Exposure::Manual(8.0),
                dt: 1.0 / 60.0,
            };
            // Long enough for the nodes under the eye to be built down to the finest.
            let mut pixels = Vec::new();
            for _ in 0..120 {
                pixels = capture.frame(&inputs).expect("frame");
            }
            let start = (SIZE.0 * SIZE.1 * 6 / 10 * 4) as usize;
            let luma: Vec<f64> = pixels[start..]
                .chunks(4)
                .map(|p| (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / 3.0)
                .collect();
            let mean = luma.iter().sum::<f64>() / luma.len() as f64;
            let spread = (luma.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / luma.len() as f64).sqrt();
            (mean, spread)
        };
        let close = grain(2.0, 30.0);
        let high = grain(1_500.0, 60.0);
        eprintln!("luma mean and spread: {close:.2?} from 2 m up, {high:.2?} from 1 500 m");
        assert!(close.1 > 4.0, "the ground close up is plain: {close:.2?}");
        assert!(high.1 < 1.5, "the ground from 1 500 m is grainy: {high:.2?}");
        // The grain neither darkens nor lightens the ground on the whole.
        assert!((close.0 - high.0).abs() < 4.0, "{close:.2?} against {high:.2?}");
    }

    /// A near-black photo texel lifts towards the shadow floor as grey: its JPEG noise, here a
    /// little red and blue with no green, stays as small as it was rather than being multiplied
    /// into a magenta speck (as Teton rock in shadow showed). A bright photo keeps its colour.
    #[test]
    fn near_black_photos_lift_to_grey_not_to_colour() {
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        use vfs_core::types::TerrainSampler;
        use vfs_render::{Capture, Exposure, FrameInputs};
        use vfs_world::geoid::Geoid;
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        const SIZE: (u32, u32) = (96, 64);
        // The mean colour of the bottom half of the frame over ground whose photo is `rgba`.
        let ground = |rgba: [u8; 4], ev: f32| -> Option<[f64; 3]> {
            let mut capture = Capture::for_test(SIZE.0, SIZE.1)?;
            let geoid = Geoid::parse_pgm(
                &std::fs::read(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../public/assets/geoid-egm96-15.pgm"
                ))
                .unwrap(),
            )
            .unwrap();
            let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
            let flat = TerrainTile::from_heights(
                TileKey::new(0, 0, 0).unwrap(),
                vec![2_000.0; TILE_SIZE * TILE_SIZE],
            );
            surface.insert_tile(Arc::new(flat.unwrap())).unwrap();
            let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
            let height = surface.sample(lat, lon).height_ellipsoid;
            let link = TerrainLink::new(Arc::new(WorldTerrain::new(surface)));
            capture.add_pass_with(|gpu, layout| {
                Box::new(Terrain::with(
                    gpu,
                    layout,
                    link,
                    imagery::Imagery::offline_coloured(gpu, rgba),
                    landcover::LandCover::offline(gpu),
                ))
            });
            let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
            let up = -down;
            let forward = (north * 0.5 - up * 0.866).normalize();
            let inputs = FrameInputs {
                eye_ecef: DVec3::from(to_ecef(lat, lon, height + 300.0)),
                forward: forward.as_vec3(),
                up: (up - forward * forward.dot(up)).normalize().as_vec3(),
                fov_y: 40f32.to_radians(),
                sun: (up * 0.8 + east * 0.6).normalize().as_vec3(),
                exposure: Exposure::Manual(ev),
                dt: 1.0 / 60.0,
            };
            let mut pixels = Vec::new();
            for _ in 0..40 {
                pixels = capture.frame(&inputs).expect("frame");
            }
            let half = (SIZE.0 * SIZE.1 / 2 * 4) as usize;
            let n = (pixels.len() - half) as f64 / 4.0;
            Some(std::array::from_fn(|c| {
                pixels[half..].iter().skip(c).step_by(4).map(|&v| f64::from(v)).sum::<f64>() / n
            }))
        };
        let Some(speck) = ground([2, 0, 3, 255], 5.0) else { return };
        let Some(grey) = ground([1, 1, 1, 255], 5.0) else { return };
        eprintln!("near-black photos (2, 0, 3) as {speck:.1?}, (1, 1, 1) as {grey:.1?}");
        assert!(grey[1] > 15.0, "the lifted ground is too dark to judge: {grey:.1?}");
        // Lit alike, the two near-black photos are the same ground; scaled, the speck was
        // (72, 0, 95) where the grey was (20, 20, 30).
        for c in 0..3 {
            assert!(
                (speck[c] - grey[c]).abs() < 2.0,
                "a near-black photo lifts to a colour: {speck:.1?}, grey {grey:.1?}"
            );
        }
        let Some(red) = ground([200, 60, 40, 255], 8.0) else { return };
        eprintln!("red photo (200, 60, 40) as {red:.1?}");
        assert!(red[0] > 2.0 * red[1].max(red[2]), "a red photo isn't red: {red:.1?}");
    }

    /// The grain close up follows what covers the ground: paved built-up ground is smoother than
    /// ground with no land cover, gravel and stones rougher, and water shows none.
    #[test]
    fn the_grain_follows_what_covers_the_ground() {
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        use vfs_core::types::TerrainSampler;
        use vfs_render::{Capture, Exposure, FrameInputs};
        use vfs_world::geoid::Geoid;
        use vfs_world::landcover::{CLASS_SIZE, CLASS_ZOOM, LandCoverTile, class};
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        const SIZE: (u32, u32) = (160, 120);
        let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
        // The luma's spread in the bottom 40% of the frame from 2 m up, looking 30 degrees down to
        // the north, over ground all of `cover`, or with no land cover.
        let grain = |cover: Option<u8>, materials: bool| -> Option<f64> {
            let mut capture = Capture::for_test(SIZE.0, SIZE.1)?;
            let geoid = Geoid::parse_pgm(
                &std::fs::read(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../public/assets/geoid-egm96-15.pgm"
                ))
                .unwrap(),
            )
            .unwrap();
            let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
            let flat = TerrainTile::from_heights(
                TileKey::new(0, 0, 0).unwrap(),
                vec![2_000.0; TILE_SIZE * TILE_SIZE],
            );
            surface.insert_tile(Arc::new(flat.unwrap())).unwrap();
            let ground = surface.sample(lat, lon).height_ellipsoid;
            let link = TerrainLink::new(Arc::new(WorldTerrain::new(surface)));
            capture.add_pass_with(|gpu, layout| {
                let mut land = if materials {
                    let layers = landcover::tests::layers(&landcover::DETAIL_LAYERS);
                    let bytes = vfs_bake::detail::bake(&layers).unwrap();
                    let (size, levels) = landcover::read_detail(&bytes).unwrap();
                    landcover::LandCover::offline_with_detail(gpu, size, &levels)
                } else {
                    landcover::LandCover::offline(gpu)
                };
                if let Some(c) = cover {
                    let here = TileKey::at(lat, lon, CLASS_ZOOM).unwrap();
                    for (dx, dy) in
                        [(-1, -1), (0, -1), (1, -1), (-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1)]
                    {
                        let key = TileKey {
                            z: CLASS_ZOOM,
                            x: here.x.wrapping_add_signed(dx),
                            y: here.y.wrapping_add_signed(dy),
                        };
                        land.insert(
                            gpu,
                            LandCoverTile { key, classes: vec![c; CLASS_SIZE * CLASS_SIZE].into() },
                        );
                    }
                }
                Box::new(Terrain::with(gpu, layout, link, imagery::Imagery::offline(gpu), land))
            });
            let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
            let up = -down;
            let pitch = 30_f64.to_radians();
            let forward = north * pitch.cos() - up * pitch.sin();
            let inputs = FrameInputs {
                eye_ecef: DVec3::from(to_ecef(lat, lon, ground + 2.0)),
                forward: forward.as_vec3(),
                up: (up - forward * forward.dot(up)).normalize().as_vec3(),
                fov_y: 40f32.to_radians(),
                sun: (up * 0.8 + east * 0.6).normalize().as_vec3(),
                exposure: Exposure::Manual(8.0),
                dt: 1.0 / 60.0,
            };
            let mut pixels = Vec::new();
            for _ in 0..120 {
                pixels = capture.frame(&inputs).expect("frame");
            }
            let start = (SIZE.0 * SIZE.1 * 6 / 10 * 4) as usize;
            let luma: Vec<f64> = pixels[start..]
                .chunks(4)
                .map(|p| (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / 3.0)
                .collect();
            let mean = luma.iter().sum::<f64>() / luma.len() as f64;
            Some((luma.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / luma.len() as f64).sqrt())
        };
        let Some(none) = grain(None, false) else { return };
        let built = grain(Some(class::BUILT), false).unwrap();
        let bare = grain(Some(class::BARE), false).unwrap();
        let water = grain(Some(class::WATER), false).unwrap();
        eprintln!(
            "luma spread from 2 m up: no land cover {none:.2}, built up {built:.2}, bare {bare:.2}, water {water:.2}"
        );
        assert!(built < 0.6 * none, "built up {built:.2} against {none:.2}");
        assert!(bare > 1.2 * none, "bare {bare:.2} against {none:.2}");
        assert!(water < 0.5, "water {water:.2}");
        // With detail materials (striped), bare ground takes their structure in place of most of
        // the octaves' blotches (DETAIL_UNDER_MATERIAL): still far rougher than built-up ground,
        // calmer than the octaves alone, as the user chose; water gains none.
        let bare_materials = grain(Some(class::BARE), true).unwrap();
        let water_materials = grain(Some(class::WATER), true).unwrap();
        eprintln!("with materials: bare {bare_materials:.2}, water {water_materials:.2}");
        assert!(
            bare_materials > 2.0 * built,
            "bare with materials {bare_materials:.2} against built up {built:.2}"
        );
        assert!(bare_materials < bare, "bare with materials {bare_materials:.2} against {bare:.2} without");
        assert!((water_materials - water).abs() < 0.1, "water with materials {water_materials:.2}");
    }

    /// Ground from eye height under each kind of land cover, with the detail materials baked under
    /// `VFS_ASSETS_OUT`, written to `VFS_TERRAIN_SHOTS` for look review. The imagery is the neutral
    /// ground's one colour, so what shows is the detail's structure alone.
    #[test]
    #[ignore = "writes frames for look review"]
    fn draw_the_ground_close_up_under_each_cover() {
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        use vfs_core::types::TerrainSampler;
        use vfs_render::{Capture, Exposure, FrameInputs};
        use vfs_world::geoid::Geoid;
        use vfs_world::landcover::{CLASS_SIZE, CLASS_ZOOM, LandCoverTile, class};
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        const SIZE: (u32, u32) = (640, 360);
        let Ok(dir) = std::env::var("VFS_TERRAIN_SHOTS") else { return };
        let Some(assets) = std::env::var_os("VFS_ASSETS_OUT") else { return };
        let bytes = std::fs::read(std::path::Path::new(&assets).join("terrain/detail.ktx2")).unwrap();
        let (size, levels) = landcover::read_detail(&bytes).unwrap();
        let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
        for (name, cover) in [
            ("none", None),
            ("grass", Some(class::GRASS)),
            ("trees", Some(class::TREE)),
            ("shrubs", Some(class::SHRUB)),
            ("crops", Some(class::CROP)),
            ("built", Some(class::BUILT)),
            ("bare", Some(class::BARE)),
            ("snow", Some(class::SNOW)),
            ("moss", Some(class::MOSS)),
        ] {
            let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else { return };
            let geoid = Geoid::parse_pgm(
                &std::fs::read(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../public/assets/geoid-egm96-15.pgm"
                ))
                .unwrap(),
            )
            .unwrap();
            let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
            let flat = TerrainTile::from_heights(
                TileKey::new(0, 0, 0).unwrap(),
                vec![2_000.0; TILE_SIZE * TILE_SIZE],
            );
            surface.insert_tile(Arc::new(flat.unwrap())).unwrap();
            let ground = surface.sample(lat, lon).height_ellipsoid;
            let link = TerrainLink::new(Arc::new(WorldTerrain::new(surface)));
            let levels = levels.clone();
            capture.add_pass_with(|gpu, layout| {
                let mut land = landcover::LandCover::offline_with_detail(gpu, size, &levels);
                if let Some(c) = cover {
                    let here = TileKey::at(lat, lon, CLASS_ZOOM).unwrap();
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let key = TileKey {
                                z: CLASS_ZOOM,
                                x: here.x.wrapping_add_signed(dx),
                                y: here.y.wrapping_add_signed(dy),
                            };
                            land.insert(
                                gpu,
                                LandCoverTile { key, classes: vec![c; CLASS_SIZE * CLASS_SIZE].into() },
                            );
                        }
                    }
                }
                Box::new(Terrain::with(gpu, layout, link, imagery::Imagery::offline(gpu), land))
            });
            let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
            let up = -down;
            let pitch = 25_f64.to_radians();
            let forward = north * pitch.cos() - up * pitch.sin();
            let inputs = FrameInputs {
                eye_ecef: DVec3::from(to_ecef(lat, lon, ground + 1.7)),
                forward: forward.as_vec3(),
                up: (up - forward * forward.dot(up)).normalize().as_vec3(),
                fov_y: 50f32.to_radians(),
                sun: (up * 0.5 + east * 0.8).normalize().as_vec3(),
                exposure: Exposure::Manual(8.0),
                dt: 1.0 / 60.0,
            };
            let mut pixels = Vec::new();
            for _ in 0..120 {
                pixels = capture.frame(&inputs).expect("frame");
            }
            let file = std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), SIZE.0, SIZE.1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
        }
    }

    /// A frame of the weather on the ground, `SIZE`, for the snow and rain tests: from 60 m over
    /// ground all of `cover` (flat, or rising 40 m a texel to the east under the eye: 55 degrees
    /// and more, and lit from the west, so its face is in the sun), looking 50 degrees down to the
    /// north, with the renderer's snow cover and wetness set, or never set.
    fn weather_frame(cover: u8, steep: bool, snow: Option<f32>, wet: Option<f32>) -> Option<Vec<u8>> {
        ground_frame(cover, steep, 43.6, None, |renderer| {
            if let Some(snow) = snow {
                renderer.set_snow_cover(snow);
            }
            if let Some(wet) = wet {
                renderer.set_wetness(wet);
            }
        })
    }

    /// `weather_frame`'s view at `lat_deg` (at -110.74 east), of the neutral ground or of a photo
    /// all `photo` (sRGB), with `set` setting the renderer up before the frames.
    fn ground_frame(
        cover: u8,
        steep: bool,
        lat_deg: f64,
        photo: Option<[u8; 4]>,
        set: impl FnOnce(&mut vfs_render::Renderer),
    ) -> Option<Vec<u8>> {
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        use vfs_core::types::TerrainSampler;
        use vfs_render::{Capture, Exposure, FrameInputs};
        use vfs_world::geoid::Geoid;
        use vfs_world::landcover::{CLASS_SIZE, CLASS_ZOOM, LandCoverTile};
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        let (lat, lon) = (lat_deg * DEG, -110.74 * DEG);
        let mut capture = Capture::for_test(WEATHER_SIZE.0, WEATHER_SIZE.1)?;
        let geoid = Geoid::parse_pgm(
            &std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm"))
                .unwrap(),
        )
        .unwrap();
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        let flat =
            TerrainTile::from_heights(TileKey::new(0, 0, 0).unwrap(), vec![2_000.0; TILE_SIZE * TILE_SIZE]);
        surface.insert_tile(Arc::new(flat.unwrap())).unwrap();
        if steep {
            let heights = (0..TILE_SIZE * TILE_SIZE).map(|i| 2_000.0 + 40.0 * (i % TILE_SIZE) as f32);
            let ramp = TerrainTile::from_heights(TileKey::at(lat, lon, 12).unwrap(), heights.collect());
            surface.insert_tile(Arc::new(ramp.unwrap())).unwrap();
        }
        let ground = surface.sample(lat, lon).height_ellipsoid;
        let link = TerrainLink::new(Arc::new(WorldTerrain::new(surface)));
        capture.add_pass_with(|gpu, layout| {
            let mut land = landcover::LandCover::offline(gpu);
            let here = TileKey::at(lat, lon, CLASS_ZOOM).unwrap();
            for (dx, dy) in (-2..=2).flat_map(|dx| (-2..=2).map(move |dy| (dx, dy))) {
                let key = TileKey {
                    z: CLASS_ZOOM,
                    x: here.x.wrapping_add_signed(dx),
                    y: here.y.wrapping_add_signed(dy),
                };
                land.insert(gpu, LandCoverTile { key, classes: vec![cover; CLASS_SIZE * CLASS_SIZE].into() });
            }
            let imagery = photo.map_or_else(
                || imagery::Imagery::offline(gpu),
                |rgba| imagery::Imagery::offline_coloured(gpu, rgba),
            );
            Box::new(Terrain::with(gpu, layout, link, imagery, land))
        });
        set(capture.renderer_mut());
        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;
        let pitch = 50_f64.to_radians();
        let forward = north * pitch.cos() - up * pitch.sin();
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, ground + 60.0)),
            forward: forward.as_vec3(),
            up: (up - forward * forward.dot(up)).normalize().as_vec3(),
            fov_y: 40f32.to_radians(),
            sun: (up * 0.8 + east * if steep { -0.6 } else { 0.6 }).normalize().as_vec3(),
            exposure: Exposure::Manual(8.0),
            dt: 1.0 / 60.0,
        };
        let mut pixels = Vec::new();
        for _ in 0..120 {
            pixels = capture.frame(&inputs).expect("frame");
        }
        Some(pixels)
    }

    const WEATHER_SIZE: (u32, u32) = (160, 120);

    /// The luma's mean and spread in the bottom 40% of a `weather_frame`.
    fn weather_stats(pixels: &[u8]) -> (f64, f64) {
        let start = (WEATHER_SIZE.0 * WEATHER_SIZE.1 * 6 / 10 * 4) as usize;
        let luma: Vec<f64> = pixels[start..]
            .chunks(4)
            .map(|p| (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / 3.0)
            .collect();
        let mean = luma.iter().sum::<f64>() / luma.len() as f64;
        (mean, (luma.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / luma.len() as f64).sqrt())
    }

    /// Snow lies on open, flat ground at the renderer's snow cover: none changes nothing, full
    /// cover whitens grass and less of a forest (its canopy), water none and a 55 degree slope
    /// little; half cover lies in patches.
    #[test]
    fn snow_lies_on_open_flat_ground_by_its_cover() {
        use vfs_world::landcover::class;
        let frame = |cover: u8, steep: bool, snow: Option<f32>| weather_frame(cover, steep, snow, None);
        let stats = weather_stats;
        let Some(bare) = frame(class::GRASS, false, None) else { return };
        assert_eq!(frame(class::GRASS, false, Some(0.0)).unwrap(), bare, "no snow, no change");
        let grass = stats(&bare);
        let white = stats(&frame(class::GRASS, false, Some(1.0)).unwrap());
        let patches = stats(&frame(class::GRASS, false, Some(0.5)).unwrap());
        let forest = (
            stats(&frame(class::TREE, false, None).unwrap()),
            stats(&frame(class::TREE, false, Some(1.0)).unwrap()),
        );
        let water = (
            stats(&frame(class::WATER, false, None).unwrap()),
            stats(&frame(class::WATER, false, Some(1.0)).unwrap()),
        );
        let slope = (
            stats(&frame(class::GRASS, true, None).unwrap()),
            stats(&frame(class::GRASS, true, Some(1.0)).unwrap()),
        );
        eprintln!(
            "luma (mean, spread): grass {grass:.1?}, snowed {white:.1?}, half {patches:.1?}; forest {forest:.1?}; \
             water {water:.1?}; 55 degree slope {slope:.1?}"
        );
        let gain = |(before, after): ((f64, f64), (f64, f64))| after.0 - before.0;
        let open = white.0 - grass.0;
        assert!(open > 40.0, "snow on grass brightens it {open:.1} levels");
        assert!(
            patches.0 > grass.0 + 0.2 * open && patches.0 < white.0 - 0.2 * open,
            "half cover {patches:.1?}"
        );
        assert!(
            patches.1 > white.1 + 5.0,
            "half cover lies in patches: spread {patches:.1?} against {white:.1?}"
        );
        let trees = gain(forest);
        // Under the canopy 45% of the snow shows, more of the gain on screen as the tone map
        // compresses the brightest levels.
        assert!(trees > 0.2 * open && trees < 0.85 * open, "under trees {trees:.1} against {open:.1}");
        assert!(gain(water).abs() < 0.5, "water {water:.1?}");
        assert!(gain(slope) < 0.15 * open, "a 55 degree slope {slope:.1?} against {open:.1}");
    }

    /// The day's snow map (docs/design/snow.md) lies where its cells say: a map all under snow
    /// shows as the weather's full cover, to the bit; one with none, or one far away, changes
    /// nothing; and one under snow east of the eye only whitens the frame's right (the view looks
    /// north) and leaves its left as it was.
    #[test]
    fn the_day_s_snow_map_lies_where_its_cells_say() {
        use vfs_core::geodesy::{ned_basis, to_ecef};
        use vfs_core::math::DEG;
        use vfs_render::SnowGrid;
        use vfs_world::landcover::class;
        const SIZE: usize = 64;
        // A window of 4 m cells round `lat_deg`, -110.74 east (`ground_frame`'s eye), each cell
        // from `cell(column, row)`.
        let grid = |lat_deg: f64, cell: &dyn Fn(usize, usize) -> u8| {
            let (lat, lon) = (lat_deg * DEG, -110.74 * DEG);
            let [north, east, _] = ned_basis(lat, lon).map(DVec3::from_array);
            SnowGrid {
                anchor: DVec3::from(to_ecef(lat, lon, 0.0)),
                east,
                north,
                cell_m: 4.0,
                size: SIZE,
                cells: (0..SIZE * SIZE).map(|i| cell(i % SIZE, i / SIZE)).collect(),
            }
        };
        let frame = |map: Option<SnowGrid>, weather: Option<f32>| {
            ground_frame(class::GRASS, false, 43.6, None, |renderer| {
                renderer.set_snow_map(map);
                if let Some(cover) = weather {
                    renderer.set_snow_cover(cover);
                }
            })
        };
        let Some(bare) = frame(None, None) else { return };
        let snowed = frame(None, Some(1.0)).unwrap();
        assert_eq!(frame(Some(grid(43.6, &|_, _| 255)), None).unwrap(), snowed, "all snow, as full cover");
        assert_eq!(frame(Some(grid(43.6, &|_, _| 0)), None).unwrap(), bare, "no snow, no change");
        assert_eq!(frame(Some(grid(44.6, &|_, _| 255)), None).unwrap(), bare, "a window 110 km away");
        // East of the eye under snow, west bare.
        let half =
            frame(Some(grid(43.6, &|column, _| if column >= SIZE / 2 { 255 } else { 0 })), None).unwrap();
        // The bottom 40%'s mean luma over the columns from `from` to `to` (fractions of the width).
        let luma = |pixels: &[u8], from: f64, to: f64| {
            let (width, height) = (WEATHER_SIZE.0 as usize, WEATHER_SIZE.1 as usize);
            let columns = (from * width as f64) as usize..(to * width as f64) as usize;
            let mut sum = 0.0;
            let mut count = 0.0;
            for row in height * 6 / 10..height {
                for column in columns.clone() {
                    let p = &pixels[(row * width + column) * 4..][..3];
                    sum += p.iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0;
                    count += 1.0;
                }
            }
            sum / count
        };
        let (left, right) = (luma(&half, 0.0, 0.3), luma(&half, 0.7, 1.0));
        eprintln!(
            "luma left, right: bare {:.1}, {:.1}; snowed {:.1}, {:.1}; half {left:.1}, {right:.1}",
            luma(&bare, 0.0, 0.3),
            luma(&bare, 0.7, 1.0),
            luma(&snowed, 0.0, 0.3),
            luma(&snowed, 0.7, 1.0)
        );
        assert!((left - luma(&bare, 0.0, 0.3)).abs() < 0.5, "the west stays bare: {left:.1}");
        assert!((right - luma(&snowed, 0.7, 1.0)).abs() < 0.5, "the east is white: {right:.1}");
        assert!(right > luma(&bare, 0.7, 1.0) + 40.0, "snow brightens the east: {right:.1}");
    }

    /// Out of season the ground's greens turn towards straw, by its land cover and by how green
    /// its photo is (docs/design/seasons.md): at Jackson Hole's latitude and height, a green
    /// photo of grass in January keeps about its luma but loses its green to red; July and no
    /// season leave it as it was, to the bit; the woods turn less than grass; and water, built-up
    /// ground, a photo with no green in it, the southern summer and the tropics don't turn at all.
    #[test]
    fn the_ground_turns_with_the_season_by_its_cover_and_greenness() {
        use vfs_world::landcover::class;
        const GREEN: [u8; 4] = [78, 104, 52, 255];
        const DRY: [u8; 4] = [128, 120, 100, 255];
        // 15 January and 15 July, as 0-based days of the year.
        const JANUARY: f32 = 14.0;
        const JULY: f32 = 195.0;
        let frame = |cover: u8, lat: f64, photo: [u8; 4], day: Option<f32>| {
            ground_frame(cover, false, lat, Some(photo), |renderer| renderer.set_season(day))
        };
        // The bottom 40%'s mean red, green and blue.
        let mean = |pixels: &[u8]| {
            let start = (WEATHER_SIZE.0 * WEATHER_SIZE.1 * 6 / 10 * 4) as usize;
            let mut sum = [0.0f64; 3];
            for p in pixels[start..].chunks(4) {
                for (s, &c) in sum.iter_mut().zip(p) {
                    *s += f64::from(c);
                }
            }
            sum.map(|s| s / (pixels.len() - start) as f64 * 4.0)
        };
        let Some(grass) = frame(class::GRASS, 43.6, GREEN, None) else { return };
        assert_eq!(frame(class::GRASS, 43.6, GREEN, Some(JULY)).unwrap(), grass, "July, no change");
        let winter = frame(class::GRASS, 43.6, GREEN, Some(JANUARY)).unwrap();
        let (summer_rgb, winter_rgb) = (mean(&grass), mean(&winter));
        let trees = (
            mean(&frame(class::TREE, 43.6, GREEN, None).unwrap()),
            mean(&frame(class::TREE, 43.6, GREEN, Some(JANUARY)).unwrap()),
        );
        eprintln!(
            "grass {summer_rgb:.1?}, in January {winter_rgb:.1?}; trees {:.1?}, in January {:.1?}",
            trees.0, trees.1
        );
        let browner = |(before, after): ([f64; 3], [f64; 3])| (after[0] - after[1]) - (before[0] - before[1]);
        let luma = |rgb: [f64; 3]| 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
        let grass_turn = browner((summer_rgb, winter_rgb));
        assert!(grass_turn > 15.0, "January grass {winter_rgb:.1?} against {summer_rgb:.1?}");
        assert!(winter_rgb[0] > winter_rgb[1], "January grass still green: {winter_rgb:.1?}");
        let kept = luma(winter_rgb) / luma(summer_rgb);
        assert!(kept > 0.9 && kept < 1.2, "January grass keeps {kept:.3} of its luma");
        let trees_turn = browner(trees);
        assert!(
            trees_turn > 2.0 && trees_turn < 0.6 * grass_turn,
            "the woods turn {trees_turn:.1} against grass's {grass_turn:.1}"
        );
        for (what, cover, lat, photo) in [
            ("water", class::WATER, 43.6, GREEN),
            ("built-up ground", class::BUILT, 43.6, GREEN),
            ("a photo with no green", class::GRASS, 43.6, DRY),
            ("the southern summer", class::GRASS, -43.6, GREEN),
            ("the tropics", class::GRASS, 12.0, GREEN),
        ] {
            let off = frame(cover, lat, photo, None).unwrap();
            assert_eq!(frame(cover, lat, photo, Some(JANUARY)).unwrap(), off, "{what} turned in January");
        }
    }

    /// Rain darkens the ground by what covers it: none changes nothing; soaked, bare ground keeps
    /// about two thirds of its luma on screen, grass and forest, whose blades and leaves shed most
    /// of it, less of a loss, and water none.
    #[test]
    fn rain_darkens_the_ground_by_what_covers_it() {
        use vfs_world::landcover::class;
        let Some(dry) = weather_frame(class::BARE, false, None, None) else { return };
        assert_eq!(weather_frame(class::BARE, false, None, Some(0.0)).unwrap(), dry, "dry, no change");
        // The share of its luma each cover keeps soaked.
        let kept = |cover: u8| {
            let dry = weather_stats(&weather_frame(cover, false, None, None).unwrap()).0;
            weather_stats(&weather_frame(cover, false, None, Some(1.0)).unwrap()).0 / dry
        };
        let (bare, grass, forest, water) =
            (kept(class::BARE), kept(class::GRASS), kept(class::TREE), kept(class::WATER));
        eprintln!("luma kept soaked: bare {bare:.3}, grass {grass:.3}, forest {forest:.3}, water {water:.3}");
        assert!(bare > 0.55 && bare < 0.9, "bare ground keeps {bare:.3}");
        assert!(grass > bare + 0.03 && grass < 0.97, "grass keeps {grass:.3} against bare's {bare:.3}");
        assert!(forest > bare + 0.03 && forest < 0.97, "forest keeps {forest:.3} against bare's {bare:.3}");
        assert!((water - 1.0).abs() < 0.005, "water keeps {water:.3}");
    }

    #[test]
    fn only_current_meshes_on_real_elevation_cull_on_their_own_heights() {
        assert!(heights_current(Some(&sources(Some(12))), false));
        assert!(!heights_current(Some(&sources(None)), false), "built before its elevation arrived");
        assert!(!heights_current(Some(&sources(Some(12))), true), "outdated since it was built");
        assert!(!heights_current(None, false), "not built");
    }
}
