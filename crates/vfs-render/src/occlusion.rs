//! Ambient occlusion from the depth and normal buffers, which the resolve applies to sky light.
//! Ground-truth ambient occlusion (Jimenez et al. 2016) at full resolution, then a depth-aware
//! 4×4 average; the temporal pass smooths what the per-frame rotation leaves.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use crate::atmosphere::{bind_group, pipeline_layout, texture_entry, uniform_entry};
use crate::frame::{Targets, VIEW_WGSL};
use crate::gpu::Gpu;
use crate::renderer::draw_fullscreen;

const OCCLUSION_WGSL: &str = include_str!("shaders/occlusion.wgsl");
const BLUR_WGSL: &str = include_str!("shaders/occlusion_blur.wgsl");
/// One slice can see more than its share, so the raw pass keeps values above one for the blur.
const RAW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// How far occluders count, in metres: the scale of a cockpit's corners and an aircraft's joints.
pub const OCCLUSION_RADIUS_M: f32 = 1.5;
/// The radius never covers more of the screen height than this, so close-up views stay cheap and
/// keep their fine detail.
const MAX_RADIUS_SCREEN: f32 = 0.08;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OcclusionUniform {
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    params: [f32; 4],
}

/// The camera this frame's occlusion is computed for.
pub(crate) struct OcclusionView {
    pub forward: Vec3,
    pub up: Vec3,
    pub fov_y: f32,
    pub frame: u64,
}

pub(crate) struct AmbientOcclusion {
    pub enabled: bool,
    uniform: wgpu::Buffer,
    /// The near plane for the blur's linear depth: x, in metres.
    near: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    blur_layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    raw: wgpu::TextureView,
    /// Sky visibility per pixel, one where nothing occludes; the resolve reads it.
    pub resolved: wgpu::TextureView,
    group: wgpu::BindGroup,
    blur_group: wgpu::BindGroup,
}

fn depth_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Depth,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn fullscreen(
    gpu: &Gpu,
    label: &str,
    source: &str,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = pipeline_layout(gpu, label, &[layout]);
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

fn target(gpu: &Gpu, targets: &Targets, label: &str, format: wgpu::TextureFormat) -> wgpu::TextureView {
    gpu.device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: targets.width, height: targets.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

impl AmbientOcclusion {
    pub fn new(gpu: &Gpu, targets: &Targets, view: &wgpu::Buffer, near_plane: f32) -> Self {
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occlusion"),
            size: size_of::<OcclusionUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let near = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occlusion near plane"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&near, 0, bytemuck::bytes_of(&[near_plane, 0.0, 0.0, 0.0]));
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("occlusion"),
            entries: &[
                uniform_entry(0, fragment),
                uniform_entry(1, fragment),
                depth_entry(2),
                texture_entry(3, fragment),
            ],
        });
        let blur_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("occlusion blur"),
            entries: &[texture_entry(0, fragment), depth_entry(1), uniform_entry(2, fragment)],
        });
        let pipeline =
            fullscreen(gpu, "occlusion", &[VIEW_WGSL, OCCLUSION_WGSL].concat(), &layout, RAW_FORMAT);
        let blur_pipeline = fullscreen(gpu, "occlusion blur", BLUR_WGSL, &blur_layout, FORMAT);
        let raw = target(gpu, targets, "occlusion raw", RAW_FORMAT);
        let resolved = target(gpu, targets, "occlusion", FORMAT);
        let (group, blur_group) = groups(gpu, &layout, &blur_layout, targets, view, &uniform, &near, &raw);
        Self {
            enabled: false,
            uniform,
            near,
            layout,
            blur_layout,
            pipeline,
            blur_pipeline,
            raw,
            resolved,
            group,
            blur_group,
        }
    }

    pub fn resize(&mut self, gpu: &Gpu, targets: &Targets, view: &wgpu::Buffer) {
        self.raw = target(gpu, targets, "occlusion raw", RAW_FORMAT);
        self.resolved = target(gpu, targets, "occlusion", FORMAT);
        (self.group, self.blur_group) =
            groups(gpu, &self.layout, &self.blur_layout, targets, view, &self.uniform, &self.near, &self.raw);
    }

    /// Records the occlusion for this frame's G-buffer, or clears it to fully open when disabled.
    pub fn run(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        camera: &OcclusionView,
    ) {
        if !self.enabled {
            let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("occlusion off"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.resolved,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            return;
        }
        let forward = camera.forward.normalize_or(Vec3::Z);
        let right = forward.cross(camera.up).normalize_or(Vec3::X);
        let up = right.cross(forward);
        let pixels_per_radian = targets.height as f32 / (2.0 * (camera.fov_y * 0.5).tan());
        let uniform = OcclusionUniform {
            right: right.extend(0.0).to_array(),
            up: up.extend(0.0).to_array(),
            forward: forward.extend(0.0).to_array(),
            params: [
                OCCLUSION_RADIUS_M,
                MAX_RADIUS_SCREEN * targets.height as f32,
                pixels_per_radian,
                (camera.frame % 1024) as f32,
            ],
        };
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        draw_fullscreen(encoder, "occlusion", &self.raw, &self.pipeline, &[&self.group]);
        draw_fullscreen(encoder, "occlusion blur", &self.resolved, &self.blur_pipeline, &[&self.blur_group]);
    }
}

#[allow(clippy::too_many_arguments)]
fn groups(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    blur_layout: &wgpu::BindGroupLayout,
    targets: &Targets,
    view: &wgpu::Buffer,
    uniform: &wgpu::Buffer,
    near: &wgpu::Buffer,
    raw: &wgpu::TextureView,
) -> (wgpu::BindGroup, wgpu::BindGroup) {
    let group = bind_group(
        gpu,
        layout,
        &[
            view.as_entire_binding(),
            uniform.as_entire_binding(),
            wgpu::BindingResource::TextureView(&targets.depth),
            wgpu::BindingResource::TextureView(&targets.normal),
        ],
    );
    let blur_group = bind_group(
        gpu,
        blur_layout,
        &[
            wgpu::BindingResource::TextureView(raw),
            wgpu::BindingResource::TextureView(&targets.depth),
            near.as_entire_binding(),
        ],
    );
    (group, blur_group)
}
