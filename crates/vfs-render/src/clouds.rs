//! The cloud layers (`shaders/clouds.wgsl`), marched at half resolution after the resolve and
//! laid over it before the temporal pass, which averages out the march's per-frame dither. Before
//! the resolve they draw their shadow map (`CloudShadowMap`), which the resolve reads to dim the
//! sun. One layer has pipelines of its own; up to three share another set, made for them
//! (docs/design/m8-cloud-drawing.md).

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

use crate::Uplight;
use crate::atmosphere::{ATMOSPHERE, Atmosphere, texture_entry, uniform_entry};
use crate::cloud_noise::{self, NOISE_SIZE};
use crate::frame::{FOG_WGSL, Targets, VIEW_WGSL};
use crate::glow::{GLOW_REACH_M, Glow, glow_level, glow_texture};
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader};
use crate::renderer::HDR_FORMAT;
use crate::timing::Timer;

const CLOUDS: Shader = crate::shader!("shaders/clouds.wgsl");
/// The cloud shadow map's uniform, shared with the resolve.
pub(crate) const CLOUD_SHADOW: Shader = crate::shader!("shaders/cloud_shadow.wgsl");
/// The light under the layer and in the haze, shared with the resolve.
pub(crate) const HAZE_LIGHT: Shader = crate::shader!("shaders/haze_light.wgsl");
/// Texels across the cloud shadow map.
const SHADOW_SIZE: u32 = 512;
/// How far the map reaches from its centre under the eye to an edge, metres: 94 m texels, fine
/// beside cumulus a few kilometres across. Ground whose sun ray meets the base farther off is lit.
const SHADOW_REACH_M: f64 = 24_000.0;
/// The map's texels lie on a plane fixed near the eye, so they stay put as it moves; the plane
/// moves once the eye is this far from where it was fixed.
const SHADOW_PLANE_REACH_M: f64 = 30_000.0;
/// A channel for each layer, the lowest in red, and one to spare.
const SHADOW_MAP_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The shadow map's and the marches' uses; the tests copy them out too.
const DRAWN_AND_READ: wgpu::TextureUsages = {
    let uses = wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING);
    if cfg!(test) { uses.union(wgpu::TextureUsages::COPY_SRC) } else { uses }
};
/// Full-size pixels across one march pixel.
const MARCH_SCALE: u32 = 2;
const STEPS: f32 = 48.0;
/// How many layers can lie above the lowest.
const MOST_ABOVE: usize = 2;
/// The depth the shader's density is set for, metres. A thinner layer is that much denser, up to
/// `DENSEST` times, or an overcast would be see-through.
const FULL_DEPTH_M: f32 = 1_500.0;
const DENSEST: f32 = 5.0;
/// How far along in the noise each layer above the lowest is drawn from, metres on each ECEF axis.
/// The coverage pattern is 46 km across and one layer's gaps lie under another's where both read it
/// at one place; half a pattern along they have nothing to do with each other.
pub(crate) const SHIFTS: [DVec3; MOST_ABOVE] =
    [DVec3::splat(23_000.0), DVec3::new(9_700.0, 23_900.0, 33_100.0)];
/// With several layers no step of the march is shorter than this, metres: looking up, one layer's
/// 48 steps are far finer than shows.
const SHORTEST_STEP_M: f32 = 60.0;
/// Noise scales in metres, as in the shader; the drift wraps at each so it stays precise.
const SHAPE_SCALE: f64 = 5200.0;
const DETAIL_SCALE: f64 = 610.0;
const COVERAGE_SCALE: f64 = 46_000.0;
/// How many times smaller a middle layer's cells are ([`CloudAbove::finer`]).
const FINER: f64 = 2.5;
/// The last is the shape noise's again, for the finer cells: they'd jump each time a tile of the others'
/// is crossed, as that's no whole number of theirs.
const SCALES: [f64; 4] = [SHAPE_SCALE, DETAIL_SCALE, COVERAGE_SCALE, SHAPE_SCALE / FINER];
/// High thin cloud, cirrus, a sheet of ice streaks above the cumulus (`CloudLayer::cirrus`): the
/// noise volume spans `CIRRUS_SCALE` metres of it across the streaks and `CIRRUS_STRETCH` times
/// that along them. Its streaks lie along the winds aloft, not the ones at the ground, and those
/// blow mostly from the west at mid-latitudes, so they run east and west, drifting east at
/// `CIRRUS_WIND_MPS`. The direction is fixed where the sheet is first drawn, so the pattern never
/// swims; it moves on only after a long way (`CIRRUS_ANCHOR_REACH_M`). Estimates.
const CIRRUS_SCALE: f64 = 24_000.0;
const CIRRUS_STRETCH: f64 = 4.0;
const CIRRUS_WIND_MPS: f64 = 30.0;
const CIRRUS_ANCHOR_REACH_M: f64 = 2_000_000.0;

/// Carries each noise scale's drift `dt` seconds further along `wind`, wrapped at its scale.
fn advance(drift: &mut [DVec3; 4], wind: Vec3, dt: f32) {
    let step = wind.as_dvec3() * f64::from(dt.clamp(0.0, 1.0));
    for (drift, scale) in drift.iter_mut().zip(SCALES) {
        *drift = (*drift + step).map(|c| c.rem_euclid(scale));
    }
}

/// What the shader adds to an eye-relative point `p` to look up each noise scale. The march
/// reads the field at the world point `eye + p` carried back by the wind's drift, so the layer
/// stays put as the eye flies and its features move downwind. Formed and wrapped in f64: the eye
/// is thousands of kilometres from the ECEF origin, more than f32 holds to a metre.
fn noise_offsets(eye_ecef: DVec3, drift: &[DVec3; 4]) -> [Vec3; 4] {
    std::array::from_fn(|i| (eye_ecef - drift[i]).map(|c| c.rem_euclid(SCALES[i])).as_vec3())
}

/// The same for one layer, the shape's by the size of its cells, and how many of the shape noise's tiles
/// lie in `SHAPE_SCALE`.
fn layer_offsets(eye_ecef: DVec3, drift: &[DVec3; 4], finer: bool) -> ([Vec3; 3], f32) {
    let [shape, detail, cover, fine] = noise_offsets(eye_ecef, drift);
    if finer { ([fine, detail, cover], FINER as f32) } else { ([shape, detail, cover], 1.0) }
}

/// A cloud layer, in metres above the ellipsoid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CloudLayer {
    pub base_m: f32,
    pub top_m: f32,
    /// The ground under the eye: rays stop there.
    pub ground_m: f32,
    /// 0 clear to 1 overcast.
    pub coverage: f32,
    /// Distant cloud fades with it.
    pub visibility_m: f32,
    /// What the layer drifts with, m/s in ECEF axes.
    pub wind_ecef: Vec3,
    /// Cirrus above it, its cover 0 to 1 (none at 0), and its height above the ellipsoid. With
    /// cirrus but no cumulus cover the layer draws the cirrus alone.
    pub cirrus: f32,
    pub cirrus_m: f32,
}

/// A layer above the lowest, in metres above the ellipsoid. It drifts, fades and is lit as the
/// lowest is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CloudAbove {
    pub base_m: f32,
    pub top_m: f32,
    /// Its own cover, 0 clear to 1 overcast, whatever lies under it.
    pub coverage: f32,
    /// Whether its cells are a middle cloud's, small.
    pub finer: bool,
}

/// Whether `layer` with `above` goes through several layers' pipelines. One layer handed over alone
/// doesn't, whatever its depth.
fn several(layer: &CloudLayer, finer: bool, above: Option<&[CloudAbove]>) -> bool {
    let depth = layer.top_m - layer.base_m;
    above.is_some_and(|above| !above.is_empty() || finer || (depth - FULL_DEPTH_M).abs() > 1.0)
}

/// How many times the shader's own density a layer `depth_m` deep has.
fn density_for(depth_m: f32) -> f32 {
    (FULL_DEPTH_M / depth_m.max(1.0)).clamp(1.0, DENSEST)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    up: [f32; 4],
    layer: [f32; 4],
    shape_offset: [f32; 4],
    detail_offset: [f32; 4],
    cover_offset: [f32; 4],
    march: [f32; 4],
    /// xyz: where the eye's point falls in the cirrus noise, wrapped at the volume's period; w:
    /// the cirrus cover.
    cirrus_offset: [f32; 4],
    /// The rows of the matrix taking an eye-relative point, metres, into the cirrus noise; the
    /// first's w: the sheet's height above the ellipsoid.
    cirrus_x: [f32; 4],
    cirrus_y: [f32; 4],
    cirrus_z: [f32; 4],
    /// Each layer above the lowest's own shape, detail and coverage offsets.
    above: [[[f32; 4]; 3]; MOST_ABOVE],
}

/// Where the cirrus offset wraps: a whole period of every lookup the shader makes from it.
const CIRRUS_WRAP: f64 = 2.0;

/// Where the cirrus pattern is fixed: a point near where it was first drawn, and the matrix that
/// takes a point's offset from it into the noise, compressing it along the local east so the
/// noise's features draw out that way.
#[derive(Clone, Copy, Debug)]
struct CirrusAnchor {
    origin: DVec3,
    to_noise: glam::DMat3,
    /// How far the winds aloft have carried the sheet, metres.
    drift: DVec3,
}

impl CirrusAnchor {
    fn at(origin: DVec3) -> Self {
        let up = origin.normalize();
        let east = DVec3::Z.cross(up).try_normalize().unwrap_or(DVec3::X);
        let squeeze = glam::DMat3::IDENTITY
            - (1.0 - 1.0 / CIRRUS_STRETCH)
                * glam::DMat3::from_cols(east * east.x, east * east.y, east * east.z);
        Self { origin, to_noise: squeeze * (1.0 / CIRRUS_SCALE), drift: DVec3::ZERO }
    }
    /// Where `eye` falls in the noise, formed in f64 and wrapped at two: the noise repeats every
    /// one, and the shader's bend reads it at half the scale (`q * 0.5`), which repeats every two.
    /// Wrapped at one, the bend jumped by half its period across the whole sky each time the
    /// drift crossed a whole number, every 24 km of it (Antigravity's review).
    fn offset(&self, eye: DVec3) -> Vec3 {
        (self.to_noise * (eye - self.origin - self.drift)).map(|c| c.rem_euclid(CIRRUS_WRAP)).as_vec3()
    }
}

/// The three passes for one layer, or for several.
struct Passes {
    march: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
}

struct CloudPipelines {
    one: Passes,
    several: Passes,
}

/// What only several layers need, made the first time there are some.
struct AboveTargets {
    marches: [wgpu::TextureView; MOST_ABOVE],
    composite_group: wgpu::BindGroup,
}

/// Matches `CloudShadow` in shaders/cloud_shadow.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShadowUniform {
    east: [f32; 4],
    north: [f32; 4],
    up: [f32; 4],
    layer: [f32; 4],
    glow: [f32; 4],
    above: [[f32; 4]; MOST_ABOVE],
}

/// The cloud layer's shadow: how much sunlight gets through the layer, on its base around the
/// eye. The clouds draw it each frame before the resolve, which reads it; with no layer its
/// uniform says so and the resolve leaves the sun alone.
pub(crate) struct CloudShadowMap {
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub uniform: wgpu::Buffer,
    /// The light the lamps below send up onto the layer's base (glow.rs), and a view of it.
    pub glow: wgpu::Texture,
    pub glow_view: wgpu::TextureView,
}

impl CloudShadowMap {
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("cloud shadow"),
                size: wgpu::Extent3d { width: SHADOW_SIZE, height: SHADOW_SIZE, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SHADOW_MAP_FORMAT,
                usage: DRAWN_AND_READ,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        // Between levels too, for the glow map's.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud shadow"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud shadow"),
            size: size_of::<ShadowUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            // New buffers start zeroed: no layer until a frame says otherwise.
            mapped_at_creation: false,
        });
        let (glow, glow_view) = glow_texture(gpu);
        Self { view, sampler, uniform, glow, glow_view }
    }
}

/// The plane the shadow map's texels lie on: through `origin`, with its east and north.
#[derive(Clone, Copy, Debug)]
struct ShadowPlane {
    origin: DVec3,
    east: DVec3,
    north: DVec3,
}

impl ShadowPlane {
    fn at(origin: DVec3) -> Self {
        let up = origin.normalize_or(DVec3::Z);
        let east = DVec3::Z.cross(up).try_normalize().unwrap_or(DVec3::Y);
        Self { origin, east, north: up.cross(east) }
    }

    /// The eye's place along the plane's east and north from the map's centre, which snaps to
    /// whole texels: under half a texel each way.
    fn eye_offset(&self, eye_ecef: DVec3) -> [f64; 2] {
        let texel = 2.0 * SHADOW_REACH_M / f64::from(SHADOW_SIZE);
        let along = |axis: DVec3| {
            let x = (eye_ecef - self.origin).dot(axis);
            x - (x / texel).round() * texel
        };
        [along(self.east), along(self.north)]
    }
}

pub(crate) struct Clouds {
    pub layer: Option<CloudLayer>,
    /// The layers above it, lowest first; `None` draws the one with its own pipelines, however
    /// deep it is.
    above: Option<Vec<CloudAbove>>,
    /// Whether the lowest of several has a middle cloud's small cells.
    pub lowest_finer: bool,
    /// The shortest step of several layers' march, metres (`SHORTEST_STEP_M`).
    pub(crate) shortest_step_m: f32,
    /// Sends one layer through several layers' pipelines, for the tests that compare them.
    #[cfg(test)]
    pub(crate) always_several: bool,
    shadow_plane: Option<ShadowPlane>,
    /// The lamps' light going up, onto the layer's base.
    glow: Glow,
    /// How far the wind has carried the layer so far, metres in ECEF axes, wrapped at each
    /// noise scale.
    drift: [DVec3; 4],
    cirrus: Option<CirrusAnchor>,
    frame: u32,
    uniform: wgpu::Buffer,
    _noise: wgpu::Texture,
    noise_view: wgpu::TextureView,
    noise_sampler: wgpu::Sampler,
    clamp_sampler: wgpu::Sampler,
    march: wgpu::TextureView,
    march_layout: wgpu::BindGroupLayout,
    march_group: wgpu::BindGroup,
    shadow_layout: wgpu::BindGroupLayout,
    shadow_group: wgpu::BindGroup,
    composite_layout: wgpu::BindGroupLayout,
    composite_group: wgpu::BindGroup,
    above_layout: wgpu::BindGroupLayout,
    above_targets: Option<AboveTargets>,
    pipelines: Hot<CloudPipelines>,
}

impl Clouds {
    pub fn new(
        gpu: &Gpu,
        targets: &Targets,
        view: &wgpu::Buffer,
        atmosphere: &Atmosphere,
        shadow: &CloudShadowMap,
    ) -> Self {
        let device = &gpu.device;
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let extent = wgpu::Extent3d {
            width: NOISE_SIZE as u32,
            height: NOISE_SIZE as u32,
            depth_or_array_layers: NOISE_SIZE as u32,
        };
        let noise = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cloud noise"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rg8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            noise.as_image_copy(),
            &cloud_noise::build(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(2 * NOISE_SIZE as u32),
                rows_per_image: Some(NOISE_SIZE as u32),
            },
            extent,
        );
        let noise_view = noise.create_view(&wgpu::TextureViewDescriptor::default());
        let noise_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud noise"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let clamp_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud clamp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clouds"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let depth_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: fragment,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: fragment,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        // The shadow map's own pass can't read it, so its layout leaves it out; the march reads it
        // for the shadow one layer casts on another.
        let shadow_entries = [
            uniform_entry(0, fragment),
            uniform_entry(1, fragment),
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: fragment,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D3,
                    multisampled: false,
                },
                count: None,
            },
            sampler_entry(3),
            depth_entry(4),
            texture_entry(5, fragment),
            sampler_entry(6),
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: fragment,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            uniform_entry(10, fragment),
            sampler_entry(12),
            texture_entry(13, fragment),
        ];
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let shadow_layout = layout("cloud shadow", &shadow_entries);
        let march_layout =
            layout("cloud march", &[&shadow_entries[..], &[texture_entry(11, fragment)]].concat());
        let composite_entries = [
            uniform_entry(0, fragment),
            uniform_entry(1, fragment),
            // The noise, for the cirrus sheet drawn here.
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: fragment,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D3,
                    multisampled: false,
                },
                count: None,
            },
            sampler_entry(3),
            depth_entry(4),
            texture_entry(5, fragment),
            sampler_entry(6),
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: fragment,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            texture_entry(8, fragment),
            sampler_entry(9),
            uniform_entry(10, fragment),
            texture_entry(11, fragment),
            sampler_entry(12),
            texture_entry(13, fragment),
        ];
        let composite_layout = layout("cloud composite", &composite_entries);
        // Several layers' marches, besides the lowest's.
        let more = [texture_entry(14, fragment), texture_entry(15, fragment)];
        let above_layout = layout("cloud layers composite", &[&composite_entries[..], &more].concat());
        let layouts = [&shadow_layout, &march_layout, &composite_layout, &above_layout]
            .map(wgpu::BindGroupLayout::clone);
        let sources = vec![
            ATMOSPHERE.into(),
            VIEW_WGSL.into(),
            FOG_WGSL.into(),
            CLOUD_SHADOW.into(),
            HAZE_LIGHT.into(),
            CLOUDS.into(),
        ];
        let pipelines = Hot::new(gpu, "clouds", sources, move |gpu, source| {
            let device = &gpu.device;
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("clouds"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let pipeline = |label, layout: &wgpu::BindGroupLayout, entry, target, count| {
                let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(label),
                    bind_group_layouts: &[Some(layout)],
                    immediate_size: 0,
                });
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        targets: &vec![Some(target); count],
                    }),
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
            // Premultiplied: the cloud's light plus what shows through it. The frame's alpha, 1
            // from the resolve, keeps what shows through, so the reflections pass after it only
            // changes what the cloud leaves showing (no later pass reads the alpha).
            let over = wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
            };
            let target =
                |format, blend| wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL };
            let [shadow, march, one, several] = &layouts;
            let passes = |composite, marches, [m, c, s]: [&'static str; 3]| Passes {
                march: pipeline("cloud march", march, m, target(HDR_FORMAT, None), marches),
                composite: pipeline("cloud composite", composite, c, target(HDR_FORMAT, Some(over)), 1),
                shadow: pipeline("cloud shadow", shadow, s, target(SHADOW_MAP_FORMAT, None), 1),
            };
            CloudPipelines {
                one: passes(one, 1, ["fs_march", "fs_composite", "fs_shadow"]),
                several: passes(
                    several,
                    1 + MOST_ABOVE,
                    ["fs_march_above", "fs_composite_above", "fs_shadow_above"],
                ),
            }
        });
        let march = march_target(gpu, targets);
        let [shadow_group, march_group] = march_groups(
            gpu,
            [&shadow_layout, &march_layout],
            march_resources(view, &uniform, &noise_view, &noise_sampler, targets, atmosphere, &clamp_sampler),
            shadow,
        );
        let composite_group = composite(
            gpu,
            &composite_layout,
            CompositeResources {
                view,
                uniform: &uniform,
                targets,
                march: &march,
                above: None,
                clamp: &clamp_sampler,
                noise: &noise_view,
                noise_sampler: &noise_sampler,
            },
            atmosphere,
            shadow,
        );
        Self {
            layer: None,
            above: None,
            lowest_finer: false,
            shortest_step_m: SHORTEST_STEP_M,
            #[cfg(test)]
            always_several: false,
            shadow_plane: None,
            glow: Glow::default(),
            drift: [DVec3::ZERO; 4],
            cirrus: None,
            frame: 0,
            uniform,
            _noise: noise,
            noise_view,
            noise_sampler,
            clamp_sampler,
            march,
            march_layout,
            march_group,
            shadow_layout,
            shadow_group,
            composite_layout,
            composite_group,
            above_layout,
            above_targets: None,
            pipelines,
        }
    }

    /// Layer `i`'s march, the lowest at 0.
    #[cfg(test)]
    pub(crate) fn marched(&self, i: usize) -> &wgpu::Texture {
        match i {
            0 => self.march.texture(),
            _ => self.above_targets.as_ref().expect("several layers").marches[i - 1].texture(),
        }
    }

    /// Draws the lowest layer from `by` metres along in the noise, as the ones above are from
    /// `SHIFTS`: what the wind having blown it as far the other way would do.
    #[cfg(test)]
    pub(crate) fn shift_noise(&mut self, by: DVec3) {
        self.drift = SCALES.map(|scale| (-by).map(|c| c.rem_euclid(scale)));
    }

    pub fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipelines.refresh(gpu, reloads);
    }

    pub fn resize(
        &mut self,
        gpu: &Gpu,
        targets: &Targets,
        view: &wgpu::Buffer,
        atmosphere: &Atmosphere,
        shadow: &CloudShadowMap,
    ) {
        self.march = march_target(gpu, targets);
        [self.shadow_group, self.march_group] = march_groups(
            gpu,
            [&self.shadow_layout, &self.march_layout],
            march_resources(
                view,
                &self.uniform,
                &self.noise_view,
                &self.noise_sampler,
                targets,
                atmosphere,
                &self.clamp_sampler,
            ),
            shadow,
        );
        self.composite_group = composite(
            gpu,
            &self.composite_layout,
            self.composite_resources(view, targets, None),
            atmosphere,
            shadow,
        );
        // Made again at the new size when they're next needed.
        self.above_targets = None;
    }

    /// The layers above [`Clouds::layer`], lowest first, or `None` for that one alone, as it is
    /// drawn whatever its depth. The ones with no cover are left out, and any past the second.
    pub fn set_above(&mut self, above: Option<&[CloudAbove]>) {
        self.above = above.map(|a| a.iter().copied().filter(|l| l.coverage > 0.0).take(MOST_ABOVE).collect());
    }

    /// Whether this frame's clouds go through several layers' pipelines: there's a layer above the
    /// one, or it isn't as deep as the one layer's density is set for.
    pub(crate) fn several(&self) -> bool {
        #[cfg(test)]
        if self.always_several {
            return true;
        }
        self.layer.is_some_and(|l| l.coverage > 0.0 && several(&l, self.lowest_finer, self.above.as_deref()))
    }

    /// Makes what several layers need, when there are some and it isn't there. Comes before
    /// [`Clouds::prepare`].
    pub fn make_room(
        &mut self,
        gpu: &Gpu,
        targets: &Targets,
        view: &wgpu::Buffer,
        atmosphere: &Atmosphere,
        shadow: &CloudShadowMap,
    ) {
        if self.above_targets.is_some() || !self.several() {
            return;
        }
        let marches = [march_target(gpu, targets), march_target(gpu, targets)];
        let composite_group = composite(
            gpu,
            &self.above_layout,
            self.composite_resources(view, targets, Some(&marches)),
            atmosphere,
            shadow,
        );
        self.above_targets = Some(AboveTargets { marches, composite_group });
    }

    fn composite_resources<'a>(
        &'a self,
        view: &'a wgpu::Buffer,
        targets: &'a Targets,
        above: Option<&'a [wgpu::TextureView; MOST_ABOVE]>,
    ) -> CompositeResources<'a> {
        CompositeResources {
            view,
            uniform: &self.uniform,
            targets,
            march: &self.march,
            above,
            clamp: &self.clamp_sampler,
            noise: &self.noise_view,
            noise_sampler: &self.noise_sampler,
        }
    }

    /// Takes the passes' lamps' light going up ([`crate::GeometryPass::uplight`]), all of it.
    pub fn set_uplight(&mut self, sources: std::sync::Arc<[Uplight]>) {
        self.glow.set(sources);
    }

    /// Starts the march's per-frame dither over, as on the first frame ([`Renderer::restart`]).
    ///
    /// [`Renderer::restart`]: crate::Renderer::restart
    pub(crate) fn restart(&mut self) {
        self.frame = 0;
    }

    /// Carries the layer on by the wind and writes this frame's uniforms, the shadow map's
    /// included: zero reach with no layer, so the resolve leaves the sun alone. `eye_ecef` is the
    /// eye, `up` its up in ECEF axes and `height` its height above the ellipsoid, metres; `sun`
    /// is towards the sun, for which lamps are lit. Draws the glow map again where it changed.
    /// Comes before [`Clouds::shadow`] and [`Clouds::run`].
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        shadow: &CloudShadowMap,
        eye_ecef: DVec3,
        up: Vec3,
        height: f64,
        sun: DVec3,
        dt: f32,
    ) {
        if self.shadow_plane.is_none_or(|p| p.origin.distance(eye_ecef) > SHADOW_PLANE_REACH_M) {
            self.shadow_plane = Some(ShadowPlane::at(eye_ecef));
        }
        let plane = self.shadow_plane.unwrap_or_else(|| ShadowPlane::at(eye_ecef));
        let [east, north] = plane.eye_offset(eye_ecef);
        // The glow map lies on the same plane, centred on its origin; nothing when no lamp is lit.
        // It lights the haze round a town with no layer too.
        let lit = self.glow.update(gpu, &shadow.glow, plane.origin, [plane.east, plane.north], sun);
        let from_origin = eye_ecef - plane.origin;
        let glow = |level: f32| {
            if lit {
                [
                    from_origin.dot(plane.east) as f32,
                    from_origin.dot(plane.north) as f32,
                    GLOW_REACH_M as f32,
                    level,
                ]
            } else {
                [0.0; 4]
            }
        };
        let Some(layer) = self.layer else {
            // No layer: zero reach, so the resolve leaves the sun and sky alone.
            let frame = ShadowUniform {
                east: plane.east.as_vec3().extend(east as f32).to_array(),
                north: plane.north.as_vec3().extend(north as f32).to_array(),
                up: up.extend(height as f32).to_array(),
                layer: [0.0; 4],
                glow: glow(0.0),
                above: [[0.0; 4]; MOST_ABOVE],
            };
            gpu.queue.write_buffer(&shadow.uniform, 0, bytemuck::bytes_of(&frame));
            return;
        };
        let top = layer.top_m.max(layer.base_m + 1.0);
        // Cirrus alone casts no shadow worth drawing, nor dims the sky's light: the resolve
        // treats it as no layer.
        let cumulus = layer.coverage > 0.0;
        let mut above = [[0.0; 4]; MOST_ABOVE];
        if cumulus {
            for (slot, l) in above.iter_mut().zip(self.above.iter().flatten()) {
                let top = l.top_m.max(l.base_m + 1.0);
                *slot = [l.base_m, top, density_for(top - l.base_m), l.coverage.min(1.0)];
            }
        }
        let frame = ShadowUniform {
            east: plane.east.as_vec3().extend(east as f32).to_array(),
            north: plane.north.as_vec3().extend(north as f32).to_array(),
            up: up.extend(height as f32).to_array(),
            layer: if cumulus {
                [layer.base_m, top, SHADOW_REACH_M as f32, layer.coverage.clamp(0.0, 1.0)]
            } else {
                [0.0; 4]
            },
            glow: glow(if cumulus { glow_level(f64::from(layer.base_m - layer.ground_m)) } else { 0.0 }),
            above,
        };
        gpu.queue.write_buffer(&shadow.uniform, 0, bytemuck::bytes_of(&frame));
        advance(&mut self.drift, layer.wind_ecef, dt);
        let ([shape, detail, cover], finer) =
            layer_offsets(eye_ecef, &self.drift, self.lowest_finer && self.several());
        let above_finer: [bool; MOST_ABOVE] =
            std::array::from_fn(|i| self.above.iter().flatten().nth(i).is_some_and(|l| l.finer));
        if self.cirrus.is_none_or(|a| a.origin.distance(eye_ecef) > CIRRUS_ANCHOR_REACH_M) {
            self.cirrus = Some(CirrusAnchor::at(eye_ecef));
        }
        let anchor = self.cirrus.as_mut().expect("set above");
        let east = DVec3::Z.cross(anchor.origin.normalize()).try_normalize().unwrap_or(DVec3::X);
        anchor.drift += east * CIRRUS_WIND_MPS * f64::from(dt.clamp(0.0, 1.0));
        let rows = anchor.to_noise.transpose();
        let uniform = Uniform {
            up: up.extend(height as f32).to_array(),
            layer: [
                layer.base_m,
                layer.top_m.max(layer.base_m + 1.0),
                layer.ground_m,
                layer.coverage.clamp(0.0, 1.0),
            ],
            shape_offset: shape.extend(layer.visibility_m.max(1.0)).to_array(),
            detail_offset: detail.extend(self.frame as f32).to_array(),
            cover_offset: cover.extend(STEPS).to_array(),
            march: [MARCH_SCALE as f32, density_for(top - layer.base_m), self.shortest_step_m, finer],
            cirrus_offset: anchor.offset(eye_ecef).extend(layer.cirrus.clamp(0.0, 1.0)).to_array(),
            cirrus_x: rows.x_axis.as_vec3().extend(layer.cirrus_m).to_array(),
            cirrus_y: rows.y_axis.as_vec3().extend(0.0).to_array(),
            cirrus_z: rows.z_axis.as_vec3().extend(0.0).to_array(),
            above: std::array::from_fn(|i| {
                let (offsets, finer) = layer_offsets(eye_ecef + SHIFTS[i], &self.drift, above_finer[i]);
                offsets.map(|offset| offset.extend(finer).to_array())
            }),
        };
        self.frame = (self.frame + 1) % 1024;
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    fn passes(&self) -> &Passes {
        if self.several() { &self.pipelines.several } else { &self.pipelines.one }
    }

    /// Draws the shadow map the resolve reads, when there is a layer.
    pub fn shadow(&self, encoder: &mut wgpu::CommandEncoder, shadow: &CloudShadowMap, timer: &mut Timer) {
        if self.layer.is_none_or(|l| l.coverage <= 0.0) {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cloud shadow"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &shadow.view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            timestamp_writes: timer.render("cloud shadow"),
            ..Default::default()
        });
        pass.set_pipeline(&self.passes().shadow);
        pass.set_bind_group(0, &self.shadow_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Marches the layer and lays it over `targets.hdr`, from the uniforms [`Clouds::prepare`]
    /// wrote.
    pub fn run(&mut self, encoder: &mut wgpu::CommandEncoder, targets: &Targets, timer: &mut Timer) {
        if self.layer.is_none() {
            return;
        }
        let above = self.above_targets.as_ref().filter(|_| self.several());
        let composite_group = above.map_or(&self.composite_group, |a| &a.composite_group);
        let marches: Vec<_> = std::iter::once(&self.march)
            .chain(above.iter().flat_map(|a| &a.marches))
            .map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })
            })
            .collect();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cloud march"),
            color_attachments: &marches,
            timestamp_writes: timer.render("clouds"),
            ..Default::default()
        });
        pass.set_pipeline(&self.passes().march);
        pass.set_bind_group(0, &self.march_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cloud composite"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.hdr,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            timestamp_writes: timer.render("clouds"),
            ..Default::default()
        });
        pass.set_pipeline(&self.passes().composite);
        pass.set_bind_group(0, composite_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn march_target(gpu: &Gpu, targets: &Targets) -> wgpu::TextureView {
    gpu.device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("cloud march"),
            size: wgpu::Extent3d {
                width: targets.width.div_ceil(MARCH_SCALE),
                height: targets.height.div_ceil(MARCH_SCALE),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: DRAWN_AND_READ,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn march_resources<'a>(
    view: &'a wgpu::Buffer,
    uniform: &'a wgpu::Buffer,
    noise: &'a wgpu::TextureView,
    noise_sampler: &'a wgpu::Sampler,
    targets: &'a Targets,
    atmosphere: &'a Atmosphere,
    clamp: &'a wgpu::Sampler,
) -> [wgpu::BindingResource<'a>; 8] {
    [
        view.as_entire_binding(),
        uniform.as_entire_binding(),
        wgpu::BindingResource::TextureView(noise),
        wgpu::BindingResource::Sampler(noise_sampler),
        wgpu::BindingResource::TextureView(&targets.depth),
        wgpu::BindingResource::TextureView(&atmosphere.transmittance),
        wgpu::BindingResource::Sampler(clamp),
        atmosphere.irradiance.as_entire_binding(),
    ]
}

/// The shadow map's group and the march's: `resources` at bindings 0 to 7, the shadow map's uniform
/// at 10 and the glow map at 13 with the shadow map's sampler at 12; and in the march's the map
/// itself at 11.
fn march_groups(
    gpu: &Gpu,
    layouts: [&wgpu::BindGroupLayout; 2],
    resources: [wgpu::BindingResource<'_>; 8],
    shadow: &CloudShadowMap,
) -> [wgpu::BindGroup; 2] {
    let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let mut entries: Vec<wgpu::BindGroupEntry> =
        (0..).zip(resources).map(|(binding, resource)| entry(binding, resource)).collect();
    entries.push(entry(10, shadow.uniform.as_entire_binding()));
    entries.push(entry(12, wgpu::BindingResource::Sampler(&shadow.sampler)));
    entries.push(entry(13, wgpu::BindingResource::TextureView(&shadow.glow_view)));
    let group = |label, layout, entries: &[wgpu::BindGroupEntry]| {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout, entries })
    };
    let own = group("cloud shadow", layouts[0], &entries);
    entries.push(entry(11, wgpu::BindingResource::TextureView(&shadow.view)));
    [own, group("cloud march", layouts[1], &entries)]
}

/// What the composite reads of the clouds' own.
struct CompositeResources<'a> {
    view: &'a wgpu::Buffer,
    uniform: &'a wgpu::Buffer,
    targets: &'a Targets,
    march: &'a wgpu::TextureView,
    /// The marches of the layers above, with several.
    above: Option<&'a [wgpu::TextureView; MOST_ABOVE]>,
    clamp: &'a wgpu::Sampler,
    noise: &'a wgpu::TextureView,
    noise_sampler: &'a wgpu::Sampler,
}

/// The composite group: the march's result over the frame, and what the haze's light needs of
/// the atmosphere and the cloud shadow map.
fn composite(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    own: CompositeResources<'_>,
    atmosphere: &Atmosphere,
    shadow: &CloudShadowMap,
) -> wgpu::BindGroup {
    let view = |view| wgpu::BindingResource::TextureView(view);
    let mut entries = vec![
        wgpu::BindGroupEntry { binding: 0, resource: own.view.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 1, resource: own.uniform.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 2, resource: view(own.noise) },
        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(own.noise_sampler) },
        wgpu::BindGroupEntry { binding: 4, resource: view(&own.targets.depth) },
        wgpu::BindGroupEntry { binding: 5, resource: view(&atmosphere.transmittance) },
        wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(own.clamp) },
        wgpu::BindGroupEntry { binding: 7, resource: atmosphere.irradiance.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 8, resource: view(own.march) },
        wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::Sampler(own.clamp) },
        wgpu::BindGroupEntry { binding: 10, resource: shadow.uniform.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 11, resource: view(&shadow.view) },
        wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::Sampler(&shadow.sampler) },
        wgpu::BindGroupEntry { binding: 13, resource: view(&shadow.glow_view) },
    ];
    for (binding, march) in (14..).zip(own.above.into_iter().flatten()) {
        entries.push(wgpu::BindGroupEntry { binding, resource: view(march) });
    }
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cloud composite"),
        layout,
        entries: &entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far apart two noise coordinates are, allowing for the wrap at `scale`.
    fn wrapped(a: Vec3, b: Vec3, scale: f64) -> f64 {
        let d = (a - b).as_dvec3().map(|c| c.rem_euclid(scale));
        d.map(|c| c.min(scale - c)).length()
    }

    /// The noise coordinate the march reads for the world point `world`.
    fn coordinate(eye: DVec3, drift: &[DVec3; 4], world: DVec3, i: usize) -> Vec3 {
        (world - eye).as_vec3() + noise_offsets(eye, drift)[i]
    }

    /// The cirrus offset wraps where every lookup the shader makes from it repeats: the noise
    /// every one and the bend's half-scale lookup every two. So drifting across a whole number
    /// moves each lookup by a whole period, and nothing jumps.
    #[test]
    fn the_cirrus_offset_wraps_at_a_whole_period_of_every_lookup() {
        let eye = DVec3::new(-1_450_000.0, -4_270_000.0, 4_390_000.0);
        let mut anchor = CirrusAnchor::at(eye);
        let wind = DVec3::new(731.0, -517.0, 263.0);
        let step = anchor.to_noise * -wind;
        let mut last = anchor.offset(eye);
        // Far enough to cross several whole numbers on every axis.
        for _ in 0..400 {
            anchor.drift += wind;
            let now = anchor.offset(eye);
            for scale in [1.0, 0.5, 2.0] {
                let moved = (now - last).as_dvec3() * scale - step * scale;
                let off = moved.map(|c| (c - c.round()).abs());
                assert!(off.max_element() < 1e-4, "the lookup at {scale} jumped by {moved:?}");
            }
            last = now;
        }
    }

    #[test]
    fn the_layer_stays_put_as_the_eye_flies() {
        let eye = DVec3::new(-1_450_000.0, -4_270_000.0, 4_390_000.0);
        let drift = [DVec3::new(130.0, -40.0, 9.0); 4];
        let world = eye + DVec3::new(2_300.0, -800.0, 3_100.0);
        for d in [DVec3::new(1_000.0, 0.0, 0.0), DVec3::new(-37.5, 610.0, 5_200.25), DVec3::splat(46_001.0)] {
            for (i, scale) in SCALES.into_iter().enumerate() {
                let before = coordinate(eye, &drift, world, i);
                let after = coordinate(eye + d, &drift, world, i);
                assert!(wrapped(before, after, scale) < 0.05, "scale {scale}, eye moved {d}");
            }
        }
    }

    #[test]
    fn the_wind_carries_cloud_downwind() {
        let eye = DVec3::new(-1_450_000.0, -4_270_000.0, 4_390_000.0);
        // Towards the east-north-east at 12 m/s, for 40 one-second frames.
        let wind = Vec3::new(9.0, -6.0, 4.0);
        let mut drift = [DVec3::ZERO; 4];
        let start = drift;
        for _ in 0..40 {
            advance(&mut drift, wind, 1.0);
        }
        let feature = eye + DVec3::new(1_200.0, 300.0, 2_900.0);
        let carried = feature + wind.as_dvec3() * 40.0;
        for (i, scale) in SCALES.into_iter().enumerate() {
            let then = coordinate(eye, &start, feature, i);
            // The same piece of cloud is now downwind of where it was, and not upwind.
            assert!(wrapped(then, coordinate(eye, &drift, carried, i), scale) < 0.05, "scale {scale}");
            let upwind = feature - wind.as_dvec3() * 40.0;
            assert!(wrapped(then, coordinate(eye, &drift, upwind, i), scale) > 100.0, "scale {scale}");
        }
    }

    /// The same, for either size of cells, in the noise the shader reads: as the eye flies and the wind blows
    /// across the edges of every tile, no lookup jumps.
    #[test]
    fn neither_size_of_cells_jumps_at_an_edge_of_the_noise() {
        let start = DVec3::new(-1_450_000.0, -4_270_000.0, 4_390_000.0);
        let (step, wind) = (DVec3::new(97.0, 61.0, -83.0), Vec3::new(-23.0, 41.0, 17.0));
        let feature = DVec3::new(1_200.0, 300.0, 2_900.0);
        for finer in [false, true] {
            let mut drift = [DVec3::ZERO; 4];
            let looked = |eye: DVec3, drift: &[DVec3; 4], world: DVec3| {
                let ([shape, _, _], times) = layer_offsets(eye, drift, finer);
                ((world - eye).as_vec3() + shape) / SHAPE_SCALE as f32 * times
            };
            let first = looked(start, &drift, start + feature);
            // Some 14 km each way, past several of either tile's edges.
            for n in 1..=150 {
                advance(&mut drift, wind, 1.0);
                let n = f64::from(n);
                let world = start + feature + wind.as_dvec3() * n;
                let now = looked(start + step * n, &drift, world);
                assert!(wrapped(first, now, 1.0) < 1e-3, "finer {finer}, second {n}: {first} and {now}");
            }
        }
    }

    #[test]
    fn offsets_stay_precise_far_from_the_ecef_origin() {
        let drift = [DVec3::ZERO; 4];
        let eye = DVec3::new(6_378_137.0, 0.0, 0.0);
        let nudged = eye + DVec3::new(0.01, 0.0, 0.0);
        for i in 0..3 {
            let step = noise_offsets(nudged, &drift)[i] - noise_offsets(eye, &drift)[i];
            assert!((step.x - 0.01).abs() < 0.005, "a centimetre moved the noise {}", step.x);
        }
    }
}
