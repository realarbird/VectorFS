//! The contract between the frame graph and everything that draws geometry. Terrain, scenery,
//! airports and the aircraft live in other crates and plug in as [`GeometryPass`]es that write the
//! G-buffer; the renderer lights the result.
//!
//! World space is ECEF axes translated so the eye is at the origin, in metres. Callers subtract the
//! eye in f64 before converting to f32, so precision holds at any distance from the Earth's centre.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Vec3, Vec4};

use crate::gpu::Gpu;
use crate::hot::{Reloads, Shader};

/// rgb: base colour (sRGB encoded), a: ambient occlusion.
pub const GBUFFER_ALBEDO: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// xyz: unit surface normal in ECEF axes, w: perceptual roughness.
pub const GBUFFER_NORMAL: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// xy: screen-space motion in NDC units since last frame.
pub const GBUFFER_MOTION: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
/// rgb: radiance the surface emits itself, in the frame's linear units ([`NITS_PER_UNIT`]).
/// Surfaces that emit nothing write zero. a: how much specular reflection the surface has, from 0
/// (none: Lambertian only, as photographed ground wants) to 1 (a dielectric's full GGX reflection
/// of the sun and sky at the normal's roughness).
pub const GBUFFER_EMISSIVE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Luminance, in cd/m², of one unit of the frame's linear radiance. The sun's illuminance outside
/// the atmosphere is the unit of irradiance, about 128 000 lux, so a white Lambertian surface
/// under it has radiance 1/π, about 40 000 cd/m².
pub const NITS_PER_UNIT: f32 = 128_000.0;
/// Reversed Z with an infinite far plane: cleared to 0, nearer is larger, compare `Greater`.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const DEPTH_COMPARE: wgpu::CompareFunction = wgpu::CompareFunction::Greater;

/// WGSL declaration of the shared view uniform. Prepend it to any shader that binds the view.
pub const VIEW_WGSL: Shader = crate::shader!("shaders/view.wgsl");
/// Low-visibility haze (`fog_through`), for passes that draw into the frame: prepend after
/// [`VIEW_WGSL`] in a shader that declares `view`.
pub const FOG_WGSL: Shader = crate::shader!("shaders/fog.wgsl");
/// WGSL declaration of the forward light at group 3, for transparent surfaces. Prepend it after
/// [`VIEW_WGSL`].
pub const FORWARD_WGSL: Shader = crate::shader!("shaders/forward.wgsl");

/// Layout of the forward light bind group, group 3 of every transparent pipeline. Identical
/// layouts are interchangeable, so a pass can make its own.
pub fn forward_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("forward light"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

/// Layout of the G-buffer the lamp light reads, group 2 of every lamp light pipeline: albedo,
/// normal and depth. Identical layouts are interchangeable, so a pass can make its own.
pub fn lamp_light_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let texture = |binding, sample_type| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let float = wgpu::TextureSampleType::Float { filterable: true };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("lamp light"),
        entries: &[
            texture(0, float),
            texture(1, float),
            texture(2, wgpu::TextureSampleType::Depth),
            texture(3, float),
        ],
    })
}

/// The G-buffer as a decal reads it: emissive, normal and depth.
pub fn decal_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let texture = |binding, sample_type| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let float = wgpu::TextureSampleType::Float { filterable: true };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("decals"),
        entries: &[texture(0, float), texture(1, float), texture(2, wgpu::TextureSampleType::Depth)],
    })
}

/// The G-buffer as a wet decal reads it: depth alone.
pub fn wet_decal_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("wet decals"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    })
}

/// The colour targets of a wet decal: the G-buffer's normal, its alpha (roughness) the lower of
/// the two, and emissive, its alpha (the mirror's share) the higher; their colours untouched.
pub fn wet_decal_targets() -> [Option<wgpu::ColorTargetState>; 2] {
    let keep = |format, operation| {
        let component = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation,
        };
        Some(wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState { color: component, alpha: component }),
            write_mask: wgpu::ColorWrites::ALPHA,
        })
    };
    [keep(GBUFFER_NORMAL, wgpu::BlendOperation::Min), keep(GBUFFER_EMISSIVE, wgpu::BlendOperation::Max)]
}

/// The colour target of a decal: its albedo over the G-buffer's by its alpha, the occlusion kept.
pub fn decal_target() -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format: GBUFFER_ALBEDO,
        blend: Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        }),
        write_mask: wgpu::ColorWrites::COLOR,
    }
}

/// The depth state of a decal: drawn by its volume's back faces (cull the front ones) wherever
/// they lie at or behind the surface, writing nothing.
pub fn decal_depth_state() -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::LessEqual),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

/// The colour target of the lamp light: its light added to the lit frame.
pub fn lamp_light_target() -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format: crate::renderer::HDR_FORMAT,
        blend: Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        }),
        write_mask: wgpu::ColorWrites::ALL,
    }
}

/// The colour target of every transparent pipeline: premultiplied over the lit frame.
pub fn transparent_target() -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format: crate::renderer::HDR_FORMAT,
        blend: Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        }),
        write_mask: wgpu::ColorWrites::ALL,
    }
}

/// Depth state of every transparent pipeline: tested against the opaque frame, never written.
pub fn transparent_depth_state() -> wgpu::DepthStencilState {
    wgpu::DepthStencilState { depth_write_enabled: Some(false), ..depth_state() }
}

/// Matches `View` in shaders/view.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct ViewUniform {
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub prev_view_proj: [[f32; 4]; 4],
    pub ecef_to_local: [[f32; 4]; 4],
    pub sun_ecef: [f32; 4],
    pub sun_local: [f32; 4],
    pub viewport: [f32; 4],
    pub eye: [f32; 4],
    pub shadow: [[f32; 4]; 4],
    pub shadow_params: [f32; 4],
    pub cascades: [[[f32; 4]; 4]; 3],
    /// xyz: where each cascade ends, metres from the eye; w: 1 when they hold this frame's terrain.
    pub cascade_splits: [f32; 4],
    /// xyz: each cascade's texel size, metres.
    pub cascade_texels: [f32; 4],
    /// x: mip bias for surface textures, log2 of the render scale (0 at full size). y: how wet
    /// paved surfaces are, 0 to 1. z: how wet transparent glass is, 0 to 1 (following falling rain
    /// unless overridden by `Renderer::set_surface_rain`). w: how much snow lies on the ground, 0
    /// to 1.
    pub detail: [f32; 4],
    /// xyz: the surface wind's velocity in ECEF axes, m/s, towards where it blows. w: the
    /// animation clock, seconds, wrapping every [`crate::CLOCK_WRAP_S`].
    pub environment: [f32; 4],
    /// xyz: towards the moon's centre from the eye, east-north-up; w: its angular radius,
    /// radians, 0 when there is no moon to draw.
    pub moon: [f32; 4],
    /// x: the low-visibility haze's extinction per metre past the clear atmosphere's, 0 for none;
    /// y: its layer's top, metres above the ellipsoid; z: the eye's height above the ellipsoid.
    pub fog: [f32; 4],
    /// x: the day of the year the ground shows, 0 (1 January) to 365, or negative for none
    /// ([`crate::Renderer::set_season`]); y: the eye's geodetic latitude, radians.
    pub season: [f32; 4],
    /// The day's snow map ([`crate::Renderer::set_snow_map`]): x, y: the eye's east and north of
    /// its centre, metres; z: its texture coordinates per metre; w: 1 when it holds any snow.
    pub snow_map: [f32; 4],
    /// xyz: the map's east, ECEF axes; w: a cell's side, metres.
    pub snow_east: [f32; 4],
    /// xyz: the map's north, ECEF axes.
    pub snow_north: [f32; 4],
}

/// What geometry passes need to place themselves this frame.
#[derive(Clone, Copy, Debug)]
pub struct FrameView {
    /// Eye position in ECEF metres. Subtract it in f64 before uploading positions.
    pub eye_ecef: DVec3,
    pub view_proj: Mat4,
    /// Unit vector toward the sun in ECEF axes.
    pub sun_ecef: Vec3,
    pub frame: u64,
    /// Render target size in pixels: what a pixel-sized mark must cover.
    pub viewport: (u32, u32),
    /// The size frames are shown at, the viewport's unless the scene renders smaller and is
    /// upscaled. Level of detail follows it, so upscaling keeps the output's detail.
    pub output: (u32, u32),
    /// Vertical field of view in radians.
    pub fov_y: f32,
    /// The terrain's sun shadow cascades, whenever the sun is up.
    pub cascades: Option<CascadeViews>,
    /// Seconds since the last frame, as the frame's inputs give it, for anything animated on the
    /// display's clock rather than the simulation's.
    pub dt: f32,
}

/// The terrain's sun shadow cascades for one frame, so a pass can choose what casts into each
/// independently of what the camera sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CascadeViews {
    /// Each cascade's light view-projection for eye-relative positions, nearest first. Its box
    /// is x and y in -1 to 1 and depth in 0 to 1.
    pub matrices: [Mat4; 3],
    /// Each cascade's texel size, metres.
    pub texels: [f32; 3],
}

impl CascadeViews {
    /// Whether a sphere of `radius` metres around `relative` (eye-relative) touches cascade
    /// `index`'s box. The map is affine, so a sphere reaches along each of the box's axes by its
    /// radius times the length of that row.
    pub fn touches(&self, index: usize, relative: Vec3, radius: f32) -> bool {
        let m = self.matrices[index];
        let p = relative.extend(1.0);
        let reach = |row: Vec4| radius * row.truncate().length();
        let (x, y, z) = (m.row(0), m.row(1), m.row(2));
        x.dot(p).abs() <= 1.0 + reach(x)
            && y.dot(p).abs() <= 1.0 + reach(y)
            && z.dot(p) >= -reach(z)
            && z.dot(p) <= 1.0 + reach(z)
    }
}

impl FrameView {
    /// Output pixels covered by one metre seen face-on at one metre distance, vertically.
    pub fn pixels_per_radian(&self) -> f32 {
        self.output.1 as f32 / (2.0 * (self.fov_y * 0.5).tan())
    }
}

/// A source of opaque geometry. `draw` runs inside the G-buffer pass with the view bound at group 0;
/// pipelines must target [`GBUFFER_ALBEDO`], [`GBUFFER_NORMAL`], [`GBUFFER_MOTION`] and
/// [`GBUFFER_EMISSIVE`] in that order, with [`DEPTH_FORMAT`] and [`DEPTH_COMPARE`]. Every
/// pipeline writes all four, zero emission included, so a nearer surface always replaces what
/// a farther one emitted.
pub trait GeometryPass {
    /// Uploads whatever changed for this frame. Called before the G-buffer pass begins.
    fn prepare(&mut self, gpu: &Gpu, view: &FrameView);
    fn draw(&self, pass: &mut wgpu::RenderPass<'_>);
    /// Draws whatever casts into `target`, a sun shadow map: depth only, format
    /// [`crate::SHADOW_FORMAT`], compare `LessEqual`, no colour targets. Group 0 holds a view whose
    /// `view_proj` is the light's, for the same eye-relative positions `draw` uses. The aircraft
    /// draws into [`crate::ShadowTarget::Aircraft`] and the ground into the terrain cascades.
    /// Passes that cast nothing leave the default.
    fn draw_shadow(&self, _pass: &mut wgpu::RenderPass<'_>, _target: crate::ShadowTarget) {}
    /// Draws transparent surfaces over the lit frame, after the clouds and before temporal
    /// anti-aliasing. Group 0 holds the view and group 3 the forward light ([`FORWARD_WGSL`],
    /// [`forward_layout`]); use [`transparent_target`] and [`transparent_depth_state`]. Output is
    /// premultiplied: radiance the surface adds, and how much of what's behind it it hides.
    fn draw_transparent(&self, _pass: &mut wgpu::RenderPass<'_>) {}
    /// Lays decals on the surfaces the G-buffer holds, once every pass has drawn into it and
    /// before anything reads it: blended over its albedo (colour only: its alpha, the baked
    /// occlusion, stays), with its depth attached read-only. Group 0 holds the view and group 2
    /// the G-buffer's emissive, normal and depth ([`decal_layout`]), from which a decal finds the
    /// surface at each pixel. Use [`decal_target`] and [`decal_depth_state`], which draws a
    /// decal's volume by its back faces wherever they lie at or behind the surface. Passes
    /// without decals leave the default.
    fn draw_decals(&self, _pass: &mut wgpu::RenderPass<'_>) {}
    /// Lays the wet finish of the pass's decals, after [`GeometryPass::draw_decals`] and only
    /// while the frame is wet ([`crate::Renderer::set_wetness`]): their roughness into the
    /// G-buffer normal's alpha, the lower kept, and the share of mirror reflection they ask for
    /// into the emissive alpha, the higher kept, so water and glass stay as they are. Group 2
    /// holds only the depth ([`wet_decal_layout`]), as the normal and emissive are written; a
    /// decal tells the ground's facing from the depth. Use [`wet_decal_targets`] and
    /// [`decal_depth_state`]. Passes without decals leave the default.
    fn draw_wet_decals(&self, _pass: &mut wgpu::RenderPass<'_>) {}
    /// Lights the frame's surfaces with the pass's lamps, after the resolve and before the
    /// clouds: additive into the lit frame, with no depth attachment. Group 0 holds the view and
    /// group 2 the G-buffer's albedo, normal, depth and emissive ([`lamp_light_layout`]), which
    /// the light reads to find and light each pixel's surface, diffusely and, where it asks for
    /// a mirror, in reflection. Passes without lamps leave the default.
    fn draw_lamp_light(&self, _pass: &mut wgpu::RenderPass<'_>) {}
    /// The light the pass's lamps send up ([`crate::Uplight`]), which lights a cloud layer's base
    /// at night and, off it, the ground round about: the set, with a serial that changes whenever
    /// the set does. The renderer asks every frame and takes a new set only when the serial is new.
    /// Passes without lamps leave the default.
    fn uplight(&self) -> Option<(u64, std::sync::Arc<[crate::Uplight]>)> {
        None
    }
    /// Refreshes every [`crate::Hot`] pipeline the pass has, for shader hot reload. Passes without
    /// any leave the default.
    fn reload(&mut self, _gpu: &Gpu, _reloads: &mut Reloads) {}
}

/// A display-space layer drawn after tone mapping, such as the UI. `target` is the sRGB output the
/// frame was tone mapped into, `size` its pixel size. Record into `encoder` and composite over what
/// is already there; vello-style renderers draw into their own texture and blend it on.
pub trait OverlayPass {
    fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
    );
}

/// Colour targets every geometry pipeline writes, in attachment order.
pub fn gbuffer_targets() -> [Option<wgpu::ColorTargetState>; 4] {
    [
        Some(GBUFFER_ALBEDO.into()),
        Some(GBUFFER_NORMAL.into()),
        Some(GBUFFER_MOTION.into()),
        Some(GBUFFER_EMISSIVE.into()),
    ]
}

/// Depth state every opaque geometry pipeline uses.
pub fn depth_state() -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(true),
        depth_compare: Some(DEPTH_COMPARE),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

/// Size-dependent render targets.
pub(crate) struct Targets {
    pub width: u32,
    pub height: u32,
    pub hdr: wgpu::TextureView,
    /// The texture behind `hdr`, which the temporal pass copies its result into and the
    /// reflections and rainy transparent pass copy the lit frame from.
    pub hdr_texture: wgpu::Texture,
    /// Scratch copy of the lit HDR frame, shared between screen-space reflections (before the
    /// reflections pass) and refractive transparent surfaces (before the transparent pass when
    /// raining). Zero extra VRAM over reflections alone.
    pub lit_texture: wgpu::Texture,
    pub lit: wgpu::TextureView,
    pub albedo: wgpu::TextureView,
    pub normal: wgpu::TextureView,
    pub motion: wgpu::TextureView,
    pub emissive: wgpu::TextureView,
    pub depth: wgpu::TextureView,
}

impl Targets {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let target = |label, format| {
            gpu.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let hdr_texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hdr"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: crate::renderer::HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let lit_texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lit frame copy"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: crate::renderer::HDR_FORMAT,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        Self {
            width,
            height,
            hdr: hdr_texture.create_view(&wgpu::TextureViewDescriptor::default()),
            hdr_texture,
            lit: lit_texture.create_view(&wgpu::TextureViewDescriptor::default()),
            lit_texture,
            albedo: target("gbuffer albedo", GBUFFER_ALBEDO),
            normal: target("gbuffer normal", GBUFFER_NORMAL),
            motion: target("gbuffer motion", GBUFFER_MOTION),
            emissive: target("gbuffer emissive", GBUFFER_EMISSIVE),
            depth: target("depth", DEPTH_FORMAT),
        }
    }
}

#[cfg(test)]
mod tests {
    /// The shaders wrap the animation clock where the renderer does.
    #[test]
    fn the_view_shader_wraps_the_clock_as_the_renderer_does() {
        let line = format!("const CLOCK_WRAP_S: f32 = {:.1};", crate::CLOCK_WRAP_S);
        assert!(super::VIEW_WGSL.text.contains(&line), "{line} not in view.wgsl");
    }
}
