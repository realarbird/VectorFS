//! One frame: atmosphere LUTs, sky into a linear HDR target, then tone mapping to the display.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use glam::camera::rh::{proj::directx::perspective_infinite_reverse, view::look_to_mat4};

use crate::atmosphere::{Atmosphere, texture_entry, uniform_entry};
use crate::gpu::Gpu;

const ATMOSPHERE: &str = include_str!("shaders/atmosphere.wgsl");
const SKY: &str = include_str!("shaders/sky.wgsl");
const TONEMAP: &str = include_str!("shaders/tonemap.wgsl");

/// Linear HDR colour for every pass before tone mapping.
pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const NEAR_PLANE_M: f32 = 0.05;

/// What a frame needs from the simulation and camera. Directions are in the local east-north-up
/// frame at the eye (x east, y north, z up).
#[derive(Clone, Copy, Debug)]
pub struct FrameInputs {
    pub forward: Vec3,
    pub up: Vec3,
    pub fov_y: f32,
    pub eye_altitude_m: f32,
    pub sun: Vec3,
    /// Multiplier before tone mapping, in place of auto exposure.
    pub exposure: f32,
}

/// Matches `View` in sky.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ViewUniform {
    clip_to_local: [[f32; 4]; 4],
    sun: [f32; 4],
    eye: [f32; 4],
}

pub struct Renderer {
    width: u32,
    height: u32,
    hdr: wgpu::TextureView,
    atmosphere: Atmosphere,
    view_uniform: wgpu::Buffer,
    tonemap_uniform: wgpu::Buffer,
    sky_pipeline: wgpu::RenderPipeline,
    sky_bind_group: wgpu::BindGroup,
    tonemap_pipeline: wgpu::RenderPipeline,
    tonemap_layout: wgpu::BindGroupLayout,
    tonemap_bind_group: wgpu::BindGroup,
}

impl Renderer {
    pub fn new(gpu: &Gpu, output_format: wgpu::TextureFormat, width: u32, height: u32) -> Self {
        let device = &gpu.device;
        let atmosphere = Atmosphere::new(gpu);
        let (width, height) = (width.max(1), height.max(1));
        let hdr = hdr_target(gpu, width, height);

        let view_uniform = uniform_buffer(gpu, "view", size_of::<ViewUniform>());
        let tonemap_uniform = uniform_buffer(gpu, "tonemap", 16);
        let lut_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lut"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let sky_view_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sky view"),
            address_mode_u: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let fragment = wgpu::ShaderStages::FRAGMENT;
        let sampler_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: fragment,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let sky_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky"),
            entries: &[
                uniform_entry(0, fragment),
                sampler_entry(1),
                texture_entry(2, fragment),
                texture_entry(3, fragment),
                sampler_entry(4),
            ],
        });
        let sky_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky"),
            layout: &sky_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: view_uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&lut_sampler) },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&atmosphere.transmittance),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&atmosphere.sky_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&sky_view_sampler),
                },
            ],
        });
        let sky_pipeline =
            fullscreen_pipeline(gpu, "sky", &[ATMOSPHERE, SKY].concat(), &sky_layout, HDR_FORMAT);

        let tonemap_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tonemap"),
            entries: &[
                uniform_entry(0, fragment),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: fragment,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let tonemap_pipeline = fullscreen_pipeline(gpu, "tonemap", TONEMAP, &tonemap_layout, output_format);
        let tonemap_bind_group = tonemap_bind_group(gpu, &tonemap_layout, &tonemap_uniform, &hdr);

        Self {
            width,
            height,
            hdr,
            atmosphere,
            view_uniform,
            tonemap_uniform,
            sky_pipeline,
            sky_bind_group,
            tonemap_pipeline,
            tonemap_layout,
            tonemap_bind_group,
        }
    }

    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == (self.width, self.height) {
            return;
        }
        self.width = width;
        self.height = height;
        self.hdr = hdr_target(gpu, width, height);
        self.tonemap_bind_group =
            tonemap_bind_group(gpu, &self.tonemap_layout, &self.tonemap_uniform, &self.hdr);
    }

    pub fn render(&mut self, gpu: &Gpu, output: &wgpu::TextureView, inputs: &FrameInputs) {
        let aspect = self.width as f32 / self.height as f32;
        let view = look_to_mat4(Vec3::ZERO, inputs.forward, inputs.up);
        let projection = perspective_infinite_reverse(inputs.fov_y, aspect, NEAR_PLANE_M);
        let sun = inputs.sun.normalize_or(Vec3::Z);
        let eye_km = inputs.eye_altitude_m.max(0.0) / 1000.0;
        let uniform = ViewUniform {
            clip_to_local: (projection * view).inverse().to_cols_array_2d(),
            sun: [sun.x, sun.y, sun.z, 1.0],
            eye: [eye_km, inputs.exposure, 0.0, 0.0],
        };
        gpu.queue.write_buffer(&self.view_uniform, 0, bytemuck::bytes_of(&uniform));
        gpu.queue.write_buffer(
            &self.tonemap_uniform,
            0,
            bytemuck::bytes_of(&[inputs.exposure, 0.0f32, 0.0, 0.0]),
        );

        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.atmosphere.update(gpu, &mut encoder, sun.to_array(), 1.0, eye_km);
        draw_fullscreen(&mut encoder, "sky", &self.hdr, &self.sky_pipeline, &self.sky_bind_group);
        draw_fullscreen(&mut encoder, "tonemap", output, &self.tonemap_pipeline, &self.tonemap_bind_group);
        gpu.queue.submit([encoder.finish()]);
    }
}

fn draw_fullscreen(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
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
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..3, 0..1);
}

fn fullscreen_pipeline(
    gpu: &Gpu,
    label: &str,
    source: &str,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let device = &gpu.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipeline_layout),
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

fn hdr_target(gpu: &Gpu, width: u32, height: u32) -> wgpu::TextureView {
    gpu.device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("hdr"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn uniform_buffer(gpu: &Gpu, label: &str, size: usize) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn tonemap_bind_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    hdr: &wgpu::TextureView,
) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("tonemap"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(hdr) },
        ],
    })
}
