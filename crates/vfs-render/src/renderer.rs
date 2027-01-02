//! One frame: atmosphere tables, geometry into the G-buffer, a deferred resolve that lights it and
//! draws the sky, then tone mapping to the display.

use glam::camera::rh::{proj::directx::perspective_infinite_reverse, view::look_to_mat4};
use glam::{DVec3, Mat4, Vec3, Vec4};
use vfs_core::geodesy::{from_ecef, ned_basis};

use crate::atmosphere::{
    ATMOSPHERE, Atmosphere, bind_group, linear_sampler, pipeline_layout, sampler_entry, texture_entry,
    texture_entry_dim, uniform_entry,
};
use crate::clouds::{CLOUD_SHADOW, CloudAbove, CloudLayer, CloudShadowMap, Clouds, HAZE_LIGHT};
use crate::forward_light::ForwardLight;
use crate::frame::{
    CascadeViews, FOG_WGSL, FrameView, GeometryPass, OverlayPass, Targets, VIEW_WGSL, ViewUniform,
};
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader, Source};
use crate::lamps::{Lamp, LampsUniform};
use crate::occlusion::{AmbientOcclusion, OcclusionView};
use crate::post::{Exposure, Post};
use crate::precipitation::{Precipitation, PrecipitationView};
use crate::reflections::Reflections;
use crate::shadow::{AircraftShadow, CASCADE_SPLITS, CascadeShadow, ShadowFocus, ShadowTarget, cascade};
use crate::snow_map::{SnowGrid, SnowMap, view_group};
use crate::stand_in::StandIn;
use crate::stars::Stars;
use crate::taa::{JUMP_M, Temporal, halton};
use crate::timing::Timer;

const LIGHTING: Shader = crate::shader!("shaders/lighting.wgsl");
const TONEMAP: Shader = crate::shader!("shaders/tonemap.wgsl");

/// Linear HDR colour for every pass before tone mapping.
pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The frame's pre-exposure rises this many stops from dusk to night, from the sun on the horizon
/// to `PRE_EXPOSURE_NIGHT_DEG` under it.
const PRE_EXPOSURE_STOPS: f32 = 7.0;
const PRE_EXPOSURE_NIGHT_DEG: f32 = 12.0;

/// What every pass multiplies the radiance it writes into the HDR frame by, with the sun's
/// elevation's sine `sun_rise` at the eye; the exposure and tone map divide it out, and the
/// temporal pass brings its history to it. Half floats lose the least step of their precision
/// below 6.1e-5 of the frame's unit, 7.8 cd/m², and hold nothing under 6e-8 of it, 0.0076
/// cd/m²: a night's streets and the cloud over a town lie there. So by day it is 1, and frames
/// are as they were; after dusk it rises smoothly to 128, which keeps a dark-adapted eye's
/// middle grey (-20 EV) at full precision, and a lamp's core, a few million cd/m², far under the
/// largest half float. Set by the sun, not the exposure the GPU settles on, so frames don't
/// depend on when a readback lands.
pub(crate) fn pre_exposure(sun_rise: f32) -> f32 {
    let t = (-sun_rise / PRE_EXPOSURE_NIGHT_DEG.to_radians().sin()).clamp(0.0, 1.0);
    (PRE_EXPOSURE_STOPS * t * t * (3.0 - 2.0 * t)).exp2()
}
pub(crate) const NEAR_PLANE_M: f32 = 0.05;
/// The smallest render scale: below half the output's size, eight jitter positions leave output
/// pixels sampled too rarely to stay sharp.
pub const MIN_RENDER_SCALE: f32 = 0.5;

/// What a frame needs from the simulation and camera. Directions are unit vectors in ECEF axes.
#[derive(Clone, Copy, Debug)]
pub struct FrameInputs {
    pub eye_ecef: DVec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub fov_y: f32,
    /// Toward the sun.
    pub sun: Vec3,
    pub exposure: Exposure,
    /// Seconds since the last frame, for exposure adaptation. Large values adapt at once.
    pub dt: f32,
}

/// Fraction of the final image taken from the bloom chain.
const BLOOM_STRENGTH: f32 = 0.03;
/// Contrast-adaptive sharpening of an upscaled frame: this much at any scale below 1, and
/// [`SHARPENING_PER_SCALE`] more per unit of scale given up, so 0.5 at a scale of 0.75 and 0.6 at
/// 0.5. Chosen so a moving KJAC approach comes closer to full size's detail at both without
/// passing it. At full size there is none.
const SHARPENING: f32 = 0.4;
const SHARPENING_PER_SCALE: f32 = 0.4;

/// A place among a renderer's passes whose own passes can change ([`Renderer::fill_slot`]). They're
/// drawn after the passes added before it and ahead of those added after, whenever they come:
/// glass blends in the order it's drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PassSlot(usize);

pub struct Renderer {
    targets: Targets,
    atmosphere: Atmosphere,
    view_buffer: wgpu::Buffer,
    view_layout: wgpu::BindGroupLayout,
    view_group: wgpu::BindGroup,
    /// The day's snow map, bound beside the view uniform.
    snow_map: SnowMap,
    /// A snow map to put in place at the next frame (`set_snow_map`), or to take away.
    snow_pending: Option<Option<SnowGrid>>,
    lighting_pipeline: Hot<wgpu::RenderPipeline>,
    lighting_inputs: wgpu::BindGroup,
    lamps_buffer: wgpu::Buffer,
    lamps: Vec<Lamp>,
    lighting_targets_layout: wgpu::BindGroupLayout,
    lighting_targets: wgpu::BindGroup,
    /// The G-buffer as the passes' lamp light reads it (`lamp_light_layout`).
    lamp_light_layout: wgpu::BindGroupLayout,
    lamp_light_group: wgpu::BindGroup,
    /// The G-buffer as the passes' decals read it (`decal_layout`), and their wet finish
    /// (`wet_decal_layout`).
    decal_layout: wgpu::BindGroupLayout,
    decal_group: wgpu::BindGroup,
    wet_decal_layout: wgpu::BindGroupLayout,
    wet_decal_group: wgpu::BindGroup,
    post: Post,
    tonemap_uniform: wgpu::Buffer,
    tonemap_sampler: wgpu::Sampler,
    tonemap_pipeline: Hot<wgpu::RenderPipeline>,
    tonemap_layout: wgpu::BindGroupLayout,
    tonemap_group: wgpu::BindGroup,
    /// In draw order, by slot: one a slot for `add_pass`'s, any number for `add_slot`'s.
    passes: Vec<Vec<Box<dyn GeometryPass>>>,
    /// Last frame's pre-exposure ([`pre_exposure`]).
    pre_exposure: f32,
    /// Whether the next frame starts the adapted exposure over ([`Renderer::restart`]).
    restart_exposure: bool,
    /// The serial of each pass's lamps' light going up, as the clouds last took it.
    uplight_serials: Vec<Option<u64>>,
    shadow: AircraftShadow,
    shadow_focus: Option<ShadowFocus>,
    cascades: CascadeShadow,
    /// How much sunlight gets through the cloud layer, drawn by the clouds before the resolve.
    cloud_shadow: CloudShadowMap,
    occlusion: AmbientOcclusion,
    reflections: Reflections,
    temporal: Temporal,
    clouds: Clouds,
    stars: Stars,
    precipitation: Precipitation,
    /// The Earth's turn from the stars, radians: Greenwich sidereal time.
    sidereal: f64,
    /// The moon's centre, ECEF metres.
    moon: Option<DVec3>,
    /// The low-visibility haze: extinction per metre past the clear atmosphere's, and its
    /// layer's top, metres above the ellipsoid.
    fog: (f32, f32),
    /// The transparent passes' light, under the cloud layer (forward_light.rs).
    forward_light: ForwardLight,
    forward_layout: wgpu::BindGroupLayout,
    forward_group: wgpu::BindGroup,
    /// The sub-pixel shift, NDC, last frame's projection had.
    jitter: glam::Vec2,
    fov_y: f32,
    overlays: Vec<Box<dyn OverlayPass>>,
    previous: Option<(DVec3, Mat4)>,
    frame: u64,
    timer: Timer,
    /// The size frames are drawn at; the scene renders at `scale` times it.
    output: (u32, u32),
    scale: f32,
    /// Below a scale of 1, the output-size HDR frame the temporal pass upscales into, which the
    /// post chain reads in place of `targets.hdr`.
    upscaled: Option<wgpu::Texture>,
    upscaled_view: Option<wgpu::TextureView>,
    /// Whether an upscaled frame is sharpened in the tone map; on by default.
    sharpen: bool,
    /// How wet paved surfaces are, 0 to 1, for the passes that show it.
    wetness: f32,
    /// Optional rain intensity on transparent surfaces (windshield glass), 0 to 1; when `None`,
    /// follows `precipitation.rain()` directly.
    surface_rain: Option<f32>,
    /// How much snow lies on the ground, 0 to 1, for the passes that show it.
    snow_cover: f32,
    /// The day of the year the ground shows, 0 to 365, or none for the photographs as they are.
    season: Option<f32>,
    /// The surface wind, ECEF axes, m/s, towards where it blows.
    surface_wind: Vec3,
    /// Seconds of frame time, wrapped every [`CLOCK_WRAP_S`].
    clock: f32,
    stand_in: StandIn,
}

/// The animation clock's cycle (`environment.w` in the view uniform): long enough that nothing
/// visibly repeats, short enough that an f32 keeps sub-millisecond steps.
pub const CLOCK_WRAP_S: f32 = 600.0;
/// The moon's mean radius, metres.
const MOON_RADIUS_M: f64 = 1_737_400.0;
/// The visibility the clear atmosphere already gives (its own Rayleigh and Mie scattering, by
/// eye), metres: reported visibility under it adds haze.
const CLEAR_VISIBILITY_M: f32 = 50_000.0;

impl Renderer {
    pub fn new(gpu: &Gpu, output_format: wgpu::TextureFormat, width: u32, height: u32) -> Self {
        let device = &gpu.device;
        let targets = Targets::new(gpu, width, height);
        let view_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view"),
            size: size_of::<ViewUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let atmosphere = Atmosphere::new(gpu, &view_buffer);
        let view_layout = crate::snow_map::view_layout(device);
        let snow_map = SnowMap::new(gpu);
        let view_group = view_group(gpu, &view_layout, &view_buffer, snow_map.view(), snow_map.sampler());

        let fragment = wgpu::ShaderStages::FRAGMENT;
        let lighting_inputs_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting inputs"),
            entries: &[
                uniform_entry(0, fragment),
                sampler_entry(1, fragment),
                texture_entry(2, fragment),
                texture_entry(3, fragment),
                sampler_entry(4, fragment),
                texture_entry_dim(5, fragment, wgpu::TextureViewDimension::D3),
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: fragment,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                uniform_entry(7, fragment),
            ],
        });
        let lamps_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lamps"),
            size: size_of::<LampsUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lut_sampler = linear_sampler(gpu, wgpu::AddressMode::ClampToEdge);
        let sky_view_sampler = linear_sampler(gpu, wgpu::AddressMode::Repeat);
        let lighting_inputs = bind_group(
            gpu,
            &lighting_inputs_layout,
            &[
                view_buffer.as_entire_binding(),
                wgpu::BindingResource::Sampler(&lut_sampler),
                wgpu::BindingResource::TextureView(&atmosphere.transmittance),
                wgpu::BindingResource::TextureView(&atmosphere.sky_view),
                wgpu::BindingResource::Sampler(&sky_view_sampler),
                wgpu::BindingResource::TextureView(&atmosphere.aerial),
                atmosphere.irradiance.as_entire_binding(),
                lamps_buffer.as_entire_binding(),
            ],
        );
        let lighting_targets_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting targets"),
            entries: &[
                texture_entry(0, fragment),
                texture_entry(1, fragment),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: fragment,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                texture_entry(3, fragment),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: fragment,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: fragment,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: fragment,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                texture_entry(7, fragment),
                uniform_entry(8, fragment),
                texture_entry(9, fragment),
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: fragment,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture_entry(11, fragment),
            ],
        });
        let shadow = AircraftShadow::new(gpu, &view_layout, &snow_map);
        let cascades = CascadeShadow::new(gpu, &view_layout, &snow_map);
        let cloud_shadow = CloudShadowMap::new(gpu);
        let occlusion = AmbientOcclusion::new(gpu, &targets, &view_buffer, NEAR_PLANE_M);
        let lighting_targets = lighting_targets_group(
            gpu,
            &lighting_targets_layout,
            &targets,
            &shadow,
            &cascades,
            &occlusion,
            &cloud_shadow,
        );
        let lamp_light_layout = crate::frame::lamp_light_layout(device);
        let lamp_light_group = lamp_light_group(gpu, &lamp_light_layout, &targets);
        let decal_layout = crate::frame::decal_layout(device);
        let decal_group = decal_group(gpu, &decal_layout, &targets);
        let wet_decal_layout = crate::frame::wet_decal_layout(device);
        let wet_decal_group = wet_decal_group(gpu, &wet_decal_layout, &targets);
        let lighting_pipeline = fullscreen_hot(
            gpu,
            "lighting",
            resolve_sources(),
            &[&lighting_inputs_layout, &lighting_targets_layout],
            HDR_FORMAT,
        );
        let reflections = Reflections::new(
            gpu,
            &targets,
            resolve_sources(),
            [&lighting_inputs_layout, &lighting_targets_layout],
        );

        let tonemap_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tonemap"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let tonemap_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tonemap"),
            entries: &[
                uniform_entry(0, fragment),
                texture_entry(1, fragment),
                texture_entry(2, fragment),
                sampler_entry(3, fragment),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: fragment,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let tonemap_pipeline =
            fullscreen_hot(gpu, "tonemap", vec![TONEMAP.into()], &[&tonemap_layout], output_format);
        let post = Post::new(gpu, &targets.hdr, targets.width, targets.height);
        let output = (targets.width, targets.height);
        let temporal = Temporal::new(gpu, &targets, output, &view_buffer, &post.exposure);
        let clouds = Clouds::new(gpu, &targets, &view_buffer, &atmosphere, &cloud_shadow);
        let stars = Stars::new(gpu, &view_layout, &atmosphere);
        let precipitation = Precipitation::new(gpu, &view_layout, &targets, &atmosphere, &cloud_shadow);
        let stand_in = StandIn::new(gpu, &targets);
        let forward_light = ForwardLight::new(gpu, &view_layout, &atmosphere, &cloud_shadow);
        let tonemap_sampler = linear_sampler(gpu, wgpu::AddressMode::ClampToEdge);
        let forward_layout = crate::frame::forward_layout(&gpu.device);
        let forward_group =
            forward_group(gpu, &forward_layout, &forward_light.buffer, &targets.lit, &tonemap_sampler);
        let tonemap_group =
            tonemap_group(gpu, &tonemap_layout, &tonemap_uniform, &tonemap_sampler, &targets.hdr, &post);

        Self {
            targets,
            atmosphere,
            view_buffer,
            view_layout,
            view_group,
            snow_map,
            snow_pending: None,
            lighting_pipeline,
            lighting_inputs,
            lamps_buffer,
            lamps: Vec::new(),
            lighting_targets_layout,
            lighting_targets,
            lamp_light_layout,
            lamp_light_group,
            decal_layout,
            decal_group,
            wet_decal_layout,
            wet_decal_group,
            post,
            tonemap_uniform,
            tonemap_sampler,
            tonemap_pipeline,
            tonemap_layout,
            tonemap_group,
            passes: Vec::new(),
            pre_exposure: 1.0,
            restart_exposure: false,
            uplight_serials: Vec::new(),
            shadow,
            shadow_focus: None,
            cascades,
            cloud_shadow,
            occlusion,
            reflections,
            temporal,
            clouds,
            stars,
            precipitation,
            sidereal: 0.0,
            moon: None,
            fog: (0.0, 0.0),
            forward_light,
            forward_layout,
            forward_group,
            jitter: glam::Vec2::ZERO,
            fov_y: 0.0,
            overlays: Vec::new(),
            previous: None,
            frame: 0,
            timer: Timer::default(),
            output,
            scale: 1.0,
            upscaled: None,
            upscaled_view: None,
            sharpen: true,
            wetness: 0.0,
            surface_rain: None,
            snow_cover: 0.0,
            season: None,
            surface_wind: Vec3::ZERO,
            clock: 0.0,
            stand_in,
        }
    }

    /// Layout of the view bind group, which every geometry pipeline binds at group 0.
    pub fn view_layout(&self) -> &wgpu::BindGroupLayout {
        &self.view_layout
    }

    pub fn add_overlay(&mut self, overlay: Box<dyn OverlayPass>) {
        self.overlays.push(overlay);
    }

    pub fn add_pass(&mut self, pass: Box<dyn GeometryPass>) {
        self.passes.push(vec![pass]);
    }

    /// Keeps a place here for passes that come later, or change.
    pub fn add_slot(&mut self) -> PassSlot {
        self.passes.push(Vec::new());
        PassSlot(self.passes.len() - 1)
    }

    /// Draws `passes` in `slot` from the next frame on, in place of those there. `slot` is one of
    /// this renderer's.
    pub fn fill_slot(&mut self, slot: PassSlot, passes: Vec<Box<dyn GeometryPass>>) {
        self.passes[slot.0] = passes;
        // The new passes' light on the clouds can have the serial the old ones' had.
        self.uplight_serials.clear();
    }

    /// How many passes `slot` draws.
    pub fn slot_len(&self, slot: PassSlot) -> usize {
        self.passes[slot.0].len()
    }

    /// The cloud layer drawn from the next frame on; `None` is a clear sky.
    pub fn set_clouds(&mut self, layer: Option<CloudLayer>) {
        self.clouds.layer = layer;
    }

    /// Up to two layers above [`Renderer::set_clouds`]' one, lowest first, from the next frame on.
    /// With `Some`, even an empty one, a layer thinner than 1,500 m is as much denser; with `None`,
    /// the default, there's the one layer, at the same density whatever its depth. `lowest_finer` is
    /// [`CloudAbove::finer`] for `set_clouds`' own layer, and nothing with `None`.
    pub fn set_clouds_above(&mut self, above: Option<&[CloudAbove]>, lowest_finer: bool) {
        self.clouds.set_above(above);
        self.clouds.lowest_finer = lowest_finer;
    }

    /// Temporal anti-aliasing: each frame jittered by a sub-pixel offset and blended into the
    /// reprojected history. Off by default, so a capture is exactly one frame's render.
    pub fn set_temporal(&mut self, on: bool) {
        if on && !self.temporal.enabled {
            self.temporal.reset = true;
        }
        self.temporal.enabled = on;
    }

    /// Starts the frame sequence over as a new renderer's first frame does: the first jitter
    /// offset, the first frame's dither in every pass and the clouds' march, no temporal history,
    /// and no adapted exposure, so the next frame's sets it from its own light. The frames after
    /// it then depend on how many frames came before only through what moved in them, and frames
    /// drawn with no `dt` move nothing (the clock, the clouds' drift, the rain, the airport's
    /// lamps). The bench restarts each shot after its settle frames, whose number depends on how
    /// fast the build renders, so a shot is the same picture whatever build took it; and with the
    /// exposure forgotten, whatever shot came before it (Antigravity's notes on ad2fbe2 and on
    /// Rank 3: a shot's exposure eased from the one before, and a change to one shot showed by a
    /// level in the next).
    pub fn restart(&mut self) {
        self.frame = 0;
        self.temporal.reset = true;
        self.clouds.restart();
        self.restart_exposure = true;
    }

    /// Screen-space reflections: surfaces that ask for a mirror show what their reflected rays
    /// meet on screen in place of the sky or ground the resolve gave them (reflections.rs). On by
    /// default; off, the frame is the resolve's.
    pub fn set_reflections(&mut self, on: bool) {
        self.reflections.enabled = on;
    }

    pub fn reflections(&self) -> bool {
        self.reflections.enabled
    }

    /// Screen-space ambient occlusion of sky light. Off by default, as the temporal pass is; the
    /// window and the flight capture turn it on.
    pub fn set_occlusion(&mut self, on: bool) {
        self.occlusion.enabled = on;
    }

    /// Where the aircraft's sun shadow map goes from the next frame on; `None` casts no shadow.
    pub fn set_shadow_focus(&mut self, focus: Option<ShadowFocus>) {
        self.shadow_focus = focus;
    }

    /// The lamps that light the world from the next frame on, such as the aircraft's landing and
    /// taxi lights. Only the first [`crate::MAX_LAMPS`] usable ones are drawn.
    pub fn set_lamps(&mut self, lamps: &[Lamp]) {
        self.lamps.clear();
        self.lamps.extend_from_slice(lamps);
    }

    /// GPU time per pass, for the bench: from the next frame on, each pass writes a timestamp where
    /// it begins and ends. Returns whether timing is on; it can't be without timestamp queries on
    /// the adapter. Off by default, and off nothing is recorded differently.
    pub fn set_gpu_timing(&mut self, gpu: &Gpu, on: bool) -> bool {
        self.timer.set(gpu, on)
    }

    /// The last frame's GPU milliseconds per pass, passes of one name (the bloom chain's levels,
    /// the three cascades) added together, in the order they ran; `None` while timing is off.
    /// Waits for the frame. Overlays and work a pass submits on its own are not timed.
    pub fn gpu_times(&mut self, gpu: &Gpu) -> Option<Vec<(&'static str, f64)>> {
        let times = self.timer.read(gpu)?;
        self.stand_in.calibrate(&times);
        Some(times)
    }

    /// As [`gpu_times`](Self::gpu_times) for the newest frame that has finished since the last
    /// call, without waiting, for a window that keeps drawing: `None` until another finishes.
    pub fn poll_gpu_times(&mut self, gpu: &Gpu) -> Option<Vec<(&'static str, f64)>> {
        let times = self.timer.poll(gpu)?;
        self.stand_in.calibrate(&times);
        Some(times)
    }

    /// A stand-in load for passes not written yet: from the next frame on, a pass of arithmetic at
    /// the render size, named `stand-in` in the pass times, that changes nothing in the frame. While
    /// pass times are taken, each reading moves its cost towards `ms` GPU milliseconds; without
    /// them it keeps the cost it has. `None`, the default, records no pass.
    pub fn set_stand_in_load(&mut self, ms: Option<f32>) {
        self.stand_in.set(ms);
    }

    /// The stand-in load's target, whether pass times have calibrated it since the target was
    /// set, and the rounds of arithmetic it now does.
    pub fn stand_in_load(&self) -> (Option<f32>, bool, u32) {
        (self.stand_in.target_ms, self.stand_in.calibrated, self.stand_in.rounds())
    }

    /// Rebuilds every pipeline whose WGSL changed in the source tree since the last call, its own
    /// and its passes', for shader hot reload; see [`Hot`]. A pipeline that fails to build keeps
    /// the one it had. The first call rebuilds only what differs from the embedded text.
    pub fn reload(&mut self, gpu: &Gpu) -> Reloads {
        let mut reloads = Reloads::default();
        self.atmosphere.reload(gpu, &mut reloads);
        self.lighting_pipeline.refresh(gpu, &mut reloads);
        self.tonemap_pipeline.refresh(gpu, &mut reloads);
        self.post.reload(gpu, &mut reloads);
        self.occlusion.reload(gpu, &mut reloads);
        self.reflections.reload(gpu, &mut reloads);
        self.temporal.reload(gpu, &mut reloads);
        self.clouds.reload(gpu, &mut reloads);
        self.stars.reload(gpu, &mut reloads);
        self.precipitation.reload(gpu, &mut reloads);
        self.forward_light.reload(gpu, &mut reloads);
        self.stand_in.reload(gpu, &mut reloads);
        for pass in self.passes.iter_mut().flatten() {
            pass.reload(gpu, &mut reloads);
        }
        reloads
    }

    /// The size frames are drawn at, which `render`'s output must have.
    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.output {
            return;
        }
        self.output = (width, height);
        self.rebuild(gpu);
    }

    /// Renders the scene at `scale` times the output's size, from [`MIN_RENDER_SCALE`] to 1 (the
    /// default), and upscales it in the temporal pass. That pass then runs even with temporal
    /// anti-aliasing off, from this frame's samples alone. At 1 nothing differs from before
    /// there was a scale.
    pub fn set_render_scale(&mut self, gpu: &Gpu, scale: f32) {
        let scale = if scale.is_finite() { scale.clamp(MIN_RENDER_SCALE, 1.0) } else { 1.0 };
        if scale != self.scale {
            self.scale = scale;
            self.rebuild(gpu);
        }
    }

    pub fn render_scale(&self) -> f32 {
        self.scale
    }

    /// Whether a frame rendered below the output's size is sharpened after upscaling, more the
    /// smaller it renders (contrast-adaptive, in the tone map). On by default; at full size there
    /// is nothing to sharpen either way.
    pub fn set_upscale_sharpening(&mut self, on: bool) {
        self.sharpen = on;
    }

    pub fn upscale_sharpening(&self) -> bool {
        self.sharpen
    }

    /// How wet surfaces out in the rain look from the next frame on, 0 (dry, the default) to 1
    /// (soaked, with standing water on pavement): passes read it from the view uniform
    /// (`detail.y`). Pavement darkens and mirrors; the ground, roofs, trees and an airport's
    /// structures darken by how much of them soaks it up; the aircraft doesn't. Only the look
    /// changes; the simulation's surface is its own.
    pub fn set_wetness(&mut self, wetness: f32) {
        self.wetness = if wetness.is_finite() { wetness.clamp(0.0, 1.0) } else { 0.0 };
    }

    pub fn wetness(&self) -> f32 {
        self.wetness
    }

    /// How much snow lies on the ground from the next frame on, 0 (none, the default) to 1 (all of
    /// the open, flat ground): passes that hold snow read it from the view uniform (`detail.w`).
    /// The terrain shows it; the runways, as cleared, and the aircraft don't. Only the look changes.
    pub fn set_snow_cover(&mut self, cover: f32) {
        self.snow_cover = if cover.is_finite() { cover.clamp(0.0, 1.0) } else { 0.0 };
    }

    pub fn snow_cover(&self) -> f32 {
        self.snow_cover
    }

    /// The day's snow map from the next frame on (docs/design/snow.md), or none (the default):
    /// the passes that hold snow (the terrain, roofs, tree crowns, structures) show, at each
    /// point, the larger of the map's cover there and the weather's ([`Self::set_snow_cover`]).
    /// Outside the map's window, and with none, the weather's alone. A grid that isn't whole
    /// (no cells, a count that doesn't make its side's square, larger than the GPU takes, or a
    /// cell size that isn't positive) is none. Only the look changes.
    pub fn set_snow_map(&mut self, grid: Option<SnowGrid>) {
        self.snow_pending = Some(grid);
    }

    /// The day of the year the ground shows from the next frame on, 0 (1 January) up to 365, or
    /// none (the default) for the satellite photographs as they are: passes read it from the view
    /// uniform (`season.x`, negative for none). The terrain turns its greens towards straw and
    /// grey-brown from late autumn to spring (docs/design/seasons.md); the trees keep their own
    /// day for now. A day outside the year wraps into it, and one that isn't finite is none. Only
    /// the look changes.
    pub fn set_season(&mut self, day_of_year: Option<f32>) {
        self.season = day_of_year.filter(|day| day.is_finite()).map(|day| day.rem_euclid(365.0));
    }

    pub fn season(&self) -> Option<f32> {
        self.season
    }

    /// The wind at the surface from the next frame on, in ECEF axes, m/s, towards where it blows:
    /// passes read it from the view uniform (`environment.xyz`) to ripple water. Calm (zero, the
    /// default) leaves water a mirror. Only the look changes.
    pub fn set_surface_wind(&mut self, wind_ecef: Vec3) {
        self.surface_wind = if wind_ecef.is_finite() { wind_ecef } else { Vec3::ZERO };
    }

    pub fn surface_wind(&self) -> Vec3 {
        self.surface_wind
    }

    /// How far one can see, metres, in a hazy layer up to `top_m` above the ellipsoid: past the
    /// clear atmosphere's own (`CLEAR_VISIBILITY_M`), the haze takes 3.912 / visibility of the
    /// light per metre (Koschmieder) and its own light fills in. At or beyond the clear
    /// atmosphere's visibility, the default, nothing changes.
    pub fn set_visibility(&mut self, visibility_m: f32, top_m: f32) {
        let extra = 3.912 / visibility_m.max(1.0) - 3.912 / CLEAR_VISIBILITY_M;
        self.fog =
            if extra.is_finite() && extra > 0.0 && top_m.is_finite() { (extra, top_m) } else { (0.0, 0.0) };
    }

    /// How hard it rains from the next frame on, 0 (dry, the default) to 1 (heavy): drops falling
    /// around the eye, carried by the surface wind and streaking as it moves. Only the look
    /// changes.
    pub fn set_rain(&mut self, intensity: f32) {
        self.precipitation.set_rain(if intensity.is_finite() { intensity.clamp(0.0, 1.0) } else { 0.0 });
    }

    /// How hard it rains, as `set_rain` left it.
    pub fn rain(&self) -> f32 {
        self.precipitation.rain()
    }

    /// Overrides how much rain lies on transparent surfaces (`view.detail.z`, windshield glass)
    /// independently of falling precipitation, so beads can dry smoothly after rain stops while
    /// keeping `forward_lit` fresh each frame. Passing `None` (the default) follows [`Self::rain`].
    pub fn set_surface_rain(&mut self, intensity: Option<f32>) {
        self.surface_rain = intensity.map(|r| if r.is_finite() { r.clamp(0.0, 1.0) } else { 0.0 });
    }

    /// Effective rain on transparent surfaces (`view.detail.z`): the [`Self::set_surface_rain`]
    /// override when set, otherwise [`Self::rain`].
    pub fn surface_rain(&self) -> f32 {
        self.surface_rain.unwrap_or_else(|| self.precipitation.rain())
    }

    /// How hard it snows from the next frame on, 0 (none, the default) to 1 (heavy): flakes
    /// drifting down around the eye on the surface wind. Only the look changes.
    pub fn set_snow(&mut self, intensity: f32) {
        self.precipitation.set_snow(if intensity.is_finite() { intensity.clamp(0.0, 1.0) } else { 0.0 });
    }

    /// How hard it snows, as `set_snow` left it.
    pub fn snow(&self) -> f32 {
        self.precipitation.snow()
    }

    /// Where the moon's centre is, ECEF metres, or `None` to draw no moon (the default). The sky
    /// shows it as a disc lit by the sun from the eye's place, so its phase follows.
    pub fn set_moon(&mut self, centre_ecef: Option<DVec3>) {
        self.moon = centre_ecef.filter(|c| c.is_finite());
    }

    /// How far the Earth has turned from the stars, radians: Greenwich mean sidereal time as an
    /// angle, which turns the star field into ECEF axes. 0 by default.
    pub fn set_sidereal_angle(&mut self, radians: f64) {
        self.sidereal = if radians.is_finite() { radians } else { 0.0 };
    }

    /// The size the scene renders at.
    pub fn render_size(&self) -> (u32, u32) {
        (self.targets.width, self.targets.height)
    }

    /// How strongly the tone map sharpens the frame: 0 at full size, more the further below it the
    /// scene renders, since the upscaled frame is softer.
    fn sharpening(&self) -> f32 {
        if self.sharpen && self.upscaled.is_some() {
            (SHARPENING + (1.0 - self.scale) * SHARPENING_PER_SCALE).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// How many mip levels sharper than the render size surface textures sample, so an upscaled
    /// frame keeps the output's texture detail: log2 of the render height over the output's, 0 at
    /// full size.
    fn mip_bias(&self) -> f32 {
        if self.upscaled.is_some() { (self.targets.height as f32 / self.output.1 as f32).log2() } else { 0.0 }
    }

    /// New targets for the output size and scale, and everything bound to them.
    fn rebuild(&mut self, gpu: &Gpu) {
        let (width, height) = self.output;
        let scaled = |side: u32| ((side as f32 * self.scale).round() as u32).clamp(1, side);
        self.targets = Targets::new(gpu, scaled(width), scaled(height));
        let upscaling = (self.targets.width, self.targets.height) != self.output;
        self.upscaled = upscaling.then(|| upscaled_target(gpu, self.output));
        self.upscaled_view = self
            .upscaled
            .as_ref()
            .map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()));
        self.occlusion.resize(gpu, &self.targets, &self.view_buffer);
        self.reflections.resize(gpu, &self.targets);
        self.lighting_targets = lighting_targets_group(
            gpu,
            &self.lighting_targets_layout,
            &self.targets,
            &self.shadow,
            &self.cascades,
            &self.occlusion,
            &self.cloud_shadow,
        );
        self.lamp_light_group = lamp_light_group(gpu, &self.lamp_light_layout, &self.targets);
        self.decal_group = decal_group(gpu, &self.decal_layout, &self.targets);
        self.wet_decal_group = wet_decal_group(gpu, &self.wet_decal_layout, &self.targets);
        let post_input = self.upscaled_view.as_ref().unwrap_or(&self.targets.hdr);
        self.post.resize(gpu, post_input, width, height);
        self.temporal.resize(gpu, &self.targets, self.output, &self.view_buffer, &self.post.exposure);
        self.clouds.resize(gpu, &self.targets, &self.view_buffer, &self.atmosphere, &self.cloud_shadow);
        self.stand_in.resize(gpu, &self.targets);
        self.precipitation.resize(gpu, &self.targets);
        self.forward_group = forward_group(
            gpu,
            &self.forward_layout,
            &self.forward_light.buffer,
            &self.targets.lit,
            &self.tonemap_sampler,
        );
        self.tonemap_group = tonemap_group(
            gpu,
            &self.tonemap_layout,
            &self.tonemap_uniform,
            &self.tonemap_sampler,
            self.upscaled_view.as_ref().unwrap_or(&self.targets.hdr),
            &self.post,
        );
    }

    pub fn render(&mut self, gpu: &Gpu, output: &wgpu::TextureView, inputs: &FrameInputs) {
        if std::mem::take(&mut self.restart_exposure) {
            // A new buffer's zeros: not yet adapted, which the temporal pass reads as an exposure
            // of 1 and the exposure pass as no exposure to ease from.
            gpu.queue.write_buffer(&self.post.exposure, 0, &[0; 16]);
        }
        let (width, height) = (self.targets.width as f32, self.targets.height as f32);
        // The output's shape, which a smaller render size only approximates after rounding.
        let aspect = self.output.0 as f32 / self.output.1 as f32;
        let view = look_to_mat4(Vec3::ZERO, inputs.forward, inputs.up);
        let projection = perspective_infinite_reverse(inputs.fov_y, aspect, NEAR_PLANE_M);
        // The sub-pixel shift is a translation in clip space; motion vectors carry the change in it,
        // which the temporal pass takes back out.
        let jitter = if self.temporal.enabled {
            halton(self.frame) * glam::Vec2::new(2.0 / width, 2.0 / height)
        } else {
            glam::Vec2::ZERO
        };
        let jitter_delta = jitter - self.jitter;
        self.jitter = jitter;
        let moved = self.previous.is_some_and(|(eye, _)| eye.distance(inputs.eye_ecef) > JUMP_M);
        if moved || inputs.fov_y != self.fov_y {
            self.temporal.reset = true;
        }
        self.fov_y = inputs.fov_y;
        let view_proj = Mat4::from_translation(jitter.extend(0.0)) * projection * view;
        // Positions are relative to this frame's eye; last frame's matrix expects them relative to its eye.
        // How fast the eye moves, from where it was last frame; rain and snow streak by it.
        let eye_velocity = self
            .previous
            .map_or(DVec3::ZERO, |(eye, _)| (inputs.eye_ecef - eye) / f64::from(inputs.dt.max(1e-3)));
        let prev_view_proj = match self.previous {
            Some((eye, matrix)) => matrix * Mat4::from_translation((inputs.eye_ecef - eye).as_vec3()),
            None => view_proj,
        };
        self.previous = Some((inputs.eye_ecef, view_proj));

        let geodetic = from_ecef(inputs.eye_ecef.to_array());
        let [north, east, down] =
            ned_basis(geodetic.lat, geodetic.lon).map(|axis| DVec3::from(axis).as_vec3());
        let ecef_to_local =
            Mat4::from_cols(east.extend(0.0), north.extend(0.0), (-down).extend(0.0), Vec4::W).transpose();
        let sun = inputs.sun.normalize_or(-down);
        let sun_local = ecef_to_local.transform_vector3(sun);
        let exposed = pre_exposure(sun.dot(-down));
        let history_scale = exposed / self.pre_exposure;
        self.pre_exposure = exposed;
        // Below the horizon the sun casts nothing worth a map.
        let caster = self.shadow_focus.filter(|_| sun.dot(-down) > -0.05);
        let light = caster.map(|focus| AircraftShadow::place(inputs.eye_ecef, sun, focus));
        // The terrain's cascades, whenever the sun is up.
        let sun_up = sun.dot(-down) > -0.05;
        let half_diagonal = ((inputs.fov_y * 0.5).tan() * (1.0 + aspect * aspect).sqrt()).atan();
        let fitted: Option<[(Mat4, f32); 3]> = sun_up.then(|| {
            std::array::from_fn(|i| {
                let near = if i == 0 { 0.5 } else { CASCADE_SPLITS[i - 1] };
                cascade(inputs.eye_ecef, inputs.forward, sun, near, CASCADE_SPLITS[i], half_diagonal)
            })
        });
        let surface_rain = self.surface_rain();
        if let Some(grid) = self.snow_pending.take()
            && self.snow_map.set(gpu, grid.as_ref())
        {
            self.view_group = view_group(
                gpu,
                &self.view_layout,
                &self.view_buffer,
                self.snow_map.view(),
                self.snow_map.sampler(),
            );
        }
        let [snow_map, snow_east, snow_north] = self.snow_map.uniform(inputs.eye_ecef);
        let uniform = ViewUniform {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            prev_view_proj: prev_view_proj.to_cols_array_2d(),
            ecef_to_local: ecef_to_local.to_cols_array_2d(),
            sun_ecef: sun.extend(1.0).to_array(),
            sun_local: sun_local.extend(0.0).to_array(),
            viewport: [width, height, 1.0 / width, 1.0 / height],
            eye: [(geodetic.altitude / 1000.0) as f32, exposed, self.frame as f32, inputs.dt],
            shadow: light.map_or(Mat4::IDENTITY, |(matrix, _)| matrix).to_cols_array_2d(),
            shadow_params: [
                f32::from(u8::from(light.is_some())),
                light.map_or(0.0, |(_, texel)| texel),
                0.0,
                0.0,
            ],
            cascades: fitted
                .map_or([Mat4::IDENTITY.to_cols_array_2d(); 3], |c| c.map(|(m, _)| m.to_cols_array_2d())),
            cascade_splits: [
                CASCADE_SPLITS[0],
                CASCADE_SPLITS[1],
                CASCADE_SPLITS[2],
                f32::from(u8::from(fitted.is_some())),
            ],
            cascade_texels: fitted.map_or([0.0; 4], |c| [c[0].1, c[1].1, c[2].1, 0.0]),
            detail: [self.mip_bias(), self.wetness, surface_rain, self.snow_cover],
            environment: self.surface_wind.extend(self.clock).to_array(),
            moon: self.moon.map_or([0.0; 4], |centre| {
                let towards = centre - inputs.eye_ecef;
                let radius = (MOON_RADIUS_M / towards.length()).clamp(0.0, 1.0).asin();
                ecef_to_local
                    .transform_vector3(towards.normalize().as_vec3())
                    .extend(radius as f32)
                    .to_array()
            }),
            fog: [self.fog.0, self.fog.1, geodetic.altitude as f32, 0.0],
            season: [self.season.unwrap_or(-1.0), geodetic.lat as f32, 0.0, 0.0],
            snow_map,
            snow_east,
            snow_north,
        };
        gpu.queue.write_buffer(&self.view_buffer, 0, bytemuck::bytes_of(&uniform));
        let lamps = crate::lamps::uniform(&self.lamps, inputs.eye_ecef);
        gpu.queue.write_buffer(&self.lamps_buffer, 0, bytemuck::bytes_of(&lamps));
        if let Some((matrix, _)) = light {
            let light_view = ViewUniform {
                view_proj: matrix.to_cols_array_2d(),
                inv_view_proj: matrix.inverse().to_cols_array_2d(),
                prev_view_proj: matrix.to_cols_array_2d(),
                snow_map: [0.0; 4],
                ..uniform
            };
            gpu.queue.write_buffer(&self.shadow.view_buffer, 0, bytemuck::bytes_of(&light_view));
        }
        if let Some(fitted) = fitted {
            for (i, (matrix, _)) in fitted.iter().enumerate() {
                let cascade_view = ViewUniform {
                    view_proj: matrix.to_cols_array_2d(),
                    inv_view_proj: matrix.inverse().to_cols_array_2d(),
                    prev_view_proj: matrix.to_cols_array_2d(),
                    snow_map: [0.0; 4],
                    ..uniform
                };
                gpu.queue.write_buffer(&self.cascades.view_buffers[i], 0, bytemuck::bytes_of(&cascade_view));
            }
        }
        gpu.queue.write_buffer(
            &self.tonemap_uniform,
            0,
            bytemuck::bytes_of(&[BLOOM_STRENGTH, self.sharpening(), exposed, 0.0]),
        );

        let frame_view = FrameView {
            eye_ecef: inputs.eye_ecef,
            view_proj,
            sun_ecef: sun,
            frame: self.frame,
            viewport: (self.targets.width, self.targets.height),
            output: self.output,
            fov_y: inputs.fov_y,
            cascades: fitted.map(|c| CascadeViews { matrices: c.map(|(m, _)| m), texels: c.map(|(_, t)| t) }),
            dt: inputs.dt,
        };
        for pass in self.passes.iter_mut().flatten() {
            pass.prepare(gpu, &frame_view);
        }

        self.timer.begin_frame();
        let timer = &mut self.timer;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.atmosphere.update(&mut encoder, timer);
        if light.is_some() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aircraft shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: timer.render("aircraft shadow"),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.shadow.view_group, &[]);
            for geometry in self.passes.iter().flatten() {
                geometry.draw_shadow(&mut pass, ShadowTarget::Aircraft);
            }
        }
        if fitted.is_some() {
            for (i, layer) in self.cascades.layers.iter().enumerate() {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("terrain shadow cascade"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: layer,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: timer.render("terrain shadow"),
                    ..Default::default()
                });
                pass.set_bind_group(0, &self.cascades.view_groups[i], &[]);
                for geometry in self.passes.iter().flatten() {
                    geometry.draw_shadow(&mut pass, ShadowTarget::Terrain(i as u32));
                }
            }
        }
        {
            let clear = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gbuffer"),
                color_attachments: &[
                    clear(&self.targets.albedo),
                    clear(&self.targets.normal),
                    clear(&self.targets.motion),
                    clear(&self.targets.emissive),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: timer.render("gbuffer"),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.view_group, &[]);
            for geometry in self.passes.iter().flatten() {
                geometry.draw(&mut pass);
            }
        }
        // The passes' decals over the surfaces the G-buffer now holds, before anything reads it.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("decals"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.albedo,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: None,
                    stencil_ops: None,
                }),
                timestamp_writes: timer.render("decals"),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.view_group, &[]);
            pass.set_bind_group(2, &self.decal_group, &[]);
            for geometry in self.passes.iter().flatten() {
                geometry.draw_decals(&mut pass);
            }
        }
        // In the rain, their wet finish: roughness and the mirror's share.
        if self.wetness > 0.0 {
            let keep = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("wet decals"),
                color_attachments: &[keep(&self.targets.normal), keep(&self.targets.emissive)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: None,
                    stencil_ops: None,
                }),
                timestamp_writes: timer.render("wet decals"),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.view_group, &[]);
            pass.set_bind_group(2, &self.wet_decal_group, &[]);
            for geometry in self.passes.iter().flatten() {
                geometry.draw_wet_decals(&mut pass);
            }
        }
        // The pattern turns every frame only when the temporal pass is there to average it.
        let frame = if self.temporal.enabled { self.frame } else { 0 };
        let camera = OcclusionView { forward: inputs.forward, up: inputs.up, fov_y: inputs.fov_y, frame };
        self.occlusion.run(gpu, &mut encoder, &self.targets, &camera, timer);
        // The clouds move on and draw the shadow the resolve dims the sun by, and take the lamps'
        // light going up where any pass's has changed.
        let serials: Vec<Option<u64>> =
            self.passes.iter().flatten().map(|p| p.uplight().map(|(serial, _)| serial)).collect();
        if serials != self.uplight_serials {
            let all: Vec<crate::Uplight> = self
                .passes
                .iter()
                .flatten()
                .filter_map(|p| p.uplight())
                .flat_map(|(_, set)| set.to_vec())
                .collect();
            self.clouds.set_uplight(all.into());
            self.uplight_serials = serials;
        }
        self.clouds.make_room(gpu, &self.targets, &self.view_buffer, &self.atmosphere, &self.cloud_shadow);
        self.clouds.prepare(
            gpu,
            &self.cloud_shadow,
            inputs.eye_ecef,
            -down,
            geodetic.altitude,
            inputs.sun.as_dvec3(),
            inputs.dt,
        );
        self.clouds.shadow(&mut encoder, &self.cloud_shadow, timer);
        self.forward_light.run(&mut encoder, &self.view_group, timer);
        draw_fullscreen(
            &mut encoder,
            "lighting",
            &self.targets.hdr,
            &self.lighting_pipeline,
            &[&self.lighting_inputs, &self.lighting_targets],
            timer.render("lighting"),
        );
        // The passes' lamps light the surfaces they reach, as the G-buffer holds them.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lamp light"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.hdr,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                timestamp_writes: timer.render("lamp light"),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.view_group, &[]);
            pass.set_bind_group(2, &self.lamp_light_group, &[]);
            for geometry in self.passes.iter().flatten() {
                geometry.draw_lamp_light(&mut pass);
            }
        }
        // Stars where the sky shows, before the clouds lie over them.
        let per_pixel = 2.0 * (inputs.fov_y * 0.5).tan() / self.targets.height as f32;
        let falling = PrecipitationView {
            eye_ecef: inputs.eye_ecef,
            eye_velocity,
            down,
            wind: self.surface_wind,
            dt: inputs.dt,
            clip: projection * view,
            output: self.output,
            fov_y: inputs.fov_y,
        };
        self.precipitation.prepare(gpu, &falling, &self.targets);
        self.stars.draw(gpu, &mut encoder, &self.targets, &self.view_group, self.sidereal, per_pixel, timer);
        self.clouds.run(&mut encoder, &self.targets, timer);
        // Mirrors show what their reflected rays meet on screen, lamp light, stars and clouds and
        // all: the sky they see is the sky the frame shows.
        self.reflections.run(
            &mut encoder,
            &self.targets,
            &self.lighting_inputs,
            &self.lighting_targets,
            timer,
        );
        // Copy the post-reflection lit frame only while rain is present on surfaces (falling or
        // still drying), so windshield raindrops always refract the current frame with zero copy
        // cost when dry.
        if surface_rain > 0.0 {
            encoder.copy_texture_to_texture(
                self.targets.hdr_texture.as_image_copy(),
                self.targets.lit_texture.as_image_copy(),
                wgpu::Extent3d {
                    width: self.targets.width,
                    height: self.targets.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("transparent"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.hdr,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: timer.render("transparent"),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.view_group, &[]);
            pass.set_bind_group(3, &self.forward_group, &[]);
            for geometry in self.passes.iter().flatten() {
                geometry.draw_transparent(&mut pass);
            }
        }
        self.stand_in.run(gpu, &mut encoder, timer);
        if let Some(upscaled) = &self.upscaled {
            // Upscaling needs the temporal pass even when anti-aliasing is off; then each frame
            // starts afresh from its own samples.
            if !self.temporal.enabled {
                self.temporal.reset = true;
            }
            self.temporal.run(
                gpu,
                &mut encoder,
                &self.targets,
                jitter_delta,
                jitter,
                history_scale,
                upscaled,
                timer,
            );
        } else if self.temporal.enabled {
            let hdr = &self.targets.hdr_texture;
            self.temporal.run(
                gpu,
                &mut encoder,
                &self.targets,
                jitter_delta,
                jitter,
                history_scale,
                hdr,
                timer,
            );
        }
        // Rain and snow over the resolved frame, which the post chain reads.
        let resolved = self.upscaled_view.as_ref().unwrap_or(&self.targets.hdr);
        self.precipitation.draw(&mut encoder, resolved, &self.view_group, timer);
        self.post.run(gpu, &mut encoder, inputs.exposure, exposed, inputs.dt, timer);
        draw_fullscreen(
            &mut encoder,
            "tonemap",
            output,
            &self.tonemap_pipeline,
            &[&self.tonemap_group],
            timer.render("tonemap"),
        );
        let size = self.output;
        for overlay in &mut self.overlays {
            overlay.draw(gpu, &mut encoder, output, size);
        }
        timer.resolve(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        timer.submitted();
        self.frame += 1;
        if inputs.dt.is_finite() && inputs.dt > 0.0 {
            self.clock = (self.clock + inputs.dt).rem_euclid(CLOCK_WRAP_S);
        }
    }
}

/// The resolve's sources, in order: the reflections pass appends its own to them.
fn resolve_sources() -> Vec<Source> {
    vec![
        ATMOSPHERE.into(),
        VIEW_WGSL.into(),
        FOG_WGSL.into(),
        CLOUD_SHADOW.into(),
        HAZE_LIGHT.into(),
        LIGHTING.into(),
    ]
}

pub(crate) fn draw_fullscreen(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    groups: &[&wgpu::BindGroup],
    timestamp_writes: Option<wgpu::RenderPassTimestampWrites>,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        timestamp_writes,
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    for (index, group) in groups.iter().enumerate() {
        pass.set_bind_group(index as u32, *group, &[]);
    }
    pass.draw(0..3, 0..1);
}

/// [`fullscreen_pipeline`] as a [`Hot`] pipeline, for shader hot reload.
pub(crate) fn fullscreen_hot(
    gpu: &Gpu,
    label: &'static str,
    sources: Vec<Source>,
    groups: &[&wgpu::BindGroupLayout],
    format: wgpu::TextureFormat,
) -> Hot<wgpu::RenderPipeline> {
    let groups: Vec<wgpu::BindGroupLayout> = groups.iter().map(|&group| group.clone()).collect();
    Hot::new(gpu, label, sources, move |gpu, source| {
        fullscreen_pipeline(gpu, label, source, &groups.iter().collect::<Vec<_>>(), format)
    })
}

pub(crate) fn fullscreen_pipeline(
    gpu: &Gpu,
    label: &str,
    source: &str,
    groups: &[&wgpu::BindGroupLayout],
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = pipeline_layout(gpu, label, groups);
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The G-buffer's albedo, normal and depth for the lamp light.
fn wet_decal_group(gpu: &Gpu, layout: &wgpu::BindGroupLayout, targets: &Targets) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("wet decals"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&targets.depth),
        }],
    })
}

fn decal_group(gpu: &Gpu, layout: &wgpu::BindGroupLayout, targets: &Targets) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("decals"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&targets.emissive),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&targets.normal),
            },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.depth) },
        ],
    })
}

fn lamp_light_group(gpu: &Gpu, layout: &wgpu::BindGroupLayout, targets: &Targets) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("lamp light"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&targets.albedo),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&targets.normal),
            },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.depth) },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&targets.emissive),
            },
        ],
    })
}

fn lighting_targets_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    targets: &Targets,
    shadow: &AircraftShadow,
    cascades: &CascadeShadow,
    occlusion: &AmbientOcclusion,
    clouds: &CloudShadowMap,
) -> wgpu::BindGroup {
    bind_group(
        gpu,
        layout,
        &[
            wgpu::BindingResource::TextureView(&targets.albedo),
            wgpu::BindingResource::TextureView(&targets.normal),
            wgpu::BindingResource::TextureView(&targets.depth),
            wgpu::BindingResource::TextureView(&targets.emissive),
            wgpu::BindingResource::TextureView(&shadow.view),
            wgpu::BindingResource::Sampler(&shadow.sampler),
            wgpu::BindingResource::TextureView(&cascades.array),
            wgpu::BindingResource::TextureView(&occlusion.resolved),
            clouds.uniform.as_entire_binding(),
            wgpu::BindingResource::TextureView(&clouds.view),
            wgpu::BindingResource::Sampler(&clouds.sampler),
            wgpu::BindingResource::TextureView(&clouds.glow_view),
        ],
    )
}

fn forward_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    irradiance: &wgpu::Buffer,
    lit: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    bind_group(
        gpu,
        layout,
        &[
            irradiance.as_entire_binding(),
            wgpu::BindingResource::TextureView(lit),
            wgpu::BindingResource::Sampler(sampler),
        ],
    )
}

fn tonemap_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    hdr: &wgpu::TextureView,
    post: &Post,
) -> wgpu::BindGroup {
    bind_group(
        gpu,
        layout,
        &[
            uniform.as_entire_binding(),
            wgpu::BindingResource::TextureView(hdr),
            wgpu::BindingResource::TextureView(&post.bloom_mips[0]),
            wgpu::BindingResource::Sampler(sampler),
            post.exposure.as_entire_binding(),
        ],
    )
}

/// The output-size HDR frame the temporal pass upscales into and the post chain reads.
fn upscaled_target(gpu: &Gpu, (width, height): (u32, u32)) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("upscaled hdr"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR_FORMAT,
        // Rain is drawn over it after the temporal pass.
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

#[cfg(test)]
#[path = "cloud_layer_tests.rs"]
mod cloud_layer_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// The forward light's two vec4s, and the atmosphere's clear ones, after a frame.
    pub(super) fn forward_and_clear(capture: &mut crate::Capture) -> ([[f32; 4]; 2], [[f32; 4]; 2]) {
        let (device, queue) = (capture.gpu().device.clone(), capture.gpu().queue.clone());
        let renderer = capture.renderer_mut();
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forward light readback"),
            size: 64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_buffer_to_buffer(&renderer.forward_light.buffer, 0, &readback, 0, 32);
        encoder.copy_buffer_to_buffer(&renderer.atmosphere.irradiance, 0, &readback, 32, 32);
        queue.submit([encoder.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |result| result.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let values: Vec<f32> = bytemuck::cast_slice(&readback.slice(..).get_mapped_range().unwrap()).to_vec();
        let vec4 = |i: usize| [values[i], values[i + 1], values[i + 2], values[i + 3]];
        ([vec4(0), vec4(4)], [vec4(8), vec4(12)])
    }

    /// Transparent surfaces (glass, a propeller disc) take the light under the cloud layer, as
    /// the resolve's surfaces do. With a clear sky it is the atmosphere's, to the bit; under a full
    /// deck 300 m over the eye the sun is gone and the sky's light is the deck's, near grey. The
    /// atmosphere's clear values had stood in for it under any sky, and in an overcast a propeller
    /// disc's painted tips showed as a bright ring and glass glinted with the hidden sun.
    #[test]
    fn the_forward_light_is_the_light_under_the_cloud_layer() {
        let Some(mut capture) = crate::Capture::for_test(64, 64) else { return };
        let (lat, lon) = (42.36_f64.to_radians(), -71.01_f64.to_radians());
        let [north, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let sun = 40_f64.to_radians();
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(vfs_core::geodesy::to_ecef(lat, lon, 300.0)),
            forward: north.as_vec3(),
            up: (-down).as_vec3(),
            fov_y: 40_f32.to_radians(),
            sun: (north * sun.cos() - down * sun.sin()).normalize().as_vec3(),
            exposure: Exposure::Manual(12.0),
            dt: 1.0 / 60.0,
        };
        capture.frame(&inputs).unwrap();
        let (open, clear) = forward_and_clear(&mut capture);
        assert_eq!(open, clear);
        capture.renderer_mut().set_clouds(Some(CloudLayer {
            base_m: 600.0,
            top_m: 1400.0,
            ground_m: 0.0,
            coverage: 1.0,
            visibility_m: 50_000.0,
            wind_ecef: Vec3::ZERO,
            cirrus: 0.0,
            cirrus_m: 0.0,
        }));
        capture.frame(&inputs).unwrap();
        let ([sky, sun_light], [clear_sky, clear_sun]) = forward_and_clear(&mut capture);
        let length = |v: [f32; 4]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        println!(
            "forward light under a full deck: sky {sky:?} against {clear_sky:?}, sun {:.3} of the clear {:.3}",
            length(sun_light),
            length(clear_sun)
        );
        assert!(length(sun_light) < 0.05 * length(clear_sun), "{sun_light:?} under the deck");
        let blue = |v: [f32; 4]| v[2] / v[0];
        assert!(blue(sky) < 0.8 * blue(clear_sky), "{sky:?} against the clear sky's {clear_sky:?}");
    }

    /// The frame's pre-tonemap pixels after a frame, as linear RGB (pre-exposed, as drawn).
    fn hdr_pixels(capture: &mut crate::Capture) -> Vec<[f32; 3]> {
        let (device, queue) = (capture.gpu().device.clone(), capture.gpu().queue.clone());
        let renderer = capture.renderer_mut();
        let (width, height) = (renderer.targets.width, renderer.targets.height);
        let row = (width * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hdr readback"),
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            renderer.targets.hdr_texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        queue.submit([encoder.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |result| result.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = readback.slice(..).get_mapped_range().unwrap().to_vec();
        // Half floats, decoded by hand: normal and subnormal values (the frame holds no others).
        let half = |bits: u16| {
            let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
            let exponent = i32::from((bits >> 10) & 0x1f);
            let fraction = f32::from(bits & 0x3ff);
            sign * if exponent == 0 {
                fraction * 2f32.powi(-24)
            } else {
                (1.0 + fraction / 1024.0) * 2f32.powi(exponent - 15)
            }
        };
        (0..height)
            .flat_map(|y| (0..width).map(move |x| (y * row + x * 8) as usize))
            .map(|at| {
                let channel = |c: usize| half(u16::from_le_bytes([bytes[at + 2 * c], bytes[at + 2 * c + 1]]));
                [channel(0), channel(1), channel(2)]
            })
            .collect()
    }

    /// At dusk, with the sun 4 degrees down, a cumulus 1 200 to 2 600 m up lies in the Earth's
    /// shadow (the sun leaves it below 3 degrees down at 2 600 m, some 15 km up at 4) and the
    /// twilight sky alone lights it, so it is no brighter than a white surface under that sky:
    /// over the sky behind it, each pixel at most the brighter of that sky and the sky's
    /// irradiance over pi. The sky light that lights a cloud by day was raised 2.4 times and
    /// whitened, standing in for the sunlight scattered many times inside it; with no sun that
    /// had left dusk cumulus pale grey-white against the pink sky (the M6 KBOS dusk captures).
    #[test]
    fn a_cloud_in_the_earths_shadow_is_no_brighter_than_the_sky_lighting_it() {
        let Some(mut capture) = crate::Capture::for_test(96, 64) else { return };
        let (lat, lon) = (42.36_f64.to_radians(), -71.01_f64.to_radians());
        let [_, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;
        let sun = (-4_f64).to_radians();
        // Looking east and 20 degrees up, away from the sunset in the west.
        let look = 20_f64.to_radians();
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(vfs_core::geodesy::to_ecef(lat, lon, 300.0)),
            forward: (east * look.cos() + up * look.sin()).as_vec3(),
            up: (up * look.cos() - east * look.sin()).as_vec3(),
            fov_y: 50_f32.to_radians(),
            sun: (-east * sun.cos() + up * sun.sin()).normalize().as_vec3(),
            exposure: Exposure::Manual(12.0),
            dt: 1.0 / 60.0,
        };
        let frames = |capture: &mut crate::Capture| {
            for _ in 0..8 {
                capture.frame(&inputs).unwrap();
            }
            hdr_pixels(capture)
        };
        let clear = frames(&mut capture);
        let (_, [sky_irradiance, _]) = forward_and_clear(&mut capture);
        capture.renderer_mut().set_clouds(Some(CloudLayer {
            base_m: 1200.0,
            top_m: 2600.0,
            ground_m: 0.0,
            coverage: 0.6,
            visibility_m: 50_000.0,
            wind_ecef: Vec3::ZERO,
            cirrus: 0.0,
            cirrus_m: 0.0,
        }));
        let cloudy = frames(&mut capture);
        let lum = |v: [f32; 3]| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
        let white = lum([sky_irradiance[0], sky_irradiance[1], sky_irradiance[2]]) / std::f32::consts::PI
            * pre_exposure(sun.sin() as f32);
        let (mut worst, mut covered, mut darker) = (0.0f32, 0usize, 0usize);
        let mut ratios = Vec::new();
        for (c, s) in cloudy.iter().zip(&clear) {
            worst = worst.max(lum(*c) / lum(*s).max(white));
            if (lum(*c) - lum(*s)).abs() > 0.1 * lum(*s) {
                covered += 1;
                darker += usize::from(lum(*c) < lum(*s));
                ratios.push(lum(*c) / white);
            }
        }
        ratios.sort_by(f32::total_cmp);
        let median = ratios.get(ratios.len() / 2).copied().unwrap_or(0.0);
        println!(
            "dusk cumulus: brightest {worst:.3} of the brighter of the sky and a white surface under it; {covered} of {} pixels cloud, {darker} darker than the sky behind, median {median:.3} of the white surface",
            cloudy.len()
        );
        assert!(covered > cloudy.len() / 10, "only {covered} pixels show cloud");
        assert!(worst < 1.05, "a cloud in the Earth's shadow {worst:.3} times what the sky lights it with");
        // Lit by the sky alone it gives back SKY_ALONE (clouds.wgsl) of the sky's light, as the
        // user chose: the median cloud pixel reads 0.335 of a white surface under the sky, where it
        // read 0.442 at the full light, which left dusk cumulus pale against the sky.
        assert!(median < 0.38, "the median cloud pixel {median:.3} of a white surface under the sky");
    }

    /// By day the frame is written as it was; after dusk the pre-exposure rises smoothly to 128,
    /// at most a tenth of a stop for each tenth of a degree the sun sinks (some 24 s), and stays
    /// there through the night.
    #[test]
    fn the_pre_exposure_is_one_by_day_and_128_by_night() {
        let at = |deg: f32| pre_exposure(deg.to_radians().sin());
        assert_eq!(at(30.0), 1.0);
        assert_eq!(at(0.0), 1.0);
        assert_eq!(at(-12.0), 128.0);
        assert_eq!(at(-60.0), 128.0);
        let mut last = 1.0;
        for tenth in 1..=120 {
            let p = at(-0.1 * tenth as f32);
            assert!(p >= last && p / last < 1.07, "{p} after {last} at -{} degrees", 0.1 * tenth as f32);
            last = p;
        }
    }

    #[test]
    fn surface_rain_follows_precipitation_until_overridden() {
        let Some(mut capture) = crate::Capture::for_test(32, 32) else { return };
        let r = capture.renderer_mut();
        assert_eq!(r.surface_rain(), 0.0);
        r.set_rain(0.75);
        assert_eq!(r.surface_rain(), 0.75);
        r.set_rain(0.0);
        assert_eq!(r.surface_rain(), 0.0);
        // Drying override keeps surface_rain active even after falling rain hits 0.
        r.set_surface_rain(Some(0.4));
        assert_eq!(r.rain(), 0.0);
        assert_eq!(r.surface_rain(), 0.4);
        r.set_surface_rain(Some(f32::NAN));
        assert_eq!(r.surface_rain(), 0.0);
        r.set_surface_rain(Some(2.0));
        assert_eq!(r.surface_rain(), 1.0);
        r.set_rain(0.6);
        r.set_surface_rain(None);
        assert_eq!(r.surface_rain(), 0.6);
    }

    #[test]
    fn a_slots_passes_are_drawn_in_its_place_however_often_they_change() {
        struct ProbePass {
            id: usize,
            draws: std::sync::Arc<std::sync::Mutex<Vec<usize>>>,
        }
        impl GeometryPass for ProbePass {
            fn prepare(&mut self, _gpu: &Gpu, _view: &FrameView) {}
            fn draw(&self, _pass: &mut wgpu::RenderPass<'_>) {
                self.draws.lock().unwrap().push(self.id);
            }
            fn draw_transparent(&self, _pass: &mut wgpu::RenderPass<'_>) {
                self.draws.lock().unwrap().push(100 + self.id);
            }
        }

        let Some(mut capture) = crate::Capture::for_test(64, 64) else { return };
        let draws = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let probe =
            |id| Box::new(ProbePass { id, draws: std::sync::Arc::clone(&draws) }) as Box<dyn GeometryPass>;
        let r = capture.renderer_mut();
        r.add_pass(probe(1));
        let slot = r.add_slot();
        r.add_pass(probe(9));

        let inputs = FrameInputs {
            eye_ecef: DVec3::new(6_378_137.0 + 100.0, 0.0, 0.0),
            forward: Vec3::new(0.0, 1.0, 0.0),
            up: Vec3::new(1.0, 0.0, 0.0),
            fov_y: 50.0_f32.to_radians(),
            sun: Vec3::new(0.5, 0.5, 0.7).normalize(),
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        // None at first, as at an airport with no buildings of its own; then some, others, and none.
        for ids in [vec![], vec![2, 3], vec![4], vec![5, 6, 7], vec![]] {
            let r = capture.renderer_mut();
            r.fill_slot(slot, ids.iter().map(|&id| probe(id)).collect());
            assert_eq!(r.slot_len(slot), ids.len());
            assert!(r.uplight_serials.is_empty(), "the old passes' light is still on the clouds");
            draws.lock().unwrap().clear();
            assert_eq!(capture.frame(&inputs).unwrap().len(), 64 * 64 * 4);
            let order: Vec<usize> = [vec![1], ids, vec![9]].concat();
            let glass = order.iter().map(|id| 100 + id);
            assert_eq!(*draws.lock().unwrap(), order.iter().copied().chain(glass).collect::<Vec<_>>());
        }
    }
}
