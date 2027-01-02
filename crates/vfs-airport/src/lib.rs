//! The airport the flight starts at, drawn on the physics surface: every runway's asphalt, paint
//! and edge and threshold lights, with approach lights and a PAPI on the runway being flown.
//!
//! The app hands the [`AirportController`] the airport and the surface; the pass rebuilds its
//! mesh when either changes, off the render thread (`builder.rs`), and recolours the PAPI and
//! runs the approach lights' sequenced flash every frame.

mod builder;
mod geometry;
pub mod kit;
mod kit_procedural;
mod turf;
mod upload;

use std::sync::{Arc, Mutex, MutexGuard};

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use vfs_core::types::TerrainSampler;
use vfs_render::{
    FOG_WGSL, FORWARD_WGSL, FrameView, GeometryPass, Gpu, Hot, LAMP_POOLS_WGSL, PoolLamp, Reloads, Shader,
    Source, Uplight, VIEW_WGSL, depth_state, gbuffer_targets, lamp_pipelines, lamp_pool_constants,
    transparent_depth_state, transparent_target,
};
use vfs_world::airports::Airport;

use turf::{TurfMesh, TurfPipelines};

pub use geometry::{
    APPROACH_BEAM, BAR_BEAM, BLUE, FACADE_HEIGHT, FACADE_LUMENS, FloodMast, Geometry, Light, LightKind,
    MAST_HEIGHT, MAST_LUMENS, MAST_SPACING, PAPI_BEAM, TaxiwayPlan, beam, papi_colour, papi_unit_colour,
    reciprocal,
};
pub use kit::{
    BuildingFootprint, EmissionProfile, FEATURED_AIRPORT_ICAOS, KJAC_LAYOUT_TOML, KitError, Layout,
    LayoutCatalogueDelta, MAPPED_WINDSOCK, Near, NearTile, PavementObstacles, PlacedStructure, RunwayFrame,
    RunwaySpec, StructureFootprint, StructureSpec, WaterOutline, is_featured_airport, layout_for,
    model_to_ecef_rotation, place_kit, place_kjac_kit, procedural_kit, procedural_kit_with_obstacles,
    resolve_kit_glb_for_schema, resolve_kit_glb_path,
};

const AIRPORT_WGSL: Shader = vfs_render::shader!("airport.wgsl");
/// The sequenced flashers' flash runs towards the threshold twice a second, a flasher dark
/// until its turn and then `FLASH_BOOST` times a steady approach light. The boost is an estimate.
const FLASH_PERIOD: f64 = 0.5;
const FLASH_BOOST: f32 = 2.4;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    offset: [f32; 4],
    /// xyz: the ellipsoid's normal at the anchor, the way the floodlight masts stand.
    up: [f32; 4],
}

/// The apron floodlights' light, their lumens their own (taxiways.rs): a cool white, against the
/// airport's incandescent [1, 0.95, 0.82]; switched on at sunset; the head 2 m across. Estimates.
const FLOOD_COLOUR: [f32; 3] = [0.92, 0.96, 1.0];
const FLOOD_ON_DEG: f64 = -1.0;
const FLOOD_LENS_M: f32 = 2.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightInstance {
    centre: [f32; 3],
    size: f32,
    colour: [f32; 3],
    /// The lamp's intensity in frame units: candela over `NITS_PER_UNIT`.
    intensity: f32,
    /// How high the fixture stands over the surface, metres, where it stands on or beside a
    /// runway whose wet pavement mirrors it (`LightKind::on_pavement`).
    ground: f32,
    /// That runway's centreline ends, relative to the anchor, and its half width, metres;
    /// a negative half width for a lamp with no runway to mirror it.
    strip_start: [f32; 3],
    strip_half: f32,
    strip_end: [f32; 3],
}

/// The colour `light` shows an eye at `eye` this frame, with flasher `lit` flashing: a PAPI unit
/// white or red by the eye's angle, a flasher dark until its turn and then boosted, and a one-way
/// lamp dimmed by how far the eye is off its beam.
pub fn shown_colour(light: &Light, eye: DVec3, lit: Option<u32>) -> [f32; 3] {
    shown_colour_over(geometry::geodetic_up(light.ecef), light, eye, lit)
}

/// [`shown_colour`], given the light's own up.
fn shown_colour_over(up: DVec3, light: &Light, eye: DVec3, lit: Option<u32>) -> [f32; 3] {
    let colour = match light.kind {
        LightKind::Papi(index) => papi_colour(light.ecef, eye, index),
        LightKind::Approach(flasher) if Some(flasher) == lit => light.colour.map(|c| c * FLASH_BOOST),
        LightKind::Approach(_) => [0.0; 3],
        LightKind::PapiUnit(setting) => papi_unit_colour(light.ecef, eye, setting),
        _ => light.colour,
    };
    let width = match light.kind {
        LightKind::Papi(_) | LightKind::PapiUnit(_) => PAPI_BEAM,
        // An edge or centreline light that shows each way its own colour is split as a threshold
        // bar's is.
        LightKind::Threshold | LightKind::End | LightKind::Edge | LightKind::Centreline => BAR_BEAM,
        _ => APPROACH_BEAM,
    };
    let share = light.aim.map_or(1.0, |aim| geometry::beam_over(up, aim, light.ecef, eye, width));
    colour.map(|c| c * share)
}

/// How bright a flashing lamp of this kind is `seconds` into the flash, as a multiple of a steady
/// one: a system's flashers one after another towards the threshold twice a second, and the pair
/// that marks a runway's end together, as often and as long as a MALSR's. 1 for a steady lamp.
pub fn flash(kind: LightKind, seconds: f64) -> f32 {
    let lit = match kind {
        LightKind::Flasher { index, of } => flashing_bar(seconds, of - 1) == index,
        LightKind::Identifier => (seconds / FLASH_PERIOD).rem_euclid(1.0) < 0.2,
        _ => return 1.0,
    };
    if lit { FLASH_BOOST } else { 0.0 }
}

/// The rotating beacon turns at 12 rpm, its white and green lenses half a turn apart, so each
/// colour flashes once every 5 s; each beam has a Gaussian width of 3 degrees in azimuth (5
/// degrees across at half its intensity), so a flash lasts about 0.07 s. Upwards it is brightest
/// a few degrees over the horizon. Estimates of the order of an L-801 beacon's. It runs from
/// sunset to sunrise: with the sun's centre this many degrees under the horizon.
const BEACON_RPM: f64 = 12.0;
const BEACON_BEAM: f64 = 3.0 * std::f64::consts::PI / 180.0;
const BEACON_SUNSET_DEG: f64 = -0.833;

/// The share of its peak intensity the beacon's white (`green` false) or green lens sends an eye
/// at `azimuth` from it (radians clockwise from north) and `elevation` over its horizontal,
/// `seconds` into its turning.
pub fn beacon_share(seconds: f64, azimuth: f64, elevation: f64, green: bool) -> f32 {
    let tau = std::f64::consts::TAU;
    // The turn starts with the white lens facing east and the green west, so an eye north or
    // south of it sees no flash for the first quarter of a turn.
    let start = 0.25 * tau + if green { 0.5 * tau } else { 0.0 };
    let facing = (seconds * BEACON_RPM / 60.0).rem_euclid(1.0) * tau + start;
    let off = (azimuth - facing + 0.5 * tau).rem_euclid(tau) - 0.5 * tau;
    let smooth = |a: f64, b: f64, x: f64| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let degrees = elevation.to_degrees();
    let upward = smooth(-15.0, 2.0, degrees) * (1.0 - 0.7 * smooth(10.0, 40.0, degrees));
    ((-(off / BEACON_BEAM).powi(2)).exp() * upward) as f32
}

/// The sequenced approach light bar lit `seconds` into the flash, of bars `0..=farthest` counted
/// out from the threshold: the farthest first, then each nearer one, once every `FLASH_PERIOD`.
pub fn flashing_bar(seconds: f64, farthest: u32) -> u32 {
    let phase = (seconds / FLASH_PERIOD).rem_euclid(1.0);
    farthest - (phase * f64::from(farthest + 1)).floor().min(f64::from(farthest)) as u32
}

/// The sprite profile's integral (airport.wgsl draws lamps with it), shared with the stars and the
/// streetlamps.
pub use vfs_render::SPRITE_PROFILE;

/// The quads along one lamp's wet reflection, each following the Earth's curve (airport.wgsl).
const REFLECTION_PIECES: u32 = 8;

/// The airport shader's pieces, with [`SPRITE_PROFILE`] (among the lamp pools' constants) and
/// [`REFLECTION_PIECES`] written in so the shader and the draw cannot differ, and the lamp pools
/// for the apron floodlights.
fn shader_sources() -> Vec<Source> {
    let constants =
        format!("const REFLECTION_PIECES: u32 = {REFLECTION_PIECES}u;\n") + &lamp_pool_constants();
    vec![
        VIEW_WGSL.into(),
        FOG_WGSL.into(),
        FORWARD_WGSL.into(),
        constants.into(),
        LAMP_POOLS_WGSL.into(),
        AIRPORT_WGSL.into(),
    ]
}

/// A light's sprite as the shader draws it, `distance` metres away with `per_pixel` radians to a
/// pixel: its width in pixels, 2 to 34, and the radiance at its centre per unit of colour, frame
/// units. Below 2 pixels across the lens is drawn as a 2-pixel sprite giving off the same
/// intensity; above 34 the sprite stops growing and keeps the lens's radiance.
pub fn sprite(size: f32, intensity_cd: f32, distance: f32, per_pixel: f32) -> (f32, f32) {
    let pixels = size / (distance.max(1.0) * per_pixel);
    let shown = pixels.clamp(2.0, 34.0);
    let half = (0.5 * shown * distance.max(1.0) * per_pixel).max(0.5 * size);
    (shown, intensity_cd / vfs_render::NITS_PER_UNIT / (SPRITE_PROFILE * half * half))
}

#[derive(Default)]
struct State {
    airport: Option<Airport>,
    /// The airport's taxiway paint and lights, worked out once when it is set.
    taxiways: Arc<TaxiwayPlan>,
    approach: Option<String>,
    surface: Option<Arc<dyn TerrainSampler>>,
    generation: u64,
    /// The box the mesh is laid within (`reach`), with the airport and its plan.
    reach: Option<[f64; 4]>,
    /// What `surface` holds within `reach` (`TerrainSampler::content_over`).
    ground: Option<u64>,
    /// Build each mesh on the pass's worker thread, as the window does, instead of on the render
    /// thread before the frame (docs/design/m8-airport-build.md).
    build_in_background: bool,
    /// The generation whose mesh the pass draws (or whose lack of one, cleared).
    shown: Option<u64>,
}

impl State {
    /// After the airport or its plan changes: the box the mesh is laid within, and what the
    /// surface holds there.
    fn refresh_reach(&mut self) {
        self.reach = self.airport.as_ref().and_then(|airport| reach(airport, &self.taxiways));
        self.ground = self.reach.zip(self.surface.as_ref()).and_then(|(reach, s)| s.content_over(reach));
    }

    /// What the mesh is built from, when there's an airport and a surface to lay it on.
    fn inputs(&self) -> Option<builder::Inputs> {
        let (airport, surface) = (self.airport.as_ref()?, self.surface.as_ref()?);
        Some(builder::Inputs {
            airport: airport.clone(),
            approach: self.approach.clone(),
            surface: Arc::clone(surface),
            taxiways: Arc::clone(&self.taxiways),
        })
    }
}

/// How far past its runways' ends and its plan's points the airport's mesh reaches: the
/// approach lights, 2,400 ft at most, with room.
const REACH: f64 = 1_500.0;

/// The box `[south, west, north, east]` (radians) the airport's mesh is laid within: its
/// runways' ends and its plan's points, `REACH` round them.
fn reach(airport: &Airport, taxiways: &TaxiwayPlan) -> Option<[f64; 4]> {
    let ends = airport.runways.iter().flat_map(|r| [(r.lat, r.lon), (r.end_lat, r.end_lon)]);
    let mut points = ends.chain(taxiways.points());
    let (lat, lon) = points.next()?;
    let [south, west, north, east] = points.fold([lat, lon, lat, lon], |[s, w, n, e], (lat, lon)| {
        [s.min(lat), w.min(lon), n.max(lat), e.max(lon)]
    });
    // Metres per radian at the box's poleward edge, where a degree of longitude is least.
    let [metres_lat, metres_lon] = vfs_world::airports::metres_per_radian(south.abs().max(north.abs()));
    let (dlat, dlon) = (REACH / metres_lat, REACH / metres_lon.max(1.0));
    Some([south - dlat, west - dlon, north + dlat, east + dlon])
}

/// Sets what the pass draws, from any thread.
#[derive(Clone, Default)]
pub struct AirportController(Arc<Mutex<State>>);

impl AirportController {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The airport and the runway being approached, by designator; `None` draws nothing.
    /// The taxiway plan is worked out again only when the airport changes, not the runway, and
    /// outside the lock.
    pub fn set_airport(&self, airport: Option<Airport>, approach: Option<String>) {
        let same = |state: &State| match (&state.airport, &airport) {
            (Some(current), Some(next)) => current.icao == next.icao,
            _ => false,
        };
        // Keep the matching plan alive if another setter switches airports before publication.
        let cached = {
            let state = self.lock();
            same(&state).then(|| Arc::clone(&state.taxiways))
        };
        let taxiways = cached.unwrap_or_else(|| {
            Arc::new(airport.as_ref().map_or_else(TaxiwayPlan::default, TaxiwayPlan::for_airport))
        });
        let mut state = self.lock();
        if !same(&state) {
            state.taxiways = taxiways;
        }
        state.airport = airport;
        state.approach = approach;
        state.refresh_reach();
        state.generation += 1;
    }

    /// Draws `plan` for the current airport in place of its bake's, when that airport is
    /// `icao`: a layout generated from the streamed tiles, installed after the airport was set.
    /// Kept while the airport stays the same; setting another airport plans from its bake again.
    pub fn set_taxiways(&self, icao: &str, plan: TaxiwayPlan) {
        let mut state = self.lock();
        if state.airport.as_ref().is_some_and(|a| a.icao == icao) {
            state.taxiways = Arc::new(plan);
            state.refresh_reach();
            state.generation += 1;
        }
    }

    /// Changes which runway of the current airport is approached, by designator, without
    /// rebuilding the taxiway plan or bumping the mesh generation when the runway is unchanged.
    pub fn set_approach(&self, approach: Option<String>) {
        let mut state = self.lock();
        if state.approach != approach {
            state.approach = approach;
            state.generation += 1;
        }
    }

    /// The runway designator currently being approached, if any.
    pub fn approach(&self) -> Option<String> {
        self.lock().approach.clone()
    }

    /// The physics surface the runways are laid on. A new one rebuilds the mesh, unless it holds
    /// what the last one did everywhere the mesh is laid (`TerrainSampler::content_over`): tiles
    /// streamed in elsewhere publish a new surface, and the mesh laid on the old one stands on it.
    pub fn set_surface(&self, surface: Arc<dyn TerrainSampler>) {
        let mut state = self.lock();
        if state.surface.as_ref().is_some_and(|current| Arc::ptr_eq(current, &surface)) {
            return;
        }
        let ground = state.reach.and_then(|reach| surface.content_over(reach));
        state.surface = Some(surface);
        if ground.is_none() || ground != state.ground {
            state.ground = ground;
            state.generation += 1;
        }
    }

    /// With `true`, the pass builds each mesh on its own worker thread and goes on drawing the
    /// last one until the new one is ready, so a frame never waits for a build: the window's
    /// way. Left `false`, as the headless tools and tests leave it, each mesh is built on the
    /// render thread before the frame that first needs it, so a shot depends on no thread's
    /// timing.
    pub fn set_build_in_background(&self, background: bool) {
        self.lock().build_in_background = background;
    }

    /// Whether the pass draws the current airport, approach, plan and surface: false from the
    /// moment one of them changes until the mesh built for it is uploaded.
    pub fn built(&self) -> bool {
        let state = self.lock();
        state.shown == Some(state.generation)
    }

    pub(crate) fn mark_shown(&self, generation: u64) {
        self.lock().shown = Some(generation);
    }

    pub(crate) fn build_in_background(&self) -> bool {
        self.lock().build_in_background
    }
}

struct Mesh {
    anchor: DVec3,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    lights: Vec<Light>,
    /// The ellipsoid's up at each light.
    light_ups: Vec<DVec3>,
    instances: wgpu::Buffer,
    /// The unpaved runways, where there are any.
    turf: Option<TurfMesh>,
    /// The apron floodlight masts, one instance each, and how many.
    floods: Option<(wgpu::Buffer, u32)>,
    /// The light they send up, onto a cloud layer's base.
    uplight: Arc<[Uplight]>,
    /// The ellipsoid's normal at the anchor.
    up: glam::Vec3,
}

pub struct AirportPass {
    controller: AirportController,
    rebuilds: builder::Rebuilds,
    mesh: Option<Mesh>,
    staged: Option<upload::StagedUpload>,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
    pipelines: Hot<Pipelines>,
    turf: TurfPipelines,
    scratch: Vec<LightInstance>,
    /// How many lamps this frame shows the eye anything.
    shown: u32,
    /// Seconds of frames drawn, for the approach lights' flash.
    clock: f64,
    /// Counts the meshes built, for the floodlights' light going up.
    built: u64,
}

impl AirportPass {
    pub fn new(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout) -> Self {
        let device = &gpu.device;
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("airport"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("airport"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("airport"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("airport"),
            bind_group_layouts: &[Some(view_layout), Some(&layout)],
            immediate_size: 0,
        });
        // The floodlights' light reads the G-buffer at group 2 too.
        let lamp_light = vfs_render::lamp_light_layout(device);
        let light_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("airport floodlight light"),
            bind_group_layouts: &[Some(view_layout), Some(&layout), Some(&lamp_light)],
            immediate_size: 0,
        });
        let turf = TurfPipelines::new(gpu, pipeline_layout.clone());
        let pipelines = Hot::new(gpu, "airport", shader_sources(), move |gpu, source| {
            pipelines(&gpu.device, &pipeline_layout, &light_layout, source)
        });
        Self {
            controller: AirportController::default(),
            rebuilds: builder::Rebuilds::default(),
            mesh: None,
            staged: None,
            uniform,
            group,
            pipelines,
            turf,
            scratch: Vec::new(),
            shown: 0,
            clock: 0.0,
            built: 0,
        }
    }

    pub fn controller(&self) -> AirportController {
        self.controller.clone()
    }

    /// A built mesh, uploaded immediately in place of the one drawn.
    fn upload(&mut self, gpu: &Gpu, built: Geometry) {
        self.mesh = upload::upload_immediate(gpu, built);
        if self.mesh.is_some() {
            self.built += 1;
        }
    }

    /// Applies one `builder::Step` and advances any in-flight staged upload by at most `budget`
    /// bytes.
    fn apply_step(&mut self, gpu: &Gpu, step: builder::Step, budget: usize) {
        match step {
            builder::Step::Keep => {
                if let Some(staged) = &self.staged
                    && self.rebuilds.requested() != Some(staged.generation())
                {
                    self.staged = None;
                }
            }
            builder::Step::Clear => {
                self.staged = None;
                self.mesh = None;
            }
            builder::Step::Upload { mesh, immediate: true, .. } => {
                self.staged = None;
                self.upload(gpu, *mesh);
            }
            builder::Step::Upload { generation, mesh, immediate: false } => {
                self.staged = Some(upload::StagedUpload::new(generation, *mesh));
            }
        }
        if let Some(mut staged) = self.staged.take() {
            let step_budget = if self.controller.build_in_background() { budget } else { usize::MAX };
            match staged.step(gpu, step_budget) {
                Some(done) => {
                    self.mesh = done.mesh;
                    if self.mesh.is_some() {
                        self.built += 1;
                    }
                    self.controller.mark_shown(done.generation);
                }
                None => self.staged = Some(staged),
            }
        }
    }
}

impl GeometryPass for AirportPass {
    fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipelines.refresh(gpu, reloads);
        self.turf.refresh(gpu, reloads);
    }

    fn prepare(&mut self, gpu: &Gpu, view: &FrameView) {
        let step = self.rebuilds.step(&self.controller);
        self.apply_step(gpu, step, upload::UPLOAD_CHUNK_BYTES);
        let Some(mesh) = &self.mesh else { return };
        let offset = (mesh.anchor - view.eye_ecef).as_vec3();
        let per_pixel = view.fov_y / view.viewport.1.max(1) as f32;
        gpu.queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::bytes_of(&Uniform {
                offset: offset.extend(per_pixel).to_array(),
                up: mesh.up.extend(0.0).to_array(),
            }),
        );
        // The flash runs from the farthest bar to the threshold, on the display's clock.
        if view.dt.is_finite() {
            self.clock += f64::from(view.dt.clamp(0.0, 1.0));
        }
        let bars = mesh
            .lights
            .iter()
            .filter_map(|l| if let LightKind::Approach(b) = l.kind { Some(b) } else { None })
            .max();
        let lit = bars.map(|farthest| flashing_bar(self.clock, farthest));
        self.scratch.clear();
        for (light, &lamp_up) in mesh.lights.iter().zip(&mesh.light_ups) {
            let colour = match light.kind {
                LightKind::Beacon(green) => {
                    // The eye's bearing and elevation from the beacon, in its local frame.
                    let at = vfs_core::geodesy::from_ecef(light.ecef.to_array());
                    let [north, east, down] =
                        vfs_core::geodesy::ned_basis(at.lat, at.lon).map(DVec3::from_array);
                    let up = -down;
                    let to_eye = (view.eye_ecef - light.ecef).normalize_or(up);
                    let azimuth = to_eye.dot(east).atan2(to_eye.dot(north));
                    let elevation = to_eye.dot(up).clamp(-1.0, 1.0).asin();
                    let sun = view.sun_ecef.as_dvec3().normalize_or(up).dot(up);
                    let share = if sun < BEACON_SUNSET_DEG.to_radians().sin() {
                        beacon_share(self.clock, azimuth, elevation, green)
                    } else {
                        0.0
                    };
                    light.colour.map(|c| c * share)
                }
                kind => {
                    let flash = flash(kind, self.clock);
                    if flash == 0.0 {
                        continue;
                    }
                    shown_colour_over(lamp_up, light, view.eye_ecef, lit).map(|c| c * flash)
                }
            };
            // A lamp that shows this eye nothing isn't drawn.
            if colour == [0.0; 3] {
                continue;
            }
            let strip = light.strip.filter(|_| light.kind.on_pavement().is_some());
            self.scratch.push(LightInstance {
                centre: (light.ecef - mesh.anchor).as_vec3().to_array(),
                size: light.size,
                colour,
                intensity: light.intensity_cd / vfs_render::NITS_PER_UNIT,
                ground: light.kind.on_pavement().unwrap_or(0.0) as f32,
                strip_start: strip.map_or([0.0; 3], |s| (s.start - mesh.anchor).as_vec3().to_array()),
                strip_half: strip.map_or(-1.0, |s| s.half_width as f32),
                strip_end: strip.map_or([0.0; 3], |s| (s.end - mesh.anchor).as_vec3().to_array()),
            });
        }
        self.shown = self.scratch.len() as u32;
        gpu.queue.write_buffer(&mesh.instances, 0, bytemuck::cast_slice(&self.scratch));
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(mesh) = &self.mesh else { return };
        pass.set_bind_group(1, &self.group, &[]);
        // First, so pavement that crosses a grass runway covers it.
        if let Some(turf) = &mesh.turf {
            self.turf.draw(pass, turf);
        }
        pass.set_pipeline(&self.pipelines.surface);
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
    }

    fn uplight(&self) -> Option<(u64, Arc<[Uplight]>)> {
        self.mesh.as_ref().map(|mesh| (self.built, Arc::clone(&mesh.uplight)))
    }

    fn draw_lamp_light(&self, pass: &mut wgpu::RenderPass<'_>) {
        // The floodlights' light on the aprons and whatever stands on them.
        let Some(mesh) = &self.mesh else { return };
        let Some((floods, count)) = &mesh.floods else { return };
        pass.set_pipeline(&self.pipelines.flood_light);
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_vertex_buffer(0, floods.slice(..));
        pass.draw(0..6, 0..*count);
    }

    fn draw_transparent(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(mesh) = &self.mesh else { return };
        pass.set_bind_group(1, &self.group, &[]);
        // The floodlights' heads; their light is drawn in the lamp light pass.
        if let Some((floods, count)) = &mesh.floods {
            pass.set_pipeline(&self.pipelines.floods);
            pass.set_vertex_buffer(0, floods.slice(..));
            pass.draw(0..6, 0..*count);
        }
        if self.shown == 0 {
            return;
        }
        pass.set_pipeline(&self.pipelines.light);
        pass.set_vertex_buffer(0, mesh.instances.slice(..));
        pass.draw(0..6, 0..self.shown);
        // Their reflections in wet pavement, in REFLECTION_PIECES quads each; a dry frame's
        // vertices make no fragments.
        pass.set_pipeline(&self.pipelines.reflection);
        pass.draw(0..6 * REFLECTION_PIECES, 0..self.shown);
    }
}

struct Pipelines {
    surface: wgpu::RenderPipeline,
    light: wgpu::RenderPipeline,
    reflection: wgpu::RenderPipeline,
    flood_light: wgpu::RenderPipeline,
    floods: wgpu::RenderPipeline,
}

/// The ellipsoid's normal at `point`.
fn zenith(point: DVec3) -> glam::Vec3 {
    let g = vfs_core::geodesy::from_ecef(point.to_array());
    DVec3::new(g.lat.cos() * g.lon.cos(), g.lat.cos() * g.lon.sin(), g.lat.sin()).as_vec3()
}

/// The floodlight masts as an instance buffer, their feet relative to `anchor`; none without.
/// The floodlights on `masts`, their feet relative to `anchor`.
fn flood_lamps(anchor: DVec3, masts: &[FloodMast]) -> Vec<PoolLamp> {
    masts
        .iter()
        .map(|m| {
            PoolLamp::new(
                (m.foot - anchor).as_vec3().to_array(),
                m.height as f32,
                FLOOD_COLOUR,
                m.lumens,
                FLOOD_ON_DEG,
                FLOOD_LENS_M,
            )
        })
        .collect()
}

fn flood_buffer(gpu: &Gpu, lamps: &[PoolLamp]) -> Option<(wgpu::Buffer, u32)> {
    if lamps.is_empty() {
        return None;
    }
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("airport floodlights"),
        size: std::mem::size_of_val(lamps) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(lamps));
    Some((buffer, lamps.len() as u32))
}

fn pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    light_layout: &wgpu::PipelineLayout,
    source: &str,
) -> Pipelines {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("airport"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let surface = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("airport surface"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_surface"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<geometry::Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3, 1 => Float32, 2 => Float32x3, 3 => Float32, 4 => Float32
                ],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_surface"),
            compilation_options: Default::default(),
            targets: &gbuffer_targets(),
        }),
        primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
        // Break depth-precision ties with the terrain drape. A slope-scaled offset at a
        // grazing angle would put the pavement in front of its own inset lights.
        depth_stencil: Some(wgpu::DepthStencilState {
            bias: wgpu::DepthBiasState { constant: 8, slope_scale: 0.0, clamp: 0.0 },
            ..depth_state()
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    // Lamps and their reflections: additive, over the lit frame, behind nearer surfaces.
    let lamps = |label, vertex, fragment| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<LightInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32, 2 => Float32x3, 3 => Float32, 4 => Float32,
                        5 => Float32x3, 6 => Float32, 7 => Float32x3
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(transparent_target())],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(transparent_depth_state()),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    };
    let light = lamps("airport lights", "vs_light", "fs_light");
    let reflection = lamps("airport light reflections", "vs_reflection", "fs_reflection");
    let [flood_light, floods] =
        lamp_pipelines(device, layout, light_layout, &module, "vs_flood_light", "vs_flood");
    Pipelines { surface, light, reflection, flood_light, floods }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shader hot reload looks for the shader where it was embedded from.
    #[test]
    fn hot_reload_finds_the_shader_it_was_built_from() {
        assert_eq!(std::fs::read_to_string(AIRPORT_WGSL.path).unwrap(), AIRPORT_WGSL.text);
    }

    /// The beacon flashes white towards an eye once every 5 s and green half that later, each
    /// flash a fraction of a second; dimmer far below its horizontal.
    #[test]
    fn the_beacon_flashes_white_then_green_every_five_seconds() {
        let south = std::f64::consts::PI;
        // White starts facing east and faces south a quarter of a turn later: 1.25 s at 12 rpm.
        let at = |t: f64, green: bool| beacon_share(t, south, 3f64.to_radians(), green);
        assert!(at(1.25, false) > 0.95, "{}", at(1.25, false));
        assert!(at(1.25, true) < 1e-6);
        assert!(at(3.75, true) > 0.95, "{}", at(3.75, true));
        assert!(at(6.25, false) > 0.95, "a turn later");
        // Nothing towards an eye due north for the first second.
        assert!((0..60).all(|i| beacon_share(f64::from(i) / 60.0, 0.0, 0.05, false) < 1e-6
            && beacon_share(f64::from(i) / 60.0, 0.0, 0.05, true) < 1e-6));
        // The flash: half the peak or more within 0.03 s either side (2.2 degrees of turn),
        // nothing a quarter of a second off.
        assert!(at(1.25 + 0.03, false) > 0.5 && at(1.25 + 0.25, false) < 1e-3);
        // Much less for an eye well below it, as on the ground close by.
        assert!(beacon_share(1.25, south, -20f64.to_radians(), false) < 0.01);
        assert!(beacon_share(1.25, south, 30f64.to_radians(), false) < at(1.25, false));
    }

    /// The flash runs from the farthest flasher to the threshold twice a second, at any frame
    /// rate.
    #[test]
    fn the_approach_flash_keeps_time_at_any_frame_rate() {
        assert_eq!(flashing_bar(0.0, 4), 4);
        assert_eq!(flashing_bar(0.25, 4), 2);
        assert_eq!(flashing_bar(0.49, 4), 0);
        assert_eq!(flashing_bar(0.5, 4), 4);
        // 0.65 s of frames at 30 and at 144 frames a second light the same flasher.
        let clock = |fps: f64| (0..(0.65 * fps).round() as u32).map(|_| 1.0 / fps).sum::<f64>();
        assert_eq!(flashing_bar(clock(30.0), 4), flashing_bar(clock(144.0), 4));
        assert_eq!(flashing_bar(clock(30.0), 4), 3);
    }

    /// Level ground everywhere.
    #[derive(Debug)]
    struct Flat;

    impl TerrainSampler for Flat {
        fn sample(&self, _lat: f64, _lon: f64) -> vfs_core::types::TerrainSample {
            vfs_core::types::TerrainSample {
                height_ellipsoid: 10.0,
                height_msl: 10.0,
                normal: [0.0, 0.0, 1.0],
                friction: 0.42,
                surface: vfs_core::types::TerrainSurface::Grass,
                quality: vfs_core::types::TerrainQuality::Dem,
                tile_key: String::new(),
                patch_hash: String::new(),
            }
        }
        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }
        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            true
        }
    }

    /// Picking another runway at the same airport keeps its taxiway plan; another airport gets a
    /// new one, and no airport an empty one.
    #[test]
    fn the_taxiway_plan_is_kept_until_the_airport_changes() {
        let controller = AirportController::default();
        let kjac = vfs_world::airports::find_airport("KJAC").unwrap();
        let plan = || Arc::clone(&controller.lock().taxiways);
        controller.set_airport(Some(kjac.clone()), Some("19".into()));
        let first = plan();
        assert!(!first.is_empty());
        controller.set_airport(Some(kjac.clone()), Some("01".into()));
        assert!(Arc::ptr_eq(&first, &plan()), "the same airport worked its plan out again");
        controller.set_airport(Some(vfs_world::airports::find_airport("KBOS").unwrap()), None);
        assert!(!Arc::ptr_eq(&first, &plan()) && plan().is_empty());
        controller.set_airport(Some(kjac), Some("19".into()));
        assert!(!plan().is_empty());
        controller.set_airport(None, None);
        assert!(plan().is_empty());
    }

    /// A generated layout's plan replaces the current airport's, and only that airport's; it's
    /// kept while the airport stays the same, a restart there included, and another airport plans
    /// from its own bake again.
    #[test]
    fn a_generated_plan_is_drawn_at_its_airport_until_the_airport_changes() {
        let controller = AirportController::default();
        let kjac = vfs_world::airports::find_airport("KJAC").unwrap();
        let kbos = vfs_world::airports::find_airport("KBOS").unwrap();
        let generated = || {
            let layout = vfs_world::pavement::PavementLayout::for_airport(&kjac).unwrap().unwrap();
            TaxiwayPlan::generated(&kjac, &layout, false)
        };
        let plan = || Arc::clone(&controller.lock().taxiways);
        let generation = || controller.lock().generation;
        controller.set_airport(Some(kbos.clone()), Some("04R".into()));
        assert!(plan().is_empty(), "KBOS has no bake");
        let before = generation();
        controller.set_taxiways("KJFK", generated());
        assert!(plan().is_empty() && generation() == before, "another airport's plan is ignored");
        controller.set_taxiways("KBOS", generated());
        let installed = plan();
        assert!(!installed.is_empty() && generation() == before + 1);
        controller.set_airport(Some(kbos), Some("22L".into()));
        assert!(Arc::ptr_eq(&installed, &plan()), "kept through a restart at the same airport");
        controller.set_airport(Some(kjac), Some("19".into()));
        assert!(!Arc::ptr_eq(&installed, &plan()), "KJAC plans from its bake");
    }

    /// Ground 1,950 m up that holds `content` under any box, and the boxes it was asked about.
    #[derive(Debug)]
    struct Held {
        content: Option<u64>,
        asked: Mutex<Vec<[f64; 4]>>,
    }

    impl TerrainSampler for Held {
        fn sample(&self, _lat: f64, _lon: f64) -> vfs_core::types::TerrainSample {
            vfs_core::types::TerrainSample {
                height_ellipsoid: 1_950.0,
                height_msl: 1_950.0,
                normal: [0.0, 0.0, 1.0],
                friction: 0.42,
                surface: vfs_core::types::TerrainSurface::Grass,
                quality: vfs_core::types::TerrainQuality::Dem,
                tile_key: String::new(),
                patch_hash: String::new(),
            }
        }
        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }
        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            true
        }
        fn content_over(&self, bounds: [f64; 4]) -> Option<u64> {
            self.asked.lock().unwrap().push(bounds);
            self.content
        }
    }

    /// A new surface rebuilds the mesh only when it holds something new where the mesh is laid:
    /// a box round every runway end and plan point, with a kilometre of approach lights.
    #[test]
    fn a_surface_holding_the_same_under_the_airport_keeps_the_mesh() {
        let controller = AirportController::default();
        let kjac = vfs_world::airports::find_airport("KJAC").unwrap();
        let generation = || controller.lock().generation;
        let held = |content| Arc::new(Held { content, asked: Mutex::default() });
        controller.set_airport(Some(kjac.clone()), Some("19".into()));
        let before = generation();
        let first = held(Some(1));
        controller.set_surface(first.clone());
        assert_eq!(generation(), before + 1, "the first surface");
        let [south, west, north, east] = first.asked.lock().unwrap()[0];
        let plan = Arc::clone(&controller.lock().taxiways);
        let [metres_lat, metres_lon] = vfs_world::airports::metres_per_radian(kjac.lat);
        let (dlat, dlon) = (1_000.0 / metres_lat, 1_000.0 / metres_lon);
        let ends = kjac.runways.iter().flat_map(|r| [(r.lat, r.lon), (r.end_lat, r.end_lon)]);
        let mut points = 0;
        for (lat, lon) in ends.chain(plan.points()) {
            assert!(lat - dlat > south && lat + dlat < north && lon - dlon > west && lon + dlon < east);
            points += 1;
        }
        assert!(points > 1_000, "{points} points");
        controller.set_surface(held(Some(1)));
        assert_eq!(generation(), before + 1, "tiles elsewhere: the same ground");
        controller.set_surface(held(Some(2)));
        assert_eq!(generation(), before + 2, "new ground under the airport");
        controller.set_surface(held(None));
        controller.set_surface(held(None));
        assert_eq!(generation(), before + 4, "a sampler that promises nothing");
        let third = held(Some(3));
        controller.set_surface(third.clone());
        controller.set_surface(third.clone());
        assert_eq!(generation(), before + 5, "the same surface again");
        // A new plan asks what the surface holds in its own box, and is laid once.
        controller.set_taxiways("KJAC", TaxiwayPlan::default());
        assert_eq!(generation(), before + 6);
        assert_eq!(third.asked.lock().unwrap().len(), 2, "asked again for the new box");
        controller.set_surface(held(Some(3)));
        assert_eq!(generation(), before + 6, "the same ground after the new plan");
    }

    /// Changing only the approached runway leaves the taxiway plan intact and bumps the mesh
    /// generation only when the designator actually changes.
    #[test]
    fn set_approach_rebuilds_only_when_the_runway_changes_and_keeps_the_taxiways() {
        let controller = AirportController::default();
        let kjac = vfs_world::airports::find_airport("KJAC").unwrap();
        controller.set_airport(Some(kjac), Some("19".into()));
        let first_plan = Arc::clone(&controller.lock().taxiways);
        let gen0 = controller.lock().generation;
        assert_eq!(controller.approach().as_deref(), Some("19"));

        // Re-setting the active runway is a no-op.
        controller.set_approach(Some("19".into()));
        assert_eq!(controller.lock().generation, gen0);
        assert!(Arc::ptr_eq(&first_plan, &controller.lock().taxiways));

        // Switching to the reciprocal runway bumps generation once and keeps the taxiway plan.
        controller.set_approach(Some("01".into()));
        assert_eq!(controller.approach().as_deref(), Some("01"));
        assert_eq!(controller.lock().generation, gen0 + 1);
        assert!(Arc::ptr_eq(&first_plan, &controller.lock().taxiways));

        // Clearing the approach bumps generation once; clearing again is a no-op.
        controller.set_approach(None);
        assert_eq!(controller.approach(), None);
        assert_eq!(controller.lock().generation, gen0 + 2);
        controller.set_approach(None);
        assert_eq!(controller.lock().generation, gen0 + 2);
    }

    /// A flasher is dark until its turn, then brighter than a steady lamp; both go dark off their
    /// beam.
    #[test]
    fn a_flasher_shows_only_on_its_turn_and_inside_its_beam() {
        let airport = vfs_world::airports::find_airport("KBOS").unwrap();
        let built = Geometry::build(&airport, Some("04R"), &Flat);
        let flasher = built.lights.iter().find(|l| l.kind == LightKind::Approach(2)).unwrap();
        let steady = built.lights.iter().find(|l| l.kind == LightKind::ApproachSteady).unwrap();
        // On the approach: 2 km out along the aim, 100 m up.
        let aim = flasher.aim.unwrap();
        let up = flasher.ecef.normalize();
        let on_final = flasher.ecef + aim * 2_000.0 + up * 100.0;
        assert_eq!(shown_colour(flasher, on_final, Some(1)), [0.0; 3]);
        assert_eq!(shown_colour(flasher, on_final, None), [0.0; 3]);
        let flashing = shown_colour(flasher, on_final, Some(2));
        assert!(flashing[1] > shown_colour(steady, on_final, Some(2))[1] * 2.0, "{flashing:?}");
        // From the far side of the runway, looking back up the approach, both are dark.
        let behind = flasher.ecef - aim * 3_000.0 + up * 2.0;
        assert_eq!(shown_colour(flasher, behind, Some(2)), [0.0; 3]);
        assert_eq!(shown_colour(steady, behind, Some(2)), [0.0; 3]);
    }

    /// The shader is given the profile constant the Rust side uses, and has no copy of its own.
    #[test]
    fn the_shader_takes_its_sprite_profile_from_rust() {
        let source = vfs_render::embedded(&shader_sources());
        assert_eq!(source.matches("const SPRITE_PROFILE").count(), 1);
        assert!(source.contains(&format!("const SPRITE_PROFILE: f32 = {SPRITE_PROFILE:?};")));
    }

    /// Whatever the distance, a sprite gives off its lamp's intensity: its centre radiance times
    /// the profile's integral and its half-width squared is the intensity, in frame units. Only a
    /// lens wider than 34 pixels, drawn at 34, keeps its own radiance and gives off less.
    #[test]
    fn a_light_gives_off_its_intensity_at_every_distance_down_to_the_sprite_floor() {
        let per_pixel = 60f32.to_radians() / 900.0;
        let (size, intensity) = geometry::APPROACH_LAMP;
        let lens = intensity / vfs_render::NITS_PER_UNIT / (SPRITE_PROFILE * 0.25 * size * size);
        for distance in [20.0, 200.0, 2_000.0, 5_500.0, 20_000.0] {
            let (shown, peak) = sprite(size, intensity, distance, per_pixel);
            let half = 0.5 * shown * distance * per_pixel;
            let given = peak * SPRITE_PROFILE * half * half;
            let expected = intensity / vfs_render::NITS_PER_UNIT;
            assert!((given - expected).abs() < 1e-4 * expected, "{distance} m: {given} of {expected}");
            assert!(peak <= lens * 1.0001, "{distance} m: brighter than the lens itself");
        }
        // From 5.5 km, three miles out, an approach light is a 2-pixel point at a small fraction of
        // its lens's radiance, not a 2.2 m disc.
        let (shown, peak) = sprite(size, intensity, 5_500.0, per_pixel);
        assert_eq!(shown, 2.0);
        assert!(peak < 0.05 * lens, "{peak} of {lens}");
        // Close enough to be wider than 34 pixels, it keeps the lens's own radiance.
        let (shown, peak) = sprite(size, intensity, 1.5, per_pixel);
        assert_eq!(shown, 34.0);
        assert!((peak - lens).abs() < 1e-6 * lens);
    }

    fn kjac_fixture() -> (vfs_world::airports::Airport, Arc<dyn TerrainSampler>, Geometry) {
        let airport = vfs_world::airports::find_airport("KJAC").unwrap();
        let surface: Arc<dyn TerrainSampler> = Arc::new(Flat);
        let plan = TaxiwayPlan::for_airport(&airport);
        let geom = Geometry::build_with(&airport, Some("19"), surface.as_ref(), &plan);
        (airport, surface, geom)
    }

    fn kjac_view(airport: &vfs_world::airports::Airport) -> vfs_render::FrameInputs {
        let r = airport.runways.iter().find(|r| r.id == "19").unwrap();
        let [_, _, down] = vfs_core::geodesy::ned_basis(r.lat, r.lon).map(DVec3::from_array);
        let threshold = DVec3::from(vfs_core::geodesy::to_ecef(r.lat, r.lon, 10.0));
        let along =
            (DVec3::from(vfs_core::geodesy::to_ecef(r.end_lat, r.end_lon, 10.0)) - threshold).normalize();
        let eye = threshold - along * 2_000.0 - down * 2_000.0 * 3f64.to_radians().tan();
        let forward = (threshold + along * (0.5 * r.length) - eye).normalize();
        let up = (-down - forward * forward.dot(-down)).normalize();
        vfs_render::FrameInputs {
            eye_ecef: eye,
            forward: forward.as_vec3(),
            up: up.as_vec3(),
            fov_y: 30f32.to_radians(),
            sun: (down * 0.5 + along).normalize().as_vec3(),
            exposure: vfs_render::Exposure::Manual(0.18 * 8192.0),
            dt: 1.0 / 60.0,
        }
    }

    /// Gates RU2 & RU3: staging leaves the previous mesh drawn, keeps `built()` false and
    /// `self.built` unchanged until the final chunk lands; `Clear`, superseding `Upload`, and
    /// empty background meshes behave cleanly.
    #[test]
    fn ru2_ru3_staged_upload_lifecycle_and_cancellation() {
        let Some(mut capture) = vfs_render::Capture::for_test(64, 64) else { return };
        let (gpu, renderer) = capture.parts();
        let mut pass = AirportPass::new(gpu, renderer.view_layout());
        let controller = pass.controller();
        let (airport, surface, geom) = kjac_fixture();
        let build = || {
            let plan = TaxiwayPlan::for_airport(&airport);
            Geometry::build_with(&airport, Some("19"), surface.as_ref(), &plan)
        };
        controller.set_build_in_background(true);
        controller.set_surface(surface.clone());
        controller.set_airport(Some(airport.clone()), Some("19".into()));

        // Seed an initial mesh immediately so we can confirm staging keeps it drawn.
        let initial_gen = controller.lock().generation;
        pass.apply_step(
            gpu,
            builder::Step::Upload { generation: initial_gen, mesh: Box::new(geom), immediate: true },
            16 * 1024,
        );
        controller.mark_shown(initial_gen);
        assert!(pass.mesh.is_some() && pass.built == 1 && controller.built());
        let first_anchor = pass.mesh.as_ref().unwrap().anchor;

        // Start a staged upload for generation + 1 with a tiny budget (many chunks).
        let next_gen = initial_gen + 1;
        controller.lock().generation = next_gen;
        let mut shifted = build();
        shifted.anchor += DVec3::new(1.0, 0.0, 0.0);
        pass.apply_step(
            gpu,
            builder::Step::Upload { generation: next_gen, mesh: Box::new(shifted), immediate: false },
            16 * 1024,
        );
        assert!(pass.staged.is_some(), "expected multi-step upload");
        assert!(!controller.built(), "RU2: built() became true before final chunk");
        assert_eq!(pass.built, 1, "RU2: built counter incremented early");
        assert_eq!(pass.mesh.as_ref().unwrap().anchor, first_anchor, "RU2: previous mesh replaced early");

        // Because rebuilds.requested() hasn't been driven, test cancellation directly first:
        pass.apply_step(gpu, builder::Step::Keep, 16 * 1024);
        assert!(pass.staged.is_none(), "RU3: stale staged upload should drop when requested != gen");
        assert_eq!(pass.mesh.as_ref().unwrap().anchor, first_anchor);

        // Now drive with a matching rebuilds.requested() through completion.
        let _ = pass.rebuilds.step(&controller);
        controller.set_build_in_background(true);
        let gen2 = controller.lock().generation;
        let started = std::time::Instant::now();
        let step = loop {
            match pass.rebuilds.step(&controller) {
                builder::Step::Upload { generation, mesh, immediate: false } if generation == gen2 => {
                    break builder::Step::Upload { generation, mesh, immediate: false };
                }
                builder::Step::Keep => {
                    assert!(started.elapsed() < std::time::Duration::from_secs(30));
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                _ => panic!("unexpected step"),
            }
        };
        let mut steps = 1usize;
        pass.apply_step(gpu, step, 16 * 1024);
        while pass.staged.is_some() {
            assert!(!controller.built(), "RU2: marked shown mid-upload");
            assert_eq!(pass.built, 1, "RU2: built incremented mid-upload");
            assert!(pass.mesh.is_some(), "RU2: previous mesh lost mid-upload");
            pass.apply_step(gpu, builder::Step::Keep, 16 * 1024);
            steps += 1;
        }
        assert!(steps > 1, "expected multiple upload frames, got {steps}");
        assert!(controller.built() && pass.built == 2 && pass.mesh.is_some());

        // Superseding Upload drops the older staged upload without incrementing `built`.
        let gen3 = gen2 + 1;
        pass.apply_step(
            gpu,
            builder::Step::Upload { generation: gen2, mesh: Box::new(build()), immediate: false },
            16 * 1024,
        );
        assert!(pass.staged.is_some());
        pass.apply_step(
            gpu,
            builder::Step::Upload { generation: gen3, mesh: Box::new(build()), immediate: false },
            16 * 1024,
        );
        assert_eq!(pass.staged.as_ref().unwrap().generation(), gen3);
        assert_eq!(pass.built, 2);

        // Clear drops staged and clears mesh.
        pass.apply_step(gpu, builder::Step::Clear, 16 * 1024);
        assert!(pass.staged.is_none() && pass.mesh.is_none());

        // Empty background mesh clears mesh and marks shown.
        let empty = Geometry {
            anchor: DVec3::ZERO,
            vertices: Vec::new(),
            indices: Vec::new(),
            lights: Vec::new(),
            floods: Vec::new(),
            turf: Default::default(),
        };
        let gen4 = gen3 + 1;
        controller.lock().generation = gen4;
        pass.apply_step(
            gpu,
            builder::Step::Upload { generation: gen4, mesh: Box::new(empty), immediate: false },
            16 * 1024,
        );
        assert!(pass.staged.is_none() && pass.mesh.is_none() && controller.built());
    }

    /// Gates RU4 & RU5: rendering KJAC with synchronous immediate upload (1 frame) vs multi-frame
    /// background staged upload produces bit-identical pixels.
    #[test]
    fn ru4_ru5_staged_upload_matches_immediate_pixels() {
        let Some(mut sync_cap) = vfs_render::Capture::for_test(320, 240) else { return };
        let Some(mut bg_cap) = vfs_render::Capture::for_test(320, 240) else { return };
        let airport = vfs_world::airports::find_airport("KJAC").unwrap();
        let still = vfs_render::FrameInputs { dt: 0.0, ..kjac_view(&airport) };

        // Synchronous upload (RU5): completes inside a single frame().
        let mut sync_ctrl = None;
        sync_cap.add_pass_with(|gpu, layout| {
            let pass = AirportPass::new(gpu, layout);
            sync_ctrl = Some(pass.controller());
            Box::new(pass)
        });
        let sync_ctrl = sync_ctrl.unwrap();
        sync_ctrl.set_surface(Arc::new(Flat));
        sync_ctrl.set_airport(Some(airport.clone()), Some("19".into()));
        let sync_pixels = sync_cap.frame(&still).unwrap();
        assert!(sync_ctrl.built(), "RU5: sync upload did not complete in one frame");

        // Background staged upload (RU4): stays hidden until complete, then matches bit-for-bit.
        let mut bg_ctrl = None;
        bg_cap.add_pass_with(|gpu, layout| {
            let pass = AirportPass::new(gpu, layout);
            bg_ctrl = Some(pass.controller());
            Box::new(pass)
        });
        let bg_ctrl = bg_ctrl.unwrap();
        bg_ctrl.set_build_in_background(true);
        bg_ctrl.set_surface(Arc::new(Flat));
        bg_ctrl.set_airport(Some(airport), Some("19".into()));
        let started = std::time::Instant::now();
        let mut bg_pixels = Vec::new();
        while !bg_ctrl.built() {
            assert!(started.elapsed() < std::time::Duration::from_secs(30), "mesh never finished");
            bg_pixels = bg_cap.frame(&still).unwrap();
        }
        assert_eq!(sync_pixels, bg_pixels, "RU4: staged pixels differ from immediate pixels");
    }
}
