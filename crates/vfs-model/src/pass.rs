//! GPU uploader and [`vfs_render::GeometryPass`] implementation for articulated glTF 2.0 aircraft models.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec3};
use vfs_render::{
    FOG_WGSL, FORWARD_WGSL, FrameView, GeometryPass, Gpu, Hot, NITS_PER_UNIT, Reloads, SHADOW_FORMAT,
    SNOW_MAP_WGSL, Shader, VIEW_WGSL, depth_state, forward_layout, gbuffer_targets, transparent_depth_state,
    transparent_target,
};

use crate::glb::{AlphaMode, DecodedImage, GlbAsset, ModelError, ModelMaterial, ModelVertex};
use crate::joints::{BodyTransform, JointName, JointValues};

const MODEL_WGSL: Shader = vfs_render::shader!("shaders/model.wgsl");

/// Lifecycle state of a runtime aircraft `.glb` load triggered via [`ModelController::load`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ModelStatus {
    #[default]
    Idle,
    Loading(PathBuf),
    Ready {
        name: String,
        triangles: usize,
        missing_joints: Vec<JointName>,
    },
    Failed(String),
}

/// Thread-safe handle for updating an [`AircraftModelPass`]'s pose, 16 [`JointName`] values,
/// and runtime `.glb` model from outside the render pass.
#[derive(Debug, Clone)]
pub struct ModelController {
    inner: Arc<(Mutex<ModelState>, Condvar)>,
}

impl Default for ModelController {
    fn default() -> Self {
        Self::new(BodyTransform::default(), JointValues::default())
    }
}

#[cfg(test)]
#[derive(Clone)]
struct RetirementHook(Arc<dyn Fn() + Send + Sync>);

#[cfg(test)]
impl std::fmt::Debug for RetirementHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RetirementHook(..)")
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PanelBinding {
    pub atlas: wgpu::TextureView,
    pub rects: BTreeMap<String, [f32; 4]>,
}

/// What of a model is drawn. Hidden parts still follow the pose, so their motion vectors are right
/// when they reappear.
#[derive(Clone, Debug, PartialEq)]
pub struct Visibility {
    /// Whether anything is drawn.
    pub drawn: bool,
    /// Whether alpha-blended materials (glass) are drawn. The G-buffer has no transparency, so glass
    /// there is an opaque tinted surface: right from outside, but it hides whatever is behind it.
    pub glass: bool,
    /// Nodes whose names start with one of these are hidden, with everything below them.
    pub hidden_prefixes: Vec<String>,
}

impl Default for Visibility {
    fn default() -> Self {
        Self { drawn: true, glass: true, hidden_prefixes: Vec::new() }
    }
}

/// Which of `draws`, each a node and its material, `visibility` shows.
pub(crate) fn shown_draws(
    asset: &GlbAsset,
    draws: impl IntoIterator<Item = (usize, usize)>,
    visibility: &Visibility,
) -> Vec<bool> {
    let hidden = |mut node: Option<usize>| {
        while let Some(index) = node {
            let Some(n) = asset.nodes.get(index) else { return false };
            if visibility.hidden_prefixes.iter().any(|prefix| n.name.starts_with(prefix.as_str())) {
                return true;
            }
            node = n.parent;
        }
        false
    };
    draws
        .into_iter()
        .map(|(node, material)| {
            let glass = asset.materials.get(material).is_some_and(|m| m.alpha_mode == AlphaMode::Blend);
            !(glass && !visibility.glass) && !hidden(Some(node))
        })
        .collect()
}

/// Light the model gives off: its lamps, by node name, and its live panel faces.
#[derive(Debug, Clone, PartialEq)]
pub struct Emission {
    /// Luminance, cd/m², per unit glTF emissive factor, by node or mesh name prefix. The longest
    /// matching prefix wins; `light_strobe` covers `light_strobe_tail` and `light_strobe_left`.
    pub lamps: BTreeMap<String, f32>,
    /// The same for emissive materials no prefix matches.
    pub other_lamps: f32,
    /// Luminance, cd/m², of white on each live panel face, by face name as in
    /// [`ModelController::set_panel`]. Dark parts of a face emit far less: emission follows the
    /// square of the face's linear colour, so legends and lit lamps glow and the dial stays black.
    pub faces: BTreeMap<String, f32>,
}

/// How bright an authored glTF emissive factor of 1 is when nothing says otherwise.
pub const AUTHORED_LAMP_NITS: f32 = 1_000.0;

impl Default for Emission {
    /// Lamps glow as authored; panel faces don't.
    fn default() -> Self {
        Self { lamps: BTreeMap::new(), other_lamps: AUTHORED_LAMP_NITS, faces: BTreeMap::new() }
    }
}

impl Emission {
    /// Nothing glows.
    pub fn dark() -> Self {
        Self { lamps: BTreeMap::new(), other_lamps: 0.0, faces: BTreeMap::new() }
    }

    fn sanitized(mut self) -> Self {
        let clean = |v: &mut f32| *v = if v.is_finite() { v.max(0.0) } else { 0.0 };
        self.lamps.values_mut().for_each(clean);
        self.faces.values_mut().for_each(clean);
        clean(&mut self.other_lamps);
        self
    }

    /// The draw uniform's emission for one draw, in the frame's linear units.
    fn of(&self, node_name: &str, mesh_name: &str, material_name: &str) -> [f32; 4] {
        let lamp = self
            .lamps
            .iter()
            .filter(|(prefix, _)| {
                node_name.starts_with(prefix.as_str()) || mesh_name.starts_with(prefix.as_str())
            })
            .max_by_key(|(prefix, _)| prefix.len())
            .map_or(self.other_lamps, |(_, nits)| *nits);
        let face = lookup_panel_rect(&self.faces, node_name, mesh_name, material_name).unwrap_or(0.0);
        [lamp / NITS_PER_UNIT, face / NITS_PER_UNIT, 0.0, 0.0]
    }
}

/// Airflow and opt-in state for rain beads and streaks on an exterior canopy's glass.
///
/// Off by default so cockpit instrument lenses, visors, and airport kit buildings stay dry.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindshieldRain {
    /// Whether this model's glass panes collect and streak rain when the renderer's rain > 0.
    pub enabled: bool,
    /// When true (from inside the cockpit), dry areas of the glass emit nothing (`discard`) but
    /// the light of scratches the sun ahead catches, avoiding outdoor sky reflection and tint over
    /// the cabin view, so dry cockpit frames with no scratch lit remain byte-for-byte unchanged.
    pub drops_only: bool,
    /// Indicated airspeed along the aircraft's nose, m/s (drives aerodynamic shear on all panes).
    pub airspeed_mps: f32,
    /// Additional propeller slipstream over forward-facing panes, m/s.
    pub slipstream_mps: f32,
}

impl WindshieldRain {
    fn sanitized(self) -> Self {
        let clean = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        Self {
            enabled: self.enabled,
            drops_only: self.drops_only,
            airspeed_mps: clean(self.airspeed_mps),
            slipstream_mps: clean(self.slipstream_mps),
        }
    }
}

/// Surface wetness state (`0.0` dry to `1.0` soaked) for exterior windshield rain beads.
///
/// Wetting is instant when falling rain is at or above the current wetness so frames starting in
/// rain match falling rain immediately. Once falling rain eases or stops, beads shed and evaporate
/// smoothly with `dt` (clamped to 0.25 s, matching `HeadMotion`, for deterministic replay): airflow
/// (`airspeed_mps + slipstream_mps`) drives shedding in a few seconds at approach/cruise speed
/// (`tau` ~1–2.3 s), while parked in still air beads linger for minutes (`tau` = 120 s). Below
/// `1e-3` from target the value snaps cleanly to `target` (exact `0.0` when dry) so dry frames do
/// zero lit-frame copy and discard cleanly.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindshieldWetness {
    level: f32,
}

impl WindshieldWetness {
    const DRY_SNAP: f32 = 1e-3;
    const TAU_REST_S: f32 = 120.0;
    const TAU_MIN_S: f32 = 1.0;
    const REF_AIRFLOW_MPS: f32 = 5.5;

    /// Current surface wetness, `0.0` (dry) to `1.0` (soaked).
    pub fn level(&self) -> f32 {
        self.level
    }

    /// Sets the surface wetness directly (clamped to `0.0..=1.0`, NaN-safe).
    pub fn set_level(&mut self, level: f32) {
        self.level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    }

    /// Drying time constant in seconds for the given airflow (`airspeed_mps + slipstream_mps`):
    /// 120 s at rest (minutes to evaporate), ~20 s under full static prop wash, ~2.3 s on approach
    /// (~39 m/s), and ~1.0–1.1 s in cruise (~55–65 m/s).
    pub fn tau_seconds(airspeed_mps: f32, slipstream_mps: f32) -> f32 {
        let clean = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let airflow = clean(airspeed_mps) + clean(slipstream_mps);
        let q = airflow / Self::REF_AIRFLOW_MPS;
        (Self::TAU_REST_S / (1.0 + q * q)).max(Self::TAU_MIN_S)
    }

    /// Advances surface wetness over `dt` seconds toward `falling_rain` (`0.0..=1.0`) under
    /// `airspeed_mps` and `slipstream_mps`, returning the updated intensity.
    pub fn step(&mut self, falling_rain: f32, airspeed_mps: f32, slipstream_mps: f32, dt: f32) -> f32 {
        let target = if falling_rain.is_finite() { falling_rain.clamp(0.0, 1.0) } else { 0.0 };
        // Wetting is instant: whenever rain meets or exceeds current glass wetness, take it
        // directly so a frame with rain set and no prior history renders identically to rain().
        if target >= self.level {
            self.level = target;
            return self.level;
        }
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
        if dt <= 0.0 {
            return self.level;
        }
        let tau = Self::tau_seconds(airspeed_mps, slipstream_mps);
        let next = target + (self.level - target) * (-dt / tau).exp();
        self.level = if next - target < Self::DRY_SNAP { target } else { next };
        self.level
    }

    /// Fraction (`0.0..=1.0`) by which glass wetness currently exceeds falling rain, used to gate
    /// smooth per-drop evaporation ramps so steady rain remains bit-for-bit unchanged.
    pub fn drying(&self, falling_rain: f32) -> f32 {
        let falling = if falling_rain.is_finite() { falling_rain.clamp(0.0, 1.0) } else { 0.0 };
        if self.level <= falling || self.level <= 1e-4 {
            0.0
        } else {
            ((self.level - falling) / self.level).clamp(0.0, 1.0)
        }
    }
}

#[derive(Debug, Default)]
struct ModelState {
    pose: BodyTransform,
    joints: JointValues,
    status: ModelStatus,
    generation: u64,
    queued_request: Option<(u64, PathBuf)>,
    pending_upload: Option<(u64, Arc<GlbAsset>)>,
    worker_running: bool,
    worker_id: u64,
    panel: Option<PanelBinding>,
    panel_generation: u64,
    emission: Emission,
    emission_generation: u64,
    propeller_blur: f32,
    windshield_rain: WindshieldRain,
    windshield_drying: f32,
    visibility: Visibility,
    visibility_generation: u64,
    /// The asset the pass draws now, once one has been uploaded.
    shown_asset: Option<Arc<GlbAsset>>,
    /// `GlbAsset::centre_of` for `shown_asset`, by prefix, as asked for.
    centres: BTreeMap<String, Option<Vec3>>,
    #[cfg(test)]
    retirement_hook: Option<RetirementHook>,
}

fn lock_state(mutex: &Mutex<ModelState>) -> MutexGuard<'_, ModelState> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct WorkerGuard {
    inner: Arc<(Mutex<ModelState>, Condvar)>,
    worker_id: u64,
    active: bool,
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        let (mutex, cvar) = &*self.inner;
        let respawn_id = {
            let mut guard = lock_state(mutex);
            if guard.worker_id != self.worker_id {
                return;
            }
            if guard.queued_request.is_some() {
                guard.worker_id = guard.worker_id.wrapping_add(1);
                Some(guard.worker_id)
            } else {
                guard.worker_running = false;
                cvar.notify_all();
                None
            }
        };
        if let Some(next_id) = respawn_id {
            let inner = self.inner.clone();
            if let Err(error) = std::thread::Builder::new()
                .name("vfs-model-loader".to_owned())
                .spawn(move || run_decode_worker(inner, next_id))
            {
                let mut guard = lock_state(mutex);
                if guard.worker_id == next_id {
                    guard.worker_running = false;
                    guard.queued_request = None;
                    guard.status =
                        ModelStatus::Failed(format!("failed to spawn model loader thread: {error}"));
                    cvar.notify_all();
                }
            }
        }
    }
}

impl ModelController {
    pub fn new(pose: BodyTransform, joints: JointValues) -> Self {
        Self {
            inner: Arc::new((
                Mutex::new(ModelState { pose, joints, ..ModelState::default() }),
                Condvar::new(),
            )),
        }
    }

    pub fn set_pose(&self, pose: BodyTransform) {
        lock_state(&self.inner.0).pose = pose;
    }

    pub fn pose(&self) -> BodyTransform {
        lock_state(&self.inner.0).pose
    }

    pub fn set_joints(&self, joints: JointValues) {
        lock_state(&self.inner.0).joints = joints;
    }

    pub fn set_joint(&self, joint: JointName, value: f32) {
        lock_state(&self.inner.0).joints.set(joint, value);
    }

    pub fn set_yoke_pitch_offset(&self, meters: f32) {
        lock_state(&self.inner.0).joints.set_yoke_pitch_offset(meters);
    }

    pub fn joints(&self) -> JointValues {
        lock_state(&self.inner.0).joints.clone()
    }

    /// Binds a live panel atlas texture view and a map of mesh/node/material names to normalized
    /// `[u0, v0, u1, v1]` UV sub-rectangles for cockpit instrument faces.
    ///
    /// Takes effect on the next [`AircraftModelPass::prepare`] call and persists across runtime
    /// `.glb` swaps until [`Self::clear_panel`] is called.
    pub fn set_panel(&self, atlas: wgpu::TextureView, rects: BTreeMap<String, [f32; 4]>) {
        let mut guard = lock_state(&self.inner.0);
        guard.panel = Some(PanelBinding { atlas, rects });
        guard.panel_generation = guard.panel_generation.wrapping_add(1);
    }

    /// Clears any live panel atlas bound via [`Self::set_panel`], reverting cockpit instrument
    /// faces to their GLB-authored materials on the next [`AircraftModelPass::prepare`].
    pub fn clear_panel(&self) {
        let mut guard = lock_state(&self.inner.0);
        if guard.panel.take().is_some() {
            guard.panel_generation = guard.panel_generation.wrapping_add(1);
        }
    }

    /// Sets the light the model's lamps and panel faces give off. Until this is called the
    /// lamps glow as authored ([`Emission::default`]).
    pub fn set_emission(&self, emission: Emission) {
        let emission = emission.sanitized();
        let mut guard = lock_state(&self.inner.0);
        if guard.emission != emission {
            guard.emission = emission;
            guard.emission_generation = guard.emission_generation.wrapping_add(1);
        }
    }

    pub fn emission(&self) -> Emission {
        lock_state(&self.inner.0).emission.clone()
    }

    /// How far the propeller has blurred, 0 blades only to 1 disc only. Between, both show: the
    /// disc fades in over the turning blades, which go once the blur is complete.
    pub fn set_propeller_blur(&self, blur: f32) {
        lock_state(&self.inner.0).propeller_blur = if blur.is_finite() { blur.clamp(0.0, 1.0) } else { 0.0 };
    }

    pub fn propeller_blur(&self) -> f32 {
        lock_state(&self.inner.0).propeller_blur
    }

    /// Sets whether this model's glass panes collect rain and the airflow (IAS + prop slipstream)
    /// sweeping drops across them. Disabled by default.
    pub fn set_windshield_rain(&self, rain: WindshieldRain) {
        lock_state(&self.inner.0).windshield_rain = rain.sanitized();
    }

    pub fn windshield_rain(&self) -> WindshieldRain {
        lock_state(&self.inner.0).windshield_rain
    }

    /// Sets the drying fraction (`0.0..=1.0`, default `0.0`) for windshield rain evaporation ramps
    /// so steady rain stays unchanged to the bit and beads shrink smoothly only while drying.
    pub fn set_windshield_drying(&self, drying: f32) {
        lock_state(&self.inner.0).windshield_drying =
            if drying.is_finite() { drying.clamp(0.0, 1.0) } else { 0.0 };
    }

    pub fn windshield_drying(&self) -> f32 {
        lock_state(&self.inner.0).windshield_drying
    }

    fn emission_snapshot(&self) -> (u64, Emission) {
        let guard = lock_state(&self.inner.0);
        (guard.emission_generation, guard.emission.clone())
    }

    /// Sets what of the model is drawn.
    pub fn set_visibility(&self, visibility: Visibility) {
        let mut guard = lock_state(&self.inner.0);
        if guard.visibility != visibility {
            guard.visibility = visibility;
            guard.visibility_generation = guard.visibility_generation.wrapping_add(1);
        }
    }

    pub fn visibility(&self) -> Visibility {
        lock_state(&self.inner.0).visibility.clone()
    }

    fn visibility_snapshot(&self) -> (u64, Visibility) {
        let guard = lock_state(&self.inner.0);
        (guard.visibility_generation, guard.visibility.clone())
    }

    pub(crate) fn panel_snapshot(&self) -> (u64, Option<PanelBinding>) {
        let guard = lock_state(&self.inner.0);
        (guard.panel_generation, guard.panel.clone())
    }

    /// Returns the current [`ModelStatus`] of the most recent [`Self::load`] request.
    pub fn status(&self) -> ModelStatus {
        lock_state(&self.inner.0).status.clone()
    }

    /// Queues `path` to be decoded on a background worker thread and swapped into
    /// [`AircraftModelPass`] on the next [`AircraftModelPass::prepare`] call.
    ///
    /// At most one decode worker runs at a time; a newer request supersedes any older queued or
    /// decoded-but-unuploaded result.
    pub fn load(&self, path: PathBuf) {
        let maybe_worker_id = {
            let mut guard = lock_state(&self.inner.0);
            guard.generation = guard.generation.wrapping_add(1);
            let generation = guard.generation;
            guard.status = ModelStatus::Loading(path.clone());
            guard.pending_upload = None;
            guard.queued_request = Some((generation, path));
            if guard.worker_running {
                None
            } else {
                guard.worker_running = true;
                guard.worker_id = guard.worker_id.wrapping_add(1);
                Some(guard.worker_id)
            }
        };

        if let Some(worker_id) = maybe_worker_id {
            let inner = self.inner.clone();
            let spawn_result = std::thread::Builder::new()
                .name("vfs-model-loader".to_owned())
                .spawn(move || run_decode_worker(inner, worker_id));
            if let Err(error) = spawn_result {
                let (mutex, cvar) = &*self.inner;
                let mut guard = lock_state(mutex);
                if guard.worker_id == worker_id {
                    guard.worker_running = false;
                    guard.queued_request = None;
                    guard.status =
                        ModelStatus::Failed(format!("failed to spawn model loader thread: {error}"));
                    cvar.notify_all();
                }
            }
        }
    }

    pub(crate) fn take_pending_upload(&self) -> Option<(u64, Arc<GlbAsset>)> {
        lock_state(&self.inner.0).pending_upload.take()
    }

    pub(crate) fn show_asset(&self, asset: Arc<GlbAsset>) {
        let mut state = lock_state(&self.inner.0);
        state.shown_asset = Some(asset);
        state.centres.clear();
    }

    /// [`GlbAsset::centre_of`] for the asset being drawn, so a lamp follows its lens through a
    /// model swap. `None` before an asset is shown, or if it has no such part. Worked out once per
    /// shown asset and prefix.
    pub fn centre_of(&self, prefix: &str) -> Option<Vec3> {
        let asset = {
            let state = lock_state(&self.inner.0);
            if let Some(&known) = state.centres.get(prefix) {
                return known;
            }
            state.shown_asset.clone()?
        };
        let centre = asset.centre_of(prefix);
        let mut state = lock_state(&self.inner.0);
        if state.shown_asset.as_ref().is_some_and(|shown| Arc::ptr_eq(shown, &asset)) {
            state.centres.insert(prefix.to_owned(), centre);
        }
        centre
    }

    pub(crate) fn finish_upload(&self, generation: u64, status: ModelStatus) -> bool {
        let (mutex, cvar) = &*self.inner;
        let mut guard = lock_state(mutex);
        if guard.generation == generation {
            guard.status = status;
            cvar.notify_all();
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    pub(crate) fn set_retirement_hook(&self, hook: impl Fn() + Send + Sync + 'static) {
        lock_state(&self.inner.0).retirement_hook = Some(RetirementHook(Arc::new(hook)));
    }

    #[cfg(test)]
    pub(crate) fn wait_for_worker(&self) {
        let (mutex, cvar) = &*self.inner;
        let mut guard = lock_state(mutex);
        while guard.worker_running || guard.queued_request.is_some() {
            guard = cvar.wait(guard).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }
}

fn run_decode_worker(inner: Arc<(Mutex<ModelState>, Condvar)>, worker_id: u64) {
    let mut worker_guard = WorkerGuard { inner: inner.clone(), worker_id, active: true };
    let (mutex, cvar) = &*inner;
    loop {
        let next_request = {
            let mut guard = lock_state(mutex);
            match guard.queued_request.take() {
                Some(request) => Some(request),
                None => {
                    if guard.worker_id == worker_id {
                        guard.worker_running = false;
                    }
                    worker_guard.active = false;
                    cvar.notify_all();
                    None
                }
            }
        };
        let Some((generation, path)) = next_request else {
            break;
        };

        let decoded = GlbAsset::load_from_path(&path).map(Arc::new);

        let mut guard = lock_state(mutex);
        if guard.generation == generation {
            match decoded {
                Ok(asset) => {
                    guard.pending_upload = Some((generation, asset));
                }
                Err(error) => {
                    guard.pending_upload = None;
                    guard.status = ModelStatus::Failed(error.to_string());
                }
            }
        }
        cvar.notify_all();
    }

    #[cfg(test)]
    if let Some(hook) = { lock_state(mutex).retirement_hook.take() } {
        hook.0();
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaterialUniform {
    base_color_factor: [f32; 4],
    emissive_metallic: [f32; 4],
    roughness_normal_occ_cutoff: [f32; 4],
    uv_remap: [f32; 4],
    uv_clamp_rect: [f32; 4],
    flags: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawUniform {
    curr_world: [[f32; 4]; 4],
    prev_world: [[f32; 4]; 4],
    normal_matrix: [[f32; 4]; 4],
    /// x: radiance per unit emissive factor; y: radiance of white on a panel face; z: propeller
    /// blur; w: rain mode (0 = off, 1 = exterior glass + drops, 2 = drops only from inside).
    emission: [f32; 4],
    /// xyz: pane fixed unit tangent `e1` in node-local axes; w: flow velocity along `e1` (m/s).
    rain_e1: [f32; 4],
    /// xyz: pane fixed unit tangent `e2` in node-local axes; w: flow velocity along `e2` (m/s).
    rain_e2: [f32; 4],
    /// xy: pane integrated 2D flow offset in `(e1, e2)` (metres, mod 64); z: lifecycle clock
    /// (seconds, mod 600); w: per-pane hash seed.
    rain_state: [f32; 4],
    /// Curved-pane arc-length unwrap derived from the pane's own vertex bounds (0 radius = flat):
    /// x: mean wrap radius (m), y: min vertex projection onto pane normal (m), z: centre projection
    /// onto `e2` (m). w: on opaque draws, 1 where the model stands out in the weather
    /// ([`AircraftModelPass::set_outdoors`]); on glass draws, drying fraction 0..1 (0 in steady
    /// rain, >0 while drying).
    rain_wrap: [f32; 4],
}

struct GpuDrawItem {
    node_index: usize,
    node_name: String,
    mesh_name: String,
    material_name: String,
    base_material_index: usize,
    material_index: usize,
    prim_uv_bounds: [f32; 4],
    local_min: Vec3,
    local_max: Vec3,
    /// Its connected pieces, each a contiguous run of its indices, sorted by distance when glass.
    panes: Vec<Pane>,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

/// Merged shadow draw for opaque static primitives whose nodes share an exact identity local
/// transform (`Mat4::IDENTITY`). Vertices are copied unmodified (no CPU pre-transform) and drawn
/// with `uniform_slot`'s `DrawUniform.curr_world`, so every vertex goes through the exact same GPU
/// matrix multiply as the individual draws.
struct StaticShadowBatch {
    /// Draw index whose `DrawUniform` holds `curr_model_to_cam * Mat4::IDENTITY`.
    uniform_slot: usize,
    /// Indices in `draws` combined into this batch.
    draw_indices: Vec<usize>,
    /// Per-draw membership mask (`len == draws.len()`) for O(1) skipping in `draw_shadow`.
    is_member: Vec<bool>,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

struct GpuModelResources {
    base_material_groups: Vec<wgpu::BindGroup>,
    draw_uniform_buffer: wgpu::Buffer,
    draw_bind_group: wgpu::BindGroup,
    draws: Vec<GpuDrawItem>,
    upload_scratch: Vec<u8>,
    disc: Option<PropellerDisc>,
    static_shadow: Option<StaticShadowBatch>,
}

/// The disc a spinning propeller sweeps, drawn instead of its blades once they blur. It lives in
/// the propeller node's frame and is symmetric about its axis, so the node's spin doesn't show.
struct PropellerDisc {
    node: usize,
    /// Draws of the blades, which the disc stands in for. The spinner and hub are not among them.
    blades: Vec<bool>,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

/// Segments around the disc's rim.
const DISC_SEGMENTS: u32 = 64;

/// Where the propeller's blades sweep, in its node's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Swept {
    pub node: usize,
    pub axis: Vec3,
    pub centre: Vec3,
    pub radius: f32,
}

/// Whether node `i` is `node` or below it.
fn under(asset: &GlbAsset, node: usize, i: usize) -> bool {
    let mut n = Some(i);
    while let Some(i) = n {
        if i == node {
            return true;
        }
        n = asset.nodes.get(i).and_then(|m| m.parent);
    }
    false
}

/// For each node with a mesh under the propeller joint, the largest distance of its vertices from
/// the spin axis and the sum and count of their positions along it, in the joint's frame at rest.
fn propeller_meshes(asset: &GlbAsset, node: usize, axis: Vec3) -> Vec<(usize, f32, f32, u32)> {
    let rest = asset.evaluate_node_matrices(&JointValues::default());
    let to_prop = rest[node].inverse();
    let mut out = Vec::new();
    for (i, n) in asset.nodes.iter().enumerate() {
        let Some(mesh) = n.mesh_index.and_then(|m| asset.meshes.get(m)) else { continue };
        if !under(asset, node, i) {
            continue;
        }
        let local = to_prop * rest[i];
        let (mut radius, mut axial_sum, mut count) = (0.0f32, 0.0f32, 0u32);
        for v in mesh.primitives.iter().flat_map(|p| &p.vertices) {
            let p = local.transform_point3(Vec3::from(v.position));
            let along = p.dot(axis);
            radius = radius.max((p - axis * along).length());
            axial_sum += along;
            count += 1;
        }
        out.push((i, radius, axial_sum, count));
    }
    out
}

/// Measures the meshes under the propeller joint: the largest distance of any vertex from the
/// spin axis, and their mean position along it. `None` without a propeller or blades.
pub(crate) fn swept(asset: &GlbAsset) -> Option<Swept> {
    let node = *asset.joints.get(&JointName::Propeller)?;
    let axis = asset.nodes[node].joint.map_or(Vec3::X, |j| j.axis).normalize_or(Vec3::X);
    let meshes = propeller_meshes(asset, node, axis);
    let radius = meshes.iter().map(|m| m.1).fold(0.0f32, f32::max);
    let axial_sum: f32 = meshes.iter().map(|m| m.2).sum();
    let count: u32 = meshes.iter().map(|m| m.3).sum();
    if radius <= 0.05 || count == 0 {
        return None;
    }
    Some(Swept { node, axis, centre: axis * (axial_sum / count as f32), radius })
}

/// A part under the propeller joint that stays inside this fraction of the blade radius is hub,
/// not blade: the spinner and hub are round about the axis, so they look the same spinning and
/// stay drawn when the disc replaces the blades.
const HUB_FRACTION: f32 = 0.5;

/// Per node, whether it is a blade the disc stands in for: under the propeller joint and reaching
/// beyond the hub.
pub(crate) fn blade_nodes(asset: &GlbAsset, swept: &Swept) -> Vec<bool> {
    let mut blades = vec![false; asset.nodes.len()];
    for (i, radius, _, _) in propeller_meshes(asset, swept.node, swept.axis) {
        blades[i] = radius > HUB_FRACTION * swept.radius;
    }
    blades
}

/// The order to draw see-through surfaces in, farthest from the eye first, each given by its
/// index and its eye-relative position, so overlapping panes blend the same way whatever order the
/// asset lists them in. Equal distances keep index order.
pub(crate) fn back_to_front<T: Copy + Ord>(items: impl IntoIterator<Item = (T, Vec3)>) -> Vec<T> {
    let mut items: Vec<(T, f32)> = items.into_iter().map(|(i, p)| (i, p.length_squared())).collect();
    items.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    items.into_iter().map(|(i, _)| i).collect()
}

/// One connected piece of a primitive: a contiguous run of its indices, the middle of its
/// vertices' bounds in the node's frame, and its normal-derived fixed tangent frame for rain.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pane {
    pub indices: std::ops::Range<u32>,
    pub centre: Vec3,
    /// Area-weighted mean outward normal in node-local axes (unit vector).
    pub normal: Vec3,
    /// Fixed unit tangent along projected aft airflow (`f_t`, or gravity if `f_t` vanishes).
    pub e1: Vec3,
    /// Fixed unit tangent `normal.cross(e1)` completing the right-handed pane frame.
    pub e2: Vec3,
    /// Integrated 2D raindrop flow offset in `(e1, e2)` metres (mod 64), advanced in `prepare`.
    pub rain_disp: [f32; 2],
    /// Curved-pane arc-length unwrap `[wrap_radius, min_n_proj, centre_e2, 0.0]`; `wrap_radius == 0`
    /// for flat panes.
    pub wrap: [f32; 4],
    /// Dynamic draw-uniform slot for this pane when drawn in `draw_transparent`.
    pub uniform_slot: u32,
}

impl Pane {
    pub(crate) fn from_bounds(indices: std::ops::Range<u32>, centre: Vec3, normal: Vec3) -> Self {
        let normal = normal.normalize_or(Vec3::X);
        let (e1, e2) = pane_basis(normal);
        Self { indices, centre, normal, e1, e2, rain_disp: [0.0; 2], wrap: [0.0; 4], uniform_slot: 0 }
    }

    fn from_mesh(
        indices: std::ops::Range<u32>,
        centre: Vec3,
        vertices: &[ModelVertex],
        tri_indices: &[u32],
    ) -> Self {
        let normal = mean_pane_normal(vertices, tri_indices);
        let mut pane = Self::from_bounds(indices, centre, normal);
        let (mut min_n, mut max_n) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_e2, mut max_e2) = (f32::INFINITY, f32::NEG_INFINITY);
        for &i in tri_indices {
            if let Some(v) = vertices.get(i as usize) {
                let p = Vec3::from(v.position);
                let pn = p.dot(pane.normal);
                let pe2 = p.dot(pane.e2);
                min_n = min_n.min(pn);
                max_n = max_n.max(pn);
                min_e2 = min_e2.min(pe2);
                max_e2 = max_e2.max(pe2);
            }
        }
        if min_n.is_finite() && max_n.is_finite() && min_e2.is_finite() && max_e2.is_finite() {
            let depth_n = max_n - min_n;
            let half_e2 = 0.5 * (max_e2 - min_e2);
            // Curved wrap-around pane (e.g. wrap windshield): unwrap arc length around (e2, normal)
            // so drops stay round instead of stretching across the curved side corners.
            if depth_n > 0.05 && half_e2 > 0.05 && depth_n > 0.12 * half_e2 {
                let radius = 0.5 * (half_e2 + depth_n);
                let centre_e2 = 0.5 * (min_e2 + max_e2);
                pane.wrap = [radius, min_n, centre_e2, 0.0];
            }
        }
        pane
    }

    /// Projected gravity and airflow velocity on this pane in `(e1, e2)` m/s.
    pub(crate) fn rain_velocity(&self, rain: WindshieldRain) -> [f32; 2] {
        // Model axes: +X forward, +Y up, +Z right.
        let down = Vec3::NEG_Y;
        let aft = Vec3::NEG_X;
        let n = self.normal;
        let g_t = down - n * n.dot(down);
        let f_t = aft - n * n.dot(aft);
        // Forward-facing panes receive propeller slipstream; side panes receive free-stream IAS.
        let slip_weight = (n.x / 0.35).clamp(0.0, 1.0);
        let v_air = rain.airspeed_mps + rain.slipstream_mps * slip_weight;
        let air_speed = 0.042 * v_air * (v_air / (v_air + 10.0));
        let grav_speed = 0.22;
        let w = g_t * grav_speed + f_t * air_speed;
        [w.dot(self.e1), w.dot(self.e2)]
    }
}

/// Fixed orthonormal tangent basis `(e1, e2)` on a pane with outward normal `n`: `e1` lies along
/// projected aft airflow `f_t` (falling back to projected gravity `g_t`), never rotating with speed.
fn pane_basis(n: Vec3) -> (Vec3, Vec3) {
    let aft = Vec3::NEG_X;
    let down = Vec3::NEG_Y;
    let f_t = aft - n * n.dot(aft);
    let g_t = down - n * n.dot(down);
    let e1 = if f_t.length_squared() > 1e-6 {
        f_t.normalize()
    } else if g_t.length_squared() > 1e-6 {
        g_t.normalize()
    } else {
        n.any_orthonormal_vector()
    };
    let e2 = n.cross(e1).normalize_or(n.any_orthonormal_vector());
    (e1, e2)
}

fn mean_pane_normal(vertices: &[ModelVertex], indices: &[u32]) -> Vec3 {
    let mut sum = Vec3::ZERO;
    for tri in indices.as_chunks::<3>().0 {
        let (Some(v0), Some(v1), Some(v2)) =
            (vertices.get(tri[0] as usize), vertices.get(tri[1] as usize), vertices.get(tri[2] as usize))
        else {
            continue;
        };
        let p0 = Vec3::from(v0.position);
        let p1 = Vec3::from(v1.position);
        let p2 = Vec3::from(v2.position);
        let area = (p1 - p0).cross(p2 - p0).length().max(1e-6);
        let n = Vec3::from(v0.normal) + Vec3::from(v1.normal) + Vec3::from(v2.normal);
        sum += n.normalize_or_zero() * area;
    }
    if sum.length_squared() > 1e-8 {
        sum.normalize()
    } else {
        vertices.iter().map(|v| Vec3::from(v.normal)).fold(Vec3::ZERO, |a, b| a + b).normalize_or(Vec3::X)
    }
}

/// Regroups a primitive's triangles by connected piece, in order of each piece's first triangle,
/// and returns the regrouped indices with each piece's run. Vertices at the same position join
/// their triangles, so split normals or uvs don't split a pane. A canopy authored as one primitive
/// can then blend its windows in distance order like separate draws.
pub(crate) fn panes(vertices: &[ModelVertex], indices: &[u32]) -> (Vec<u32>, Vec<Pane>) {
    let whole = |indices: &[u32]| {
        let centre = bounds_centre(vertices);
        (indices.to_vec(), vec![Pane::from_mesh(0..indices.len() as u32, centre, vertices, indices)])
    };
    if !indices.len().is_multiple_of(3) || indices.iter().any(|&i| i as usize >= vertices.len()) {
        return whole(indices);
    }
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    let mut parent: Vec<u32> = (0..vertices.len() as u32).collect();
    let join = |parent: &mut Vec<u32>, a: u32, b: u32| {
        let (a, b) = (root(parent, a), root(parent, b));
        if a != b {
            parent[a.max(b) as usize] = a.min(b);
        }
    };
    // Adding zero folds -0 into 0, so a welded position has one bit pattern.
    let mut welded = std::collections::HashMap::new();
    for (i, v) in vertices.iter().enumerate() {
        let key = v.position.map(|c| (c + 0.0).to_bits());
        let first = *welded.entry(key).or_insert(i as u32);
        join(&mut parent, first, i as u32);
    }
    let (triangles, _) = indices.as_chunks::<3>();
    for t in triangles {
        join(&mut parent, t[0], t[1]);
        join(&mut parent, t[1], t[2]);
    }
    let mut pieces: Vec<(u32, Vec<u32>)> = Vec::new();
    for t in triangles {
        let r = root(&mut parent, t[0]);
        match pieces.iter_mut().find(|(piece, _)| *piece == r) {
            Some((_, list)) => list.extend_from_slice(t),
            None => pieces.push((r, t.to_vec())),
        }
    }
    let mut regrouped = Vec::with_capacity(indices.len());
    let mut out = Vec::with_capacity(pieces.len());
    for (_, list) in pieces {
        let (min, max) = list.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), &i| {
            let p = Vec3::from(vertices[i as usize].position);
            (lo.min(p), hi.max(p))
        });
        let start = regrouped.len() as u32;
        regrouped.extend_from_slice(&list);
        out.push(Pane::from_mesh(start..regrouped.len() as u32, (min + max) * 0.5, vertices, &list));
    }
    (regrouped, out)
}

fn local_aabb(vertices: &[ModelVertex]) -> (Vec3, Vec3) {
    let (min, max) = vertices.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), v| {
        let p = Vec3::from(v.position);
        (lo.min(p), hi.max(p))
    });
    if min.is_finite() && max.is_finite() { (min, max) } else { (Vec3::ZERO, Vec3::ZERO) }
}

fn bounds_centre(vertices: &[ModelVertex]) -> Vec3 {
    let (min, max) = local_aabb(vertices);
    (min + max) * 0.5
}

/// Expands `(world_min, world_max)` to conservatively enclose the affine transform of `[min, max]`.
fn expand_transformed_aabb(world_min: &mut Vec3, world_max: &mut Vec3, world: Mat4, min: Vec3, max: Vec3) {
    for x in [min.x, max.x] {
        for y in [min.y, max.y] {
            for z in [min.z, max.z] {
                let p = world.transform_point3(Vec3::new(x, y, z));
                *world_min = world_min.min(p);
                *world_max = world_max.max(p);
            }
        }
    }
}

/// Whether `node` has a static root identity transform (`Mat4::IDENTITY`) with no built-in joint,
/// making its opaque primitives eligible for `StaticShadowBatch` merging without CPU vertex math.
fn is_static_identity_node(node: &crate::glb::ModelNode) -> bool {
    node.parent.is_none()
        && node.joint.is_none()
        && node.base_translation == Vec3::ZERO
        && node.base_rotation == glam::Quat::IDENTITY
        && node.base_scale == Vec3::ONE
}

/// Builds the propeller's swept disc.
fn propeller_disc(gpu: &Gpu, asset: &GlbAsset, draws: &[GpuDrawItem]) -> Option<PropellerDisc> {
    let measured = swept(asset)?;
    let blade_node = blade_nodes(asset, &measured);
    let Swept { node, axis, centre, radius } = measured;
    let side = axis.any_orthonormal_vector();
    let up = axis.cross(side);
    let vertex = |position: Vec3, r: f32| ModelVertex {
        position: position.to_array(),
        normal: axis.to_array(),
        uv: [r, 0.0],
        tangent: [side.x, side.y, side.z, 1.0],
    };
    let mut vertices = vec![vertex(centre, 0.0)];
    for k in 0..DISC_SEGMENTS {
        let angle = std::f32::consts::TAU * k as f32 / DISC_SEGMENTS as f32;
        vertices.push(vertex(centre + (side * angle.cos() + up * angle.sin()) * radius, 1.0));
    }
    let indices: Vec<u32> =
        (0..DISC_SEGMENTS).flat_map(|k| [0, 1 + k, 1 + (k + 1) % DISC_SEGMENTS]).collect();
    let buffer = |label, bytes: &[u8], usage| {
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.len() as u64,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&buffer, 0, bytes);
        buffer
    };
    Some(PropellerDisc {
        node,
        blades: draws.iter().map(|d| blade_node.get(d.node_index).copied().unwrap_or(false)).collect(),
        vertex_buffer: buffer(
            "vfs-model propeller disc vertices",
            bytemuck::cast_slice(&vertices),
            wgpu::BufferUsages::VERTEX,
        ),
        index_buffer: buffer(
            "vfs-model propeller disc indices",
            bytemuck::cast_slice(&indices),
            wgpu::BufferUsages::INDEX,
        ),
        index_count: indices.len() as u32,
    })
}

fn compute_prim_uv_bounds(vertices: &[ModelVertex]) -> [f32; 4] {
    let mut min_u = f32::INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for v in vertices {
        min_u = min_u.min(v.uv[0]);
        min_v = min_v.min(v.uv[1]);
        max_u = max_u.max(v.uv[0]);
        max_v = max_v.max(v.uv[1]);
    }
    if min_u.is_finite() && min_v.is_finite() && max_u.is_finite() && max_v.is_finite() {
        [min_u, min_v, max_u, max_v]
    } else {
        [0.0, 0.0, 1.0, 1.0]
    }
}

fn normalize_panel_key(name: &str) -> &str {
    let stripped = name.strip_prefix("mat_").unwrap_or(name);
    stripped.strip_suffix("_mesh").unwrap_or(stripped)
}

fn lookup_panel_rect<V: Copy>(
    rects: &BTreeMap<String, V>,
    node_name: &str,
    mesh_name: &str,
    material_name: &str,
) -> Option<V> {
    for candidate in [
        node_name,
        mesh_name,
        mesh_name.strip_suffix("_mesh").unwrap_or(mesh_name),
        material_name,
        material_name.strip_prefix("mat_").unwrap_or(material_name),
    ] {
        if let Some(&rect) = rects.get(candidate) {
            return Some(rect);
        }
    }
    let norm_node = normalize_panel_key(node_name);
    let norm_mesh = normalize_panel_key(mesh_name);
    let norm_mat = normalize_panel_key(material_name);
    for (k, &rect) in rects {
        let norm_k = normalize_panel_key(k);
        if !norm_k.is_empty() && (norm_k == norm_node || norm_k == norm_mesh || norm_k == norm_mat) {
            return Some(rect);
        }
    }
    None
}

impl GpuModelResources {
    #[allow(clippy::too_many_arguments)]
    fn try_build(
        gpu: &Gpu,
        material_layout: &wgpu::BindGroupLayout,
        draw_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        white_srgb: &wgpu::TextureView,
        white_linear: &wgpu::TextureView,
        flat_normal: &wgpu::TextureView,
        draw_stride: u32,
        asset: &GlbAsset,
    ) -> Result<Self, ModelError> {
        let device = &gpu.device;
        let limits = device.limits();
        let max_tex_dim = limits.max_texture_dimension_2d;
        let max_buf_size = limits.max_buffer_size;

        for img in &asset.images {
            if img.width == 0 || img.height == 0 || img.width > max_tex_dim || img.height > max_tex_dim {
                return Err(ModelError::TextureTooLarge {
                    name: img.name.clone(),
                    width: img.width,
                    height: img.height,
                    max_dimension: max_tex_dim,
                });
            }
            let expected_bytes = (img.width as usize)
                .checked_mul(img.height as usize)
                .and_then(|px| px.checked_mul(4))
                .ok_or_else(|| ModelError::InvalidImageDimensions {
                    name: img.name.clone(),
                    width: img.width,
                    height: img.height,
                })?;
            if img.rgba8.len() != expected_bytes {
                return Err(ModelError::InvalidImageDimensions {
                    name: img.name.clone(),
                    width: img.width,
                    height: img.height,
                });
            }
        }

        let fallback_materials = [ModelMaterial::default()];
        let materials_slice: &[ModelMaterial] =
            if asset.materials.is_empty() { &fallback_materials } else { &asset.materials };

        let mut draw_count = 0usize;
        for &node_index in &asset.topological_order {
            let Some(node) = asset.nodes.get(node_index) else {
                return Err(ModelError::InvalidNodeHierarchy(node_index));
            };
            let Some(mesh_idx) = node.mesh_index else {
                continue;
            };
            let Some(mesh) = asset.meshes.get(mesh_idx) else {
                continue;
            };
            for prim in &mesh.primitives {
                if prim.indices.is_empty() || prim.vertices.is_empty() {
                    continue;
                }
                if prim.material_index >= materials_slice.len() {
                    return Err(ModelError::InvalidAccessor(
                        prim.material_index,
                        "primitive material index out of bounds",
                    ));
                }
                let v_size = (prim.vertices.len() as u64).saturating_mul(size_of::<ModelVertex>() as u64);
                if v_size > max_buf_size {
                    return Err(ModelError::BufferTooLarge {
                        label: mesh.name.clone(),
                        size: v_size,
                        max_size: max_buf_size,
                    });
                }
                let i_size = (prim.indices.len() as u64).saturating_mul(size_of::<u32>() as u64);
                if i_size > max_buf_size || u32::try_from(prim.indices.len()).is_err() {
                    return Err(ModelError::BufferTooLarge {
                        label: mesh.name.clone(),
                        size: i_size,
                        max_size: max_buf_size,
                    });
                }
                draw_count += 1;
            }
        }

        let mut srgb_views: Vec<Option<wgpu::TextureView>> = (0..asset.images.len()).map(|_| None).collect();
        let mut linear_views: Vec<Option<wgpu::TextureView>> =
            (0..asset.images.len()).map(|_| None).collect();

        let base_material_groups = materials_slice
            .iter()
            .map(|mat| {
                build_material_bind_group(
                    gpu,
                    material_layout,
                    sampler,
                    mat,
                    &asset.images,
                    &mut srgb_views,
                    &mut linear_views,
                    white_srgb,
                    white_linear,
                    flat_normal,
                )
            })
            .collect();

        let mut draws = Vec::with_capacity(draw_count);
        let mut static_vertices: Vec<ModelVertex> = Vec::new();
        let mut static_indices: Vec<u32> = Vec::new();
        let mut static_draw_indices: Vec<usize> = Vec::new();
        let mut static_overflow = false;
        for &node_index in &asset.topological_order {
            let node = &asset.nodes[node_index];
            let Some(mesh_idx) = node.mesh_index else {
                continue;
            };
            let Some(mesh) = asset.meshes.get(mesh_idx) else {
                continue;
            };
            let node_static_identity = is_static_identity_node(node);
            for prim in &mesh.primitives {
                if prim.indices.is_empty() || prim.vertices.is_empty() {
                    continue;
                }
                let v_bytes = bytemuck::cast_slice(&prim.vertices);
                let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&mesh.name),
                    size: v_bytes.len() as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.queue.write_buffer(&vertex_buffer, 0, v_bytes);

                // See-through primitives are regrouped by pane, so each pane sorts and streaks
                // rain on its own normal-derived tangent basis.
                let blend = materials_slice
                    .get(prim.material_index)
                    .is_some_and(|m| m.alpha_mode == AlphaMode::Blend);
                let (local_min, local_max) = local_aabb(&prim.vertices);
                let (indices, panes) = if blend {
                    panes(&prim.vertices, &prim.indices)
                } else {
                    let all = 0..prim.indices.len() as u32;
                    (
                        prim.indices.clone(),
                        vec![Pane::from_bounds(all, (local_min + local_max) * 0.5, Vec3::X)],
                    )
                };
                let i_bytes = bytemuck::cast_slice(&indices);
                let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&mesh.name),
                    size: i_bytes.len() as u64,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.queue.write_buffer(&index_buffer, 0, i_bytes);

                let mat_name =
                    materials_slice.get(prim.material_index).map(|m| m.name.clone()).unwrap_or_default();

                let draw_idx = draws.len();
                if node_static_identity && !blend && !static_overflow {
                    let base = static_vertices.len();
                    let next_verts = base.checked_add(prim.vertices.len());
                    let next_indices = static_indices.len().checked_add(prim.indices.len());
                    let fits_u32 = next_verts.is_some_and(|n| u32::try_from(n).is_ok());
                    let fits_buf = next_verts
                        .and_then(|n| (n as u64).checked_mul(size_of::<ModelVertex>() as u64))
                        .is_some_and(|b| b <= max_buf_size)
                        && next_indices
                            .and_then(|n| (n as u64).checked_mul(size_of::<u32>() as u64))
                            .is_some_and(|b| b <= max_buf_size);
                    if fits_u32 && fits_buf {
                        let base_u32 = base as u32;
                        static_vertices.extend_from_slice(&prim.vertices);
                        static_indices.extend(prim.indices.iter().map(|&i| base_u32 + i));
                        static_draw_indices.push(draw_idx);
                    } else {
                        static_overflow = true;
                        static_vertices.clear();
                        static_indices.clear();
                        static_draw_indices.clear();
                    }
                }

                draws.push(GpuDrawItem {
                    node_index,
                    node_name: node.name.clone(),
                    mesh_name: mesh.name.clone(),
                    material_name: mat_name,
                    base_material_index: prim.material_index,
                    material_index: prim.material_index,
                    prim_uv_bounds: compute_prim_uv_bounds(&prim.vertices),
                    local_min,
                    local_max,
                    panes,
                    vertex_buffer,
                    index_buffer,
                    index_count: prim.indices.len() as u32,
                });
            }
        }

        let static_shadow =
            if !static_overflow && static_draw_indices.len() >= 2 && !static_indices.is_empty() {
                let v_bytes = bytemuck::cast_slice(&static_vertices);
                let i_bytes = bytemuck::cast_slice(&static_indices);
                let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("vfs-model static shadow vertices"),
                    size: v_bytes.len() as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.queue.write_buffer(&vertex_buffer, 0, v_bytes);
                let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("vfs-model static shadow indices"),
                    size: i_bytes.len() as u64,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.queue.write_buffer(&index_buffer, 0, i_bytes);
                let mut is_member = vec![false; draws.len()];
                for &idx in &static_draw_indices {
                    is_member[idx] = true;
                }
                Some(StaticShadowBatch {
                    uniform_slot: static_draw_indices[0],
                    draw_indices: static_draw_indices,
                    is_member,
                    vertex_buffer,
                    index_buffer,
                    index_count: static_indices.len() as u32,
                })
            } else {
                None
            };

        // Slots 0..draws.len() hold each draw (and its first pane); slot draws.len() holds the
        // propeller blur disc; any additional panes of multi-pane glass primitives follow.
        let mut next_slot = (draws.len() + 1) as u32;
        for (idx, item) in draws.iter_mut().enumerate() {
            for (pane_idx, pane) in item.panes.iter_mut().enumerate() {
                if pane_idx == 0 {
                    pane.uniform_slot = idx as u32;
                } else {
                    pane.uniform_slot = next_slot;
                    next_slot = next_slot.saturating_add(1);
                }
            }
        }
        let capacity = u64::from(next_slot).saturating_mul(draw_stride as u64);
        if capacity > max_buf_size || usize::try_from(capacity).is_err() {
            return Err(ModelError::BufferTooLarge {
                label: "vfs-model draw uniforms".to_owned(),
                size: capacity,
                max_size: max_buf_size,
            });
        }

        let draw_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfs-model draw uniforms"),
            size: capacity,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let draw_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vfs-model draw group"),
            layout: draw_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &draw_uniform_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(size_of::<DrawUniform>() as u64),
                }),
            }],
        });

        let disc = propeller_disc(gpu, asset, &draws);
        Ok(Self {
            base_material_groups,
            draw_uniform_buffer,
            draw_bind_group,
            draws,
            upload_scratch: vec![0u8; capacity as usize],
            disc,
            static_shadow,
        })
    }

    fn empty(gpu: &Gpu, draw_layout: &wgpu::BindGroupLayout, draw_stride: u32) -> Self {
        let capacity = u64::from(draw_stride.max(size_of::<DrawUniform>() as u32));
        let draw_uniform_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfs-model draw uniforms"),
            size: capacity,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let draw_bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vfs-model draw group"),
            layout: draw_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &draw_uniform_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(size_of::<DrawUniform>() as u64),
                }),
            }],
        });
        Self {
            base_material_groups: Vec::new(),
            draw_uniform_buffer,
            draw_bind_group,
            draws: Vec::new(),
            upload_scratch: vec![0u8; capacity as usize],
            disc: None,
            static_shadow: None,
        }
    }
}

/// GPU-resident articulated glTF 2.0 aircraft model implementing [`GeometryPass`].
pub struct AircraftModelPass {
    asset: Arc<GlbAsset>,
    controller: ModelController,
    made_for: MadeFor,
    pipelines: Hot<Pipelines>,
    disc: Option<PropellerDisc>,
    static_shadow: Option<StaticShadowBatch>,
    use_static_shadow_batch: bool,
    /// Per terrain cascade, whether the model's conservative world bounding sphere touches it.
    cascade_hits: [bool; 3],
    /// This frame's glass panes as (draw, pane), farthest from the eye first.
    glass_order: Vec<(usize, usize)>,
    /// How far the propeller has blurred into its disc, this frame.
    blur: f32,
    /// Droplet lifecycle clock in seconds (mod 600), advanced with `FrameView::dt`.
    rain_clock: f32,
    material_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    clamp_sampler: wgpu::Sampler,
    white_srgb: wgpu::TextureView,
    white_linear: wgpu::TextureView,
    flat_normal: wgpu::TextureView,
    base_material_groups: Vec<wgpu::BindGroup>,
    material_groups: Vec<wgpu::BindGroup>,
    applied_panel_generation: u64,
    applied_emission_generation: Option<u64>,
    /// Per draw, the emission its uniform carries, from the controller's [`Emission`].
    draw_emission: Vec<[f32; 4]>,
    /// Per draw, whether the controller's visibility shows it, and the generation it was built from.
    shown: Vec<bool>,
    drawn: bool,
    applied_visibility_generation: Option<u64>,
    draw_uniform_buffer: wgpu::Buffer,
    draw_bind_group: wgpu::BindGroup,
    draw_stride: u32,
    draws: Vec<GpuDrawItem>,
    upload_scratch: Vec<u8>,
    prev_pose: Option<BodyTransform>,
    prev_node_matrices: Option<Vec<Mat4>>,
    /// When true, casts into the terrain sun-shadow cascades instead of the local aircraft map.
    terrain_shadows: bool,
    /// When true, it stands out in the weather: the renderer's wetness and snow cover show on its
    /// faces by their slope.
    outdoors: bool,
}

/// What a pass draws with whatever its model, to lend to passes made later
/// ([`AircraftModelPass::from_setup`]). Its pipelines are most of the time a small model takes to
/// load. The formats they draw to are the same for every pass, so it fits any pass of the renderer
/// it was made for.
#[derive(Clone)]
pub struct ModelSetup {
    made_for: MadeFor,
    pipelines: Hot<Pipelines>,
    material_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    clamp_sampler: wgpu::Sampler,
    white_srgb: wgpu::TextureView,
    white_linear: wgpu::TextureView,
    flat_normal: wgpu::TextureView,
}

impl ModelSetup {
    /// Whether it was made for the renderer on `gpu` whose view layout this is.
    pub fn fits(&self, gpu: &Gpu, view_layout: &wgpu::BindGroupLayout) -> bool {
        self.made_for == MadeFor::new(gpu, view_layout)
    }
}

/// The renderer a pass was made for. Its view layout alone doesn't tell: wgpu numbers those within
/// an instance, and two instances' first ones are equal.
#[derive(Clone, PartialEq)]
struct MadeFor {
    instance: wgpu::Instance,
    view_layout: wgpu::BindGroupLayout,
}

impl MadeFor {
    fn new(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout) -> Self {
        Self { instance: gpu.instance.clone(), view_layout: view_layout.clone() }
    }
}

thread_local! {
    static PIPELINE_SETS: Cell<usize> = const { Cell::new(0) };
}

/// How many times this thread has made the pipelines a model is drawn with, for tests that count.
#[doc(hidden)]
pub fn pipeline_sets_made() -> usize {
    PIPELINE_SETS.get()
}

impl AircraftModelPass {
    /// Loads a `.glb` file from `path` and uploads its meshes, materials, and textures to `gpu`.
    pub fn load_from_path(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        path: impl AsRef<Path>,
    ) -> Result<Self, ModelError> {
        let asset = GlbAsset::load_from_path(path)?;
        Self::try_from_asset(gpu, view_layout, Arc::new(asset))
    }

    /// Uploads a parsed [`GlbAsset`] to the GPU and builds the G-buffer render pipeline, returning
    /// an error if any texture or buffer exceeds `gpu`'s device limits.
    pub fn try_from_asset(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        asset: Arc<GlbAsset>,
    ) -> Result<Self, ModelError> {
        let (mut pass, init_err) = Self::build_pass(gpu, view_layout, asset);
        if let Some(err) = init_err {
            return Err(err);
        }
        let _ = &mut pass;
        Ok(pass)
    }

    /// Uploads a parsed [`GlbAsset`] to the GPU and builds the G-buffer render pipeline.
    pub fn from_asset(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout, asset: Arc<GlbAsset>) -> Self {
        let (pass, init_err) = Self::build_pass(gpu, view_layout, asset);
        if let Some(err) = init_err {
            pass.controller.finish_upload(0, ModelStatus::Failed(err.to_string()));
        }
        pass
    }

    fn build_pass(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        asset: Arc<GlbAsset>,
    ) -> (Self, Option<ModelError>) {
        let device = &gpu.device;
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let vertex = wgpu::ShaderStages::VERTEX;
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfs-model material layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: fragment,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(size_of::<MaterialUniform>() as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: fragment,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture_layout_entry(2, fragment),
                texture_layout_entry(3, fragment),
                texture_layout_entry(4, fragment),
                texture_layout_entry(5, fragment),
                texture_layout_entry(6, fragment),
            ],
        });

        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfs-model draw layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                // The fragment stage reads the draw's emission.
                visibility: vertex | fragment,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(size_of::<DrawUniform>() as u64),
                },
                count: None,
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfs-model pipeline layout"),
            bind_group_layouts: &[Some(view_layout), Some(&material_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfs-model shadow pipeline layout"),
            bind_group_layouts: &[Some(view_layout), None, Some(&draw_layout)],
            immediate_size: 0,
        });

        let forward = forward_layout(device);
        let glass_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfs-model glass pipeline layout"),
            bind_group_layouts: &[
                Some(view_layout),
                Some(&material_layout),
                Some(&draw_layout),
                Some(&forward),
            ],
            immediate_size: 0,
        });
        let sources = vec![
            VIEW_WGSL.into(),
            SNOW_MAP_WGSL.into(),
            FOG_WGSL.into(),
            FORWARD_WGSL.into(),
            MODEL_WGSL.into(),
        ];
        let pipelines = Hot::new(gpu, "aircraft model", sources, move |gpu, source| {
            pipelines(&gpu.device, &pipeline_layout, &shadow_layout, &glass_layout, source)
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vfs-model material sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let clamp_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vfs-model panel clamp sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // Needles shimmer when a minified panel samples only its finest level.
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let white_srgb = upload_solid_texture(
            gpu,
            "vfs-model default white srgb",
            [255, 255, 255, 255],
            wgpu::TextureFormat::Rgba8UnormSrgb,
        );
        let white_linear = upload_solid_texture(
            gpu,
            "vfs-model default white linear",
            [255, 255, 255, 255],
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let flat_normal = upload_solid_texture(
            gpu,
            "vfs-model default flat normal",
            [128, 128, 255, 255],
            wgpu::TextureFormat::Rgba8Unorm,
        );

        let setup = ModelSetup {
            made_for: MadeFor::new(gpu, view_layout),
            pipelines,
            material_layout,
            draw_layout,
            sampler,
            clamp_sampler,
            white_srgb,
            white_linear,
            flat_normal,
        };
        Self::with_setup(gpu, setup, asset)
    }

    /// A pass for `asset` drawn with this one's pipelines, which are the same for every model.
    /// Everything else is its own.
    pub fn another(&self, gpu: &Gpu, asset: Arc<GlbAsset>) -> Result<Self, ModelError> {
        Self::from_setup(gpu, self.setup(), asset)
    }

    /// What this pass draws with whatever its model. It outlives the pass.
    pub fn setup(&self) -> ModelSetup {
        ModelSetup {
            made_for: self.made_for.clone(),
            pipelines: self.pipelines.clone(),
            material_layout: self.material_layout.clone(),
            draw_layout: self.draw_layout.clone(),
            sampler: self.sampler.clone(),
            clamp_sampler: self.clamp_sampler.clone(),
            white_srgb: self.white_srgb.clone(),
            white_linear: self.white_linear.clone(),
            flat_normal: self.flat_normal.clone(),
        }
    }

    /// A pass for `asset` drawn with `setup`, for the renderer it [fits](ModelSetup::fits).
    pub fn from_setup(gpu: &Gpu, setup: ModelSetup, asset: Arc<GlbAsset>) -> Result<Self, ModelError> {
        let (pass, error) = Self::with_setup(gpu, setup, asset);
        error.map_or(Ok(pass), Err)
    }

    fn with_setup(gpu: &Gpu, setup: ModelSetup, asset: Arc<GlbAsset>) -> (Self, Option<ModelError>) {
        let ModelSetup {
            made_for,
            pipelines,
            material_layout,
            draw_layout,
            sampler,
            clamp_sampler,
            white_srgb,
            white_linear,
            flat_normal,
        } = setup;
        let min_align = gpu.device.limits().min_uniform_buffer_offset_alignment.max(1);
        let elem_size = size_of::<DrawUniform>() as u32;
        let draw_stride = elem_size.div_ceil(min_align) * min_align;

        let (resources, init_err) = match GpuModelResources::try_build(
            gpu,
            &material_layout,
            &draw_layout,
            &sampler,
            &white_srgb,
            &white_linear,
            &flat_normal,
            draw_stride,
            &asset,
        ) {
            Ok(res) => (res, None),
            Err(err) => (GpuModelResources::empty(gpu, &draw_layout, draw_stride), Some(err)),
        };
        let controller = ModelController::default();
        if init_err.is_none() {
            controller.show_asset(Arc::clone(&asset));
        }

        let material_groups = resources.base_material_groups.clone();

        (
            Self {
                asset,
                controller,
                made_for,
                pipelines,
                disc: resources.disc,
                static_shadow: resources.static_shadow,
                use_static_shadow_batch: false,
                cascade_hits: [false; 3],
                glass_order: Vec::new(),
                blur: 0.0,
                rain_clock: 0.0,
                material_layout,
                draw_layout,
                sampler,
                clamp_sampler,
                white_srgb,
                white_linear,
                flat_normal,
                base_material_groups: resources.base_material_groups,
                material_groups,
                applied_panel_generation: 0,
                applied_emission_generation: None,
                draw_emission: Vec::new(),
                shown: Vec::new(),
                drawn: true,
                applied_visibility_generation: None,
                draw_uniform_buffer: resources.draw_uniform_buffer,
                draw_bind_group: resources.draw_bind_group,
                draw_stride,
                upload_scratch: resources.upload_scratch,
                draws: resources.draws,
                prev_pose: None,
                prev_node_matrices: None,
                terrain_shadows: false,
                outdoors: false,
            },
            init_err,
        )
    }

    /// Selects whether this model casts into the terrain sun-shadow cascades (`true`, for static
    /// airport/scenery structures) or into the local aircraft shadow map (`false`, default).
    pub fn set_casts_terrain_shadows(&mut self, cast: bool) {
        self.terrain_shadows = cast;
    }

    /// Selects whether this model stands out in the weather (`true`, for an airport's
    /// structures): the renderer's wetness darkens its faces as it does the scenery's roofs and
    /// walls, and its snow cover lies on them as on the ground, by their slope. Or not at all
    /// (`false`, the default, for the aircraft and its cockpit, whose sealed paint rain doesn't
    /// darken).
    pub fn set_outdoors(&mut self, outdoors: bool) {
        self.outdoors = outdoors;
    }

    /// Returns a thread-safe [`ModelController`] handle that can update pose, joint values, and
    /// runtime `.glb` model after this pass is moved into [`vfs_render::Renderer::add_pass`].
    pub fn controller(&self) -> ModelController {
        self.controller.clone()
    }

    pub fn asset(&self) -> &Arc<GlbAsset> {
        &self.asset
    }

    pub fn set_pose(&mut self, pose: BodyTransform) {
        self.controller.set_pose(pose);
    }

    pub fn pose(&self) -> BodyTransform {
        self.controller.pose()
    }

    pub fn set_joints(&mut self, joints: JointValues) {
        self.controller.set_joints(joints);
    }

    pub fn set_joint(&mut self, joint: JointName, value: f32) {
        self.controller.set_joint(joint, value);
    }

    pub fn set_yoke_pitch_offset(&mut self, meters: f32) {
        self.controller.set_yoke_pitch_offset(meters);
    }

    pub fn joints(&self) -> JointValues {
        self.controller.joints()
    }

    /// Binds a live panel atlas texture view and a map of mesh/node/material names to normalized
    /// `[u0, v0, u1, v1]` UV sub-rectangles for cockpit instrument faces.
    pub fn set_panel(&mut self, atlas: wgpu::TextureView, rects: BTreeMap<String, [f32; 4]>) {
        self.controller.set_panel(atlas, rects);
    }

    /// Clears any live panel atlas bound via [`Self::set_panel`].
    pub fn clear_panel(&mut self) {
        self.controller.clear_panel();
    }

    /// See [`ModelController::set_emission`].
    pub fn set_emission(&mut self, emission: Emission) {
        self.controller.set_emission(emission);
    }

    pub fn draw_count(&self) -> usize {
        self.draws.len()
    }

    fn rebuild_panel_bindings(&mut self, gpu: &Gpu, panel: Option<&PanelBinding>) {
        self.material_groups = self.base_material_groups.clone();
        for item in &mut self.draws {
            item.material_index = item.base_material_index;
        }
        let Some(panel) = panel else {
            return;
        };

        let fallback_mat = ModelMaterial::default();

        for item in &mut self.draws {
            let Some([u0, v0, u1, v1]) =
                lookup_panel_rect(&panel.rects, &item.node_name, &item.mesh_name, &item.material_name)
            else {
                continue;
            };
            let (u_min, u_max) = (u0.min(u1), u0.max(u1));
            let (v_min, v_max) = (v0.min(v1), v0.max(v1));
            let [p_u0, p_v0, p_u1, p_v1] = item.prim_uv_bounds;
            let already_in_rect =
                p_u0 >= u_min - 1e-3 && p_u1 <= u_max + 1e-3 && p_v0 >= v_min - 1e-3 && p_v1 <= v_max + 1e-3;
            let uv_remap = if already_in_rect {
                [0.0, 0.0, 1.0, 1.0]
            } else {
                [u_min, v_min, (u_max - u_min).max(0.0), (v_max - v_min).max(0.0)]
            };

            // The shader insets this by half a texel of the level it samples.
            let uv_clamp_rect = [u_min, v_min, u_max, v_max];

            let base_mat = self.asset.materials.get(item.base_material_index).unwrap_or(&fallback_mat);
            let uniform = MaterialUniform {
                base_color_factor: [1.0, 1.0, 1.0, 1.0],
                emissive_metallic: [
                    base_mat.emissive_factor[0],
                    base_mat.emissive_factor[1],
                    base_mat.emissive_factor[2],
                    0.0,
                ],
                roughness_normal_occ_cutoff: [
                    base_mat.roughness_factor,
                    base_mat.normal_scale,
                    base_mat.occlusion_strength,
                    base_mat.alpha_cutoff,
                ],
                flags: [AlphaMode::Opaque as u32, u32::from(base_mat.double_sided), 1, 0],
                uv_remap,
                uv_clamp_rect,
            };

            let uniform_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&item.mesh_name),
                size: size_of::<MaterialUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));

            let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&item.mesh_name),
                layout: &self.material_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: uniform_buffer.as_entire_binding() },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.clamp_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&panel.atlas),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&self.white_linear),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&self.white_linear),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&self.flat_normal),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::TextureView(&self.white_srgb),
                    },
                ],
            });

            let override_index = self.material_groups.len();
            self.material_groups.push(bind_group);
            item.material_index = override_index;
        }
    }
}

/// The model's pipelines, all from one module.
#[derive(Clone)]
struct Pipelines {
    gbuffer: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    /// Glass, over the lit frame in the transparent pass.
    glass: wgpu::RenderPipeline,
    /// The spinning propeller's disc, in the transparent pass.
    disc: wgpu::RenderPipeline,
}

fn pipelines(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    shadow_layout: &wgpu::PipelineLayout,
    glass_layout: &wgpu::PipelineLayout,
    source: &str,
) -> Pipelines {
    PIPELINE_SETS.set(PIPELINE_SETS.get() + 1);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vfs-model gbuffer shader"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let gbuffer = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vfs-model gbuffer pipeline"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<ModelVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3,
                    1 => Float32x3,
                    2 => Float32x2,
                    3 => Float32x4
                ],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &gbuffer_targets(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(depth_state()),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    // The same vertices into the sun's shadow map: depth only, both faces, biased by slope so
    // a lit surface doesn't shadow itself.
    let shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vfs-model shadow pipeline"),
        layout: Some(shadow_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_shadow"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<ModelVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3],
            })],
        },
        fragment: None,
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: SHADOW_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });

    let glass = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vfs-model glass pipeline"),
        layout: Some(glass_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<ModelVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3,
                    1 => Float32x3,
                    2 => Float32x2,
                    3 => Float32x4
                ],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_glass"),
            compilation_options: Default::default(),
            targets: &[Some(transparent_target())],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(transparent_depth_state()),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    let disc = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vfs-model propeller disc pipeline"),
        layout: Some(glass_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<ModelVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3,
                    1 => Float32x3,
                    2 => Float32x2,
                    3 => Float32x4
                ],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_disc"),
            compilation_options: Default::default(),
            targets: &[Some(transparent_target())],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(transparent_depth_state()),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    Pipelines { gbuffer, shadow, glass, disc }
}

impl GeometryPass for AircraftModelPass {
    fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipelines.refresh(gpu, reloads);
    }

    fn prepare(&mut self, gpu: &Gpu, view: &FrameView) {
        if let Some((generation, next_asset)) = self.controller.take_pending_upload() {
            match GpuModelResources::try_build(
                gpu,
                &self.material_layout,
                &self.draw_layout,
                &self.sampler,
                &self.white_srgb,
                &self.white_linear,
                &self.flat_normal,
                self.draw_stride,
                &next_asset,
            ) {
                Ok(resources) => {
                    let status = ModelStatus::Ready {
                        name: next_asset.name.clone(),
                        triangles: next_asset.total_triangles(),
                        missing_joints: next_asset.missing_joints(),
                    };
                    if self.controller.finish_upload(generation, status) {
                        self.controller.show_asset(Arc::clone(&next_asset));
                        self.asset = next_asset;
                        self.base_material_groups = resources.base_material_groups;
                        self.material_groups = self.base_material_groups.clone();
                        self.applied_panel_generation = 0;
                        self.applied_emission_generation = None;
                        self.draw_uniform_buffer = resources.draw_uniform_buffer;
                        self.draw_bind_group = resources.draw_bind_group;
                        self.draws = resources.draws;
                        self.disc = resources.disc;
                        self.static_shadow = resources.static_shadow;
                        self.use_static_shadow_batch = false;
                        self.cascade_hits = [false; 3];
                        self.applied_visibility_generation = None;
                        self.upload_scratch = resources.upload_scratch;
                        self.prev_node_matrices = None;
                    }
                }
                Err(error) => {
                    self.controller.finish_upload(generation, ModelStatus::Failed(error.to_string()));
                }
            }
        }

        let (panel_gen, panel_binding) = self.controller.panel_snapshot();
        if panel_gen != self.applied_panel_generation {
            self.rebuild_panel_bindings(gpu, panel_binding.as_ref());
            self.applied_panel_generation = panel_gen;
        }
        let (emission_gen, emission) = self.controller.emission_snapshot();
        if self.applied_emission_generation != Some(emission_gen)
            || self.draw_emission.len() != self.draws.len()
        {
            self.draw_emission = self
                .draws
                .iter()
                .map(|item| emission.of(&item.node_name, &item.mesh_name, &item.material_name))
                .collect();
            self.applied_emission_generation = Some(emission_gen);
        }

        let (visibility_gen, visibility) = self.controller.visibility_snapshot();
        if self.applied_visibility_generation != Some(visibility_gen) {
            let draws = self.draws.iter().map(|item| (item.node_index, item.base_material_index));
            self.shown = shown_draws(&self.asset, draws, &visibility);
            self.drawn = visibility.drawn;
            self.applied_visibility_generation = Some(visibility_gen);
        }

        self.glass_order.clear();
        if self.draws.is_empty() {
            self.use_static_shadow_batch = false;
            self.cascade_hits = [false; 3];
            return;
        }
        let curr_pose = self.controller.pose();
        let curr_joints = self.controller.joints();
        let curr_nodes = self.asset.evaluate_node_matrices(&curr_joints);

        let prev_pose = self.prev_pose.unwrap_or(curr_pose);
        let prev_nodes = self.prev_node_matrices.as_deref().unwrap_or(&curr_nodes);

        // Both current and previous model-to-ECEF matrices subtract `view.eye_ecef` in f64 first,
        // because `view.prev_view_proj` in `vfs-render` is already rebased to `view.eye_ecef`.
        let curr_model_to_cam = curr_pose.model_to_camera_ecef(view.eye_ecef);
        let prev_model_to_cam = prev_pose.model_to_camera_ecef(view.eye_ecef);

        let rain = self.controller.windshield_rain();
        let rain_drying = self.controller.windshield_drying();
        let dt = if view.dt.is_finite() { view.dt.clamp(0.0, 0.25) } else { 0.0 };
        if rain.enabled {
            self.rain_clock = (self.rain_clock + dt).rem_euclid(600.0);
        }
        let rain_mode = if !rain.enabled {
            0.0
        } else if rain.drops_only {
            2.0
        } else {
            1.0
        };

        let stride = self.draw_stride as usize;
        let elem_len = size_of::<DrawUniform>();
        for (idx, item) in self.draws.iter_mut().enumerate() {
            let curr_world = curr_model_to_cam * curr_nodes[item.node_index];
            let prev_world = prev_model_to_cam * prev_nodes[item.node_index];
            let upper3 = Mat3::from_mat4(curr_world);
            let normal_mat3 =
                if upper3.determinant().abs() > 1e-8 { upper3.inverse().transpose() } else { upper3 };
            let normal_matrix = Mat4::from_mat3(normal_mat3);
            let is_glass = self
                .asset
                .materials
                .get(item.base_material_index)
                .is_some_and(|m| m.alpha_mode == AlphaMode::Blend);
            let base_emission = self.draw_emission.get(idx).copied().unwrap_or([0.0; 4]);
            if is_glass {
                for (pane_idx, pane) in item.panes.iter_mut().enumerate() {
                    let vel = if rain.enabled { pane.rain_velocity(rain) } else { [0.0; 2] };
                    if rain.enabled {
                        // Wrap modulo 64 m (exact integer multiple of 16, 24, 48 cells/m) so wraps
                        // never pop.
                        pane.rain_disp[0] = (pane.rain_disp[0] + vel[0] * dt).rem_euclid(64.0);
                        pane.rain_disp[1] = (pane.rain_disp[1] + vel[1] * dt).rem_euclid(64.0);
                    }
                    let mut emission = base_emission;
                    emission[3] = rain_mode;
                    let uniform = DrawUniform {
                        curr_world: curr_world.to_cols_array_2d(),
                        prev_world: prev_world.to_cols_array_2d(),
                        normal_matrix: normal_matrix.to_cols_array_2d(),
                        emission,
                        rain_e1: [pane.e1.x, pane.e1.y, pane.e1.z, vel[0]],
                        rain_e2: [pane.e2.x, pane.e2.y, pane.e2.z, vel[1]],
                        rain_state: [
                            pane.rain_disp[0],
                            pane.rain_disp[1],
                            self.rain_clock,
                            ((idx * 13 + pane_idx * 7) % 97) as f32 * 0.0103,
                        ],
                        rain_wrap: [pane.wrap[0], pane.wrap[1], pane.wrap[2], rain_drying],
                    };
                    let byte_offset = (pane.uniform_slot as usize) * stride;
                    if let Some(slot) = self.upload_scratch.get_mut(byte_offset..byte_offset + elem_len) {
                        slot.copy_from_slice(bytemuck::bytes_of(&uniform));
                    }
                }
            } else {
                let uniform = DrawUniform {
                    curr_world: curr_world.to_cols_array_2d(),
                    prev_world: prev_world.to_cols_array_2d(),
                    normal_matrix: normal_matrix.to_cols_array_2d(),
                    emission: base_emission,
                    rain_e1: [0.0; 4],
                    rain_e2: [0.0; 4],
                    rain_state: [0.0; 4],
                    rain_wrap: [0.0, 0.0, 0.0, if self.outdoors { 1.0 } else { 0.0 }],
                };
                let byte_offset = idx * stride;
                self.upload_scratch[byte_offset..byte_offset + elem_len]
                    .copy_from_slice(bytemuck::bytes_of(&uniform));
            }
        }

        let glass: Vec<((usize, usize), Vec3)> = self
            .draws
            .iter()
            .enumerate()
            .filter(|(_, item)| self.glass(item))
            .flat_map(|(idx, item)| {
                let world = curr_model_to_cam * curr_nodes[item.node_index];
                item.panes
                    .iter()
                    .enumerate()
                    .map(move |(pane, p)| ((idx, pane), world.transform_point3(p.centre)))
            })
            .collect();
        self.glass_order = back_to_front(glass);

        self.blur = self.controller.propeller_blur();
        self.use_static_shadow_batch = self.static_shadow.as_ref().is_some_and(|batch| {
            batch.draw_indices.iter().all(|&idx| {
                self.shown.get(idx).copied().unwrap_or(true)
                    && !self.blurred(idx)
                    && curr_nodes[self.draws[idx].node_index] == Mat4::IDENTITY
            })
        });
        self.cascade_hits = if self.terrain_shadows && self.drawn {
            if let Some(cascades) = view.cascades {
                let (mut world_min, mut world_max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
                let mut has_casters = false;
                for (idx, item) in self.draws.iter().enumerate() {
                    if !self.shown.get(idx).copied().unwrap_or(true) || self.glass(item) || self.blurred(idx)
                    {
                        continue;
                    }
                    let curr_world = curr_model_to_cam * curr_nodes[item.node_index];
                    expand_transformed_aabb(
                        &mut world_min,
                        &mut world_max,
                        curr_world,
                        item.local_min,
                        item.local_max,
                    );
                    has_casters = true;
                }
                if has_casters && world_min.is_finite() && world_max.is_finite() {
                    let centre = (world_min + world_max) * 0.5;
                    let radius = (world_max - centre).length() + 1e-3;
                    [0, 1, 2].map(|i| cascades.touches(i, centre, radius))
                } else {
                    [false; 3]
                }
            } else {
                [false; 3]
            }
        } else {
            [false; 3]
        };
        if let Some(disc) = &self.disc {
            let byte_offset = self.draws.len() * stride;
            let world = curr_model_to_cam * curr_nodes[disc.node];
            let upper = Mat3::from_mat4(world);
            let normal = if upper.determinant().abs() > 1e-8 { upper.inverse().transpose() } else { upper };
            let uniform = DrawUniform {
                curr_world: world.to_cols_array_2d(),
                prev_world: (prev_model_to_cam * prev_nodes[disc.node]).to_cols_array_2d(),
                normal_matrix: Mat4::from_mat3(normal).to_cols_array_2d(),
                emission: [0.0, 0.0, self.blur, 0.0],
                rain_e1: [0.0; 4],
                rain_e2: [0.0; 4],
                rain_state: [0.0; 4],
                rain_wrap: [0.0; 4],
            };
            if let Some(slot) = self.upload_scratch.get_mut(byte_offset..byte_offset + elem_len) {
                slot.copy_from_slice(bytemuck::bytes_of(&uniform));
            }
        }
        gpu.queue.write_buffer(&self.draw_uniform_buffer, 0, &self.upload_scratch);
        self.prev_pose = Some(curr_pose);
        self.prev_node_matrices = Some(curr_nodes);
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.draws.is_empty() || !self.drawn {
            return;
        }
        pass.set_pipeline(&self.pipelines.gbuffer);
        let mut bound_material: Option<usize> = None;
        for (idx, item) in self.draws.iter().enumerate() {
            if !self.shown.get(idx).copied().unwrap_or(true) || self.glass(item) || self.blurred(idx) {
                continue;
            }
            if bound_material != Some(item.material_index) {
                pass.set_bind_group(1, &self.material_groups[item.material_index], &[]);
                bound_material = Some(item.material_index);
            }
            let dynamic_offset = (idx as u32) * self.draw_stride;
            pass.set_bind_group(2, &self.draw_bind_group, &[dynamic_offset]);
            pass.set_vertex_buffer(0, item.vertex_buffer.slice(..));
            pass.set_index_buffer(item.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..item.index_count, 0, 0..1);
        }
    }

    /// Whatever is drawn casts: from inside, the cockpit and the exterior parts seen from it (the
    /// wing, struts and tail), so the cabin roof and wing shade the panel; from outside, the
    /// whole aircraft. Masked texels still cast, as the depth-only pipeline has no fragment stage.
    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>, target: vfs_render::ShadowTarget) {
        let matches_target = if self.terrain_shadows {
            matches!(target, vfs_render::ShadowTarget::Terrain(_))
        } else {
            target == vfs_render::ShadowTarget::Aircraft
        };
        if self.draws.is_empty() || !self.drawn || !matches_target {
            return;
        }
        if let vfs_render::ShadowTarget::Terrain(cascade) = target
            && !self.cascade_hits.get(cascade as usize).copied().unwrap_or(false)
        {
            return;
        }
        pass.set_pipeline(&self.pipelines.shadow);
        let static_batch = self.use_static_shadow_batch.then_some(self.static_shadow.as_ref()).flatten();
        if let Some(batch) = static_batch {
            pass.set_bind_group(2, &self.draw_bind_group, &[(batch.uniform_slot as u32) * self.draw_stride]);
            pass.set_vertex_buffer(0, batch.vertex_buffer.slice(..));
            pass.set_index_buffer(batch.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..batch.index_count, 0, 0..1);
        }
        for (idx, item) in self.draws.iter().enumerate() {
            if static_batch.is_some_and(|b| b.is_member[idx]) {
                continue;
            }
            // Glass lets the sun through.
            if !self.shown.get(idx).copied().unwrap_or(true) || self.glass(item) || self.blurred(idx) {
                continue;
            }
            pass.set_bind_group(2, &self.draw_bind_group, &[(idx as u32) * self.draw_stride]);
            pass.set_vertex_buffer(0, item.vertex_buffer.slice(..));
            pass.set_index_buffer(item.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..item.index_count, 0, 0..1);
        }
    }

    /// Glass: the sky and sun reflected at a Fresnel angle, and the tint dimming what's behind.
    /// Panes blend farthest first, sorted by the middle of their bounds each frame, so where they
    /// overlap on screen the nearer one is laid over the farther whatever the asset's order. A
    /// primitive holding several disconnected panes sorts each one.
    fn draw_transparent(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.draws.is_empty() || !self.drawn {
            return;
        }
        pass.set_pipeline(&self.pipelines.glass);
        let mut bound = None;
        for &(idx, pane) in &self.glass_order {
            let (Some(item), Some(pane)) =
                (self.draws.get(idx), self.draws.get(idx).and_then(|d| d.panes.get(pane)))
            else {
                continue;
            };
            if !self.shown.get(idx).copied().unwrap_or(true) {
                continue;
            }
            if bound != Some(idx) {
                pass.set_bind_group(1, &self.material_groups[item.material_index], &[]);
                pass.set_vertex_buffer(0, item.vertex_buffer.slice(..));
                pass.set_index_buffer(item.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                bound = Some(idx);
            }
            pass.set_bind_group(2, &self.draw_bind_group, &[pane.uniform_slot * self.draw_stride]);
            pass.draw_indexed(pane.indices.clone(), 0, 0..1);
        }
        // The blur disc, wherever the blades it stands in for are shown.
        if let (Some(disc), Some(group)) = (&self.disc, self.material_groups.first())
            && self.blur > 1e-3
            && disc.blades.iter().zip(&self.shown).any(|(blade, shown)| *blade && *shown)
        {
            pass.set_pipeline(&self.pipelines.disc);
            pass.set_bind_group(1, group, &[]);
            pass.set_bind_group(2, &self.draw_bind_group, &[(self.draws.len() as u32) * self.draw_stride]);
            pass.set_vertex_buffer(0, disc.vertex_buffer.slice(..));
            pass.set_index_buffer(disc.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..disc.index_count, 0, 0..1);
        }
    }
}

impl AircraftModelPass {
    fn glass(&self, item: &GpuDrawItem) -> bool {
        self.asset.materials.get(item.base_material_index).is_some_and(|m| m.alpha_mode == AlphaMode::Blend)
    }

    /// Whether draw `idx` is a blade the fully blurred disc has replaced.
    fn blurred(&self, idx: usize) -> bool {
        self.blur >= 0.999
            && self.disc.as_ref().is_some_and(|disc| disc.blades.get(idx).copied().unwrap_or(false))
    }
}

fn texture_layout_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn upload_solid_texture(
    gpu: &Gpu,
    label: &str,
    rgba: [u8; 4],
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    upload_rgba_texture(gpu, label, 1, 1, &rgba, format)
}

fn upload_rgba_texture(
    gpu: &Gpu,
    label: &str,
    width: u32,
    height: u32,
    rgba8: &[u8],
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let size = wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba8,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

#[allow(clippy::too_many_arguments)]
fn build_material_bind_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    mat: &ModelMaterial,
    images: &[DecodedImage],
    srgb_views: &mut [Option<wgpu::TextureView>],
    linear_views: &mut [Option<wgpu::TextureView>],
    white_srgb: &wgpu::TextureView,
    white_linear: &wgpu::TextureView,
    flat_normal: &wgpu::TextureView,
) -> wgpu::BindGroup {
    let get_srgb = |img_idx: Option<usize>, cache: &mut [Option<wgpu::TextureView>]| -> wgpu::TextureView {
        let Some(idx) = img_idx else {
            return white_srgb.clone();
        };
        if let Some(view) = &cache[idx] {
            return view.clone();
        }
        let img = &images[idx];
        let view = upload_rgba_texture(
            gpu,
            &img.name,
            img.width,
            img.height,
            &img.rgba8,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        );
        cache[idx] = Some(view.clone());
        view
    };

    let get_linear = |img_idx: Option<usize>,
                      fallback: &wgpu::TextureView,
                      cache: &mut [Option<wgpu::TextureView>]|
     -> wgpu::TextureView {
        let Some(idx) = img_idx else {
            return fallback.clone();
        };
        if let Some(view) = &cache[idx] {
            return view.clone();
        }
        let img = &images[idx];
        let view = upload_rgba_texture(
            gpu,
            &img.name,
            img.width,
            img.height,
            &img.rgba8,
            wgpu::TextureFormat::Rgba8Unorm,
        );
        cache[idx] = Some(view.clone());
        view
    };

    let base_view = get_srgb(mat.base_color_image, srgb_views);
    let mr_view = get_linear(mat.metallic_roughness_image, white_linear, linear_views);
    let occ_view = get_linear(mat.occlusion_image, white_linear, linear_views);
    let norm_view = get_linear(mat.normal_image, flat_normal, linear_views);
    let emissive_view = get_srgb(mat.emissive_image, srgb_views);

    let uniform = MaterialUniform {
        base_color_factor: mat.base_color_factor,
        emissive_metallic: [
            mat.emissive_factor[0],
            mat.emissive_factor[1],
            mat.emissive_factor[2],
            mat.metallic_factor,
        ],
        roughness_normal_occ_cutoff: [
            mat.roughness_factor,
            mat.normal_scale,
            mat.occlusion_strength,
            mat.alpha_cutoff,
        ],
        flags: [mat.alpha_mode as u32, u32::from(mat.double_sided), 0, 0],
        uv_remap: [0.0, 0.0, 1.0, 1.0],
        uv_clamp_rect: [0.0, 0.0, 1.0, 1.0],
    };

    let uniform_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(&mat.name),
        size: size_of::<MaterialUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));

    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(&mat.name),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&base_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&mr_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&occ_view) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&norm_view) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&emissive_view) },
        ],
    })
}

#[cfg(test)]
mod emission_tests {
    use super::*;

    /// Shader hot reload looks for the shader where it was embedded from.
    #[test]
    fn hot_reload_finds_the_shader_it_was_built_from() {
        assert_eq!(std::fs::read_to_string(MODEL_WGSL.path).unwrap(), MODEL_WGSL.text);
    }

    #[test]
    fn the_longest_lamp_prefix_wins_and_unnamed_lamps_take_the_rest() {
        let mut e = Emission::dark();
        e.lamps.insert("light_".to_owned(), 100.0);
        e.lamps.insert("light_strobe".to_owned(), 40_000.0);
        e.other_lamps = 7.0;
        let units = |node: &str, mesh: &str| e.of(node, mesh, "mat_x")[0] * NITS_PER_UNIT;
        assert_eq!(units("light_strobe_tail", "light_strobe_tail_mesh"), 40_000.0);
        assert_eq!(units("light_nav_left", "light_nav_left_mesh"), 100.0);
        assert_eq!(units("wing_root", "light_strobe_left_mesh"), 40_000.0, "a mesh name matches too");
        assert_eq!(units("cowling", "cowling_mesh"), 7.0);
    }

    #[test]
    fn faces_are_found_like_panel_rects_and_converted_to_frame_units() {
        let mut e = Emission::dark();
        e.faces.insert("gauge_face_asi".to_owned(), 128.0);
        assert!((e.of("gauge_face_asi", "gauge_face_asi_mesh", "mat_gauge")[1] - 0.001).abs() < 1e-9);
        assert_eq!(e.of("other", "gauge_face_asi_mesh", "mat_gauge")[1], 128.0 / NITS_PER_UNIT);
        assert_eq!(e.of("yoke", "yoke_mesh", "mat_yoke")[1], 0.0);
        assert_eq!(
            Emission::default().of("yoke", "yoke_mesh", "mat_yoke")[0],
            AUTHORED_LAMP_NITS / NITS_PER_UNIT
        );
    }

    /// Wetting is instant; once rain stops wetness falls monotonically, sheds in seconds at
    /// approach/cruise speed while lingering for minutes parked, responds to prop slipstream,
    /// reaches exact zero in finite time, and stays finite under non-finite inputs.
    #[test]
    fn windshield_wetness_wets_instantly_dries_faster_in_flight_and_reaches_exact_zero() {
        let mut dry = WindshieldWetness::default();
        assert_eq!(dry.level(), 0.0);
        for _ in 0..60 {
            assert_eq!(dry.step(0.0, 45.0, 12.0, 1.0 / 60.0), 0.0);
        }

        // Instant wetting even on a zero-dt first frame (no history).
        let mut wet = WindshieldWetness::default();
        assert_eq!(wet.step(0.85, 0.0, 0.0, 0.0), 0.85);
        assert_eq!(wet.level(), 0.85);
        assert_eq!(wet.drying(0.85), 0.0, "steady rain must report drying == 0");
        assert_eq!(wet.drying(1.0), 0.0, "heavier rain must report drying == 0");
        assert_eq!(wet.drying(0.0), 1.0, "stopped rain reports drying == 1");
        let partial = wet.drying(0.425);
        assert!((partial - 0.5).abs() < 1e-5, "half easing reports drying ~0.5: {partial}");

        // Time constants: minutes parked, intermediate under prop wash, seconds in flight.
        let tau_parked = WindshieldWetness::tau_seconds(0.0, 0.0);
        let tau_prop = WindshieldWetness::tau_seconds(0.0, 12.0);
        let tau_approach = WindshieldWetness::tau_seconds(33.4, 6.0);
        let tau_cruise = WindshieldWetness::tau_seconds(50.0, 12.0);
        assert!(tau_parked >= 120.0, "parked tau should be minutes: {tau_parked}");
        assert!(tau_prop > 10.0 && tau_prop < tau_parked * 0.5, "prop wash tau: {tau_prop}");
        assert!(tau_approach > 1.0 && tau_approach < 4.0, "approach tau: {tau_approach}");
        assert!(tau_cruise <= tau_approach && tau_cruise >= 1.0, "cruise tau: {tau_cruise}");

        // Rain stops (0.85 -> 0.0): strictly monotonic decay across parked, prop-wash, approach, cruise.
        let (mut parked, mut prop, mut approach, mut cruise) = (wet, wet, wet, wet);
        let mut prev_cruise = cruise.level();
        for _ in 0..(12 * 60) {
            let next_cruise = cruise.step(0.0, 50.0, 12.0, 1.0 / 60.0);
            assert!(next_cruise <= prev_cruise, "cruise wetness must fall monotonically");
            if prev_cruise > 0.0 {
                assert!(next_cruise < prev_cruise, "cruise wetness must keep decreasing while > 0");
            }
            prev_cruise = next_cruise;
            approach.step(0.0, 33.4, 6.0, 1.0 / 60.0);
            prop.step(0.0, 0.0, 12.0, 1.0 / 60.0);
            parked.step(0.0, 0.0, 0.0, 1.0 / 60.0);
        }
        // By 12 s: cruise is exact 0; approach is nearly clear; prop wash is still wet; parked is barely changed.
        assert_eq!(cruise.level(), 0.0, "cruise dried to exact zero by 12 s");
        assert_eq!(cruise.drying(0.0), 0.0, "fully dry glass reports drying == 0");
        assert!(approach.level() < 0.02, "approach nearly clear by 12 s: {}", approach.level());
        assert!(
            prop.level() > 0.3 && prop.level() < parked.level() - 0.15,
            "prop wash dries faster than parked: prop={} parked={}",
            prop.level(),
            parked.level()
        );
        assert!(parked.level() > 0.7, "parked stays wet at 12 s: {}", parked.level());

        // Approach reaches exact 0 within 20 s.
        for _ in 0..(8 * 60) {
            approach.step(0.0, 33.4, 6.0, 1.0 / 60.0);
        }
        assert_eq!(approach.level(), 0.0, "approach dried to exact zero by 20 s");

        // Parked stays visibly wet past 2 minutes, and reaches exact 0 in finite time.
        for _ in 0..(108 * 4) {
            parked.step(0.0, 0.0, 0.0, 0.25);
        }
        assert!(parked.level() > 0.25, "parked still visibly wet at 2 min: {}", parked.level());
        for _ in 0..(900 * 4) {
            parked.step(0.0, 0.0, 0.0, 0.25);
        }
        assert_eq!(parked.level(), 0.0, "parked dried to exact zero in finite time");

        // NaN / negative / huge dt safety.
        let mut wild = WindshieldWetness::default();
        wild.set_level(f32::NAN);
        assert_eq!(wild.level(), 0.0);
        assert!(wild.step(f32::NAN, f32::INFINITY, -5.0, f32::NAN).is_finite());
        assert!((0.0..=1.0).contains(&wild.step(5.0, 100.0, 20.0, 10.0)));
        assert_eq!(wild.drying(f32::NAN), 1.0);
    }

    #[test]
    fn transformed_aabb_conservatively_encloses_rotated_and_scaled_vertices() {
        let local_min = Vec3::new(-4.0, -1.5, -2.0);
        let local_max = Vec3::new(6.0, 3.5, 5.0);
        let world = Mat4::from_scale_rotation_translation(
            Vec3::new(1.5, 0.75, 2.25),
            glam::Quat::from_euler(glam::EulerRot::YXZ, 0.7, -0.35, 0.25),
            Vec3::new(120.0, -45.0, 310.0),
        );
        let (mut world_min, mut world_max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        expand_transformed_aabb(&mut world_min, &mut world_max, world, local_min, local_max);
        let centre = (world_min + world_max) * 0.5;
        let radius = (world_max - centre).length() + 1e-3;

        for ix in 0..=4 {
            for iy in 0..=4 {
                for iz in 0..=4 {
                    let f = Vec3::new(ix as f32 / 4.0, iy as f32 / 4.0, iz as f32 / 4.0);
                    let p = world.transform_point3(local_min + (local_max - local_min) * f);
                    assert!(
                        p.distance(centre) <= radius,
                        "transformed point {p} outside sphere ({centre}, {radius})"
                    );
                }
            }
        }
    }

    #[test]
    fn static_identity_node_predicate_rejects_non_identity_and_jointed_nodes() {
        use crate::glb::{ModelNode, NodeJoint};
        use crate::joints::{JointKind, JointName};
        let base = ModelNode {
            name: "wall".to_owned(),
            parent: None,
            children: Vec::new(),
            mesh_index: Some(0),
            base_translation: Vec3::ZERO,
            base_rotation: glam::Quat::IDENTITY,
            base_scale: Vec3::ONE,
            joint: None,
        };
        assert!(is_static_identity_node(&base));
        assert!(!is_static_identity_node(&ModelNode { parent: Some(0), ..base.clone() }));
        assert!(!is_static_identity_node(&ModelNode { base_translation: Vec3::X, ..base.clone() }));
        assert!(!is_static_identity_node(&ModelNode {
            base_rotation: glam::Quat::from_rotation_y(0.1),
            ..base.clone()
        }));
        assert!(!is_static_identity_node(&ModelNode { base_scale: Vec3::splat(2.0), ..base.clone() }));
        assert!(!is_static_identity_node(&ModelNode {
            joint: Some(NodeJoint { name: JointName::Rudder, axis: Vec3::Y, kind: JointKind::Revolute }),
            ..base
        }));
    }
}
