//! Post-processing between lighting and tone mapping: automatic exposure from a log-luminance
//! histogram, and a bloom mip chain. Both read the HDR target, so their bind groups follow resizes.

use bytemuck::{Pod, Zeroable};

use crate::atmosphere::{
    bind_group, linear_sampler, pipeline_layout, sampler_entry, texture_entry, uniform_entry,
};
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader};
use crate::renderer::HDR_FORMAT;
use crate::timing::Timer;

const EXPOSURE: Shader = crate::shader!("shaders/exposure.wgsl");
const BLOOM: Shader = crate::shader!("shaders/bloom.wgsl");

/// Histogram span in EV of scene luminance (the sun's illuminance scale is 1).
const HISTOGRAM_MIN_EV: f32 = -20.0;
const HISTOGRAM_SPAN_EV: f32 = 24.0;
/// Adaptation stops here, so a dark landscape stays dark instead of being brightened to day. At
/// -16 EV (middle grey about 2 cd/m²) a lit street's pools of light show while a moonless
/// landscape stays near black; a town's glow on an overcast needs about -19 and the stars about
/// -20. The user chose -16 over -13, where the streets were all but black, and -19 (4 December
/// 2026).
const DARKEST_ADAPTED_EV: f32 = -16.0;
const BRIGHTEST_ADAPTED_EV: f32 = 2.0;
/// Fraction of the remaining difference the eye closes per second.
const ADAPTATION_RATE: f32 = 1.5;
const BLOOM_LEVELS: u32 = 6;

/// How the frame is exposed before tone mapping.
#[derive(Clone, Copy, Debug)]
pub enum Exposure {
    /// Adapts to the scene; the value shifts the result in EV.
    Auto { compensation_ev: f32 },
    /// A fixed multiplier.
    Manual(f32),
}

/// Matches `Settings` in exposure.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ExposureSettings {
    range: [f32; 4],
    limits: [f32; 4],
}

struct ExposurePipelines {
    build: wgpu::ComputePipeline,
    average: wgpu::ComputePipeline,
}

struct BloomPipelines {
    first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
}

pub(crate) struct Post {
    settings: wgpu::Buffer,
    histogram: wgpu::Buffer,
    pub exposure: wgpu::Buffer,
    exposure_layout: wgpu::BindGroupLayout,
    exposure_group: wgpu::BindGroup,
    exposure_pipelines: Hot<ExposurePipelines>,
    bloom_layout: wgpu::BindGroupLayout,
    bloom: Hot<BloomPipelines>,
    sampler: wgpu::Sampler,
    /// Views of each bloom mip, largest first; the first is half the HDR size.
    pub bloom_mips: Vec<wgpu::TextureView>,
    bloom_sources: Vec<wgpu::BindGroup>,
    hdr_size: (u32, u32),
}

impl Post {
    pub fn new(gpu: &Gpu, hdr: &wgpu::TextureView, width: u32, height: u32) -> Self {
        let device = &gpu.device;
        let compute = wgpu::ShaderStages::COMPUTE;
        let storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: compute,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let exposure_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("exposure"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: compute,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                storage(1),
                storage(2),
                uniform_entry(3, compute),
            ],
        });
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let histogram = buffer("exposure histogram", 64 * 4, wgpu::BufferUsages::STORAGE);
        // Written by `Renderer::restart`, which starts the adapted exposure over.
        let exposure = buffer("exposure", 16, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
        let settings = buffer(
            "exposure settings",
            size_of::<ExposureSettings>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let layout = pipeline_layout(gpu, "exposure", &[&exposure_layout]);
        let exposure_pipelines = Hot::new(gpu, "exposure", vec![EXPOSURE.into()], move |gpu, source| {
            let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("exposure"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let compute_pipeline = |entry: &str| {
                gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(entry),
                    layout: Some(&layout),
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                })
            };
            ExposurePipelines { build: compute_pipeline("build"), average: compute_pipeline("average") }
        });

        let fragment = wgpu::ShaderStages::FRAGMENT;
        let bloom_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom"),
            // The exposure settings, for the frame's pre-exposure.
            entries: &[texture_entry(0, fragment), sampler_entry(1, fragment), uniform_entry(2, fragment)],
        });
        let bloom_pipeline_layout = pipeline_layout(gpu, "bloom", &[&bloom_layout]);
        let bloom = Hot::new(gpu, "bloom", vec![BLOOM.into()], move |gpu, source| {
            let bloom_module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("bloom"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let bloom_pipeline = |entry: &str, blend: Option<wgpu::BlendState>| {
                gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(entry),
                    layout: Some(&bloom_pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &bloom_module,
                        entry_point: Some("vs_main"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &bloom_module,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: HDR_FORMAT,
                            blend,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
            let additive = wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::REPLACE,
            };
            BloomPipelines {
                first: bloom_pipeline("fs_first", None),
                down: bloom_pipeline("fs_down", None),
                up: bloom_pipeline("fs_up", Some(additive)),
            }
        });
        let sampler = linear_sampler(gpu, wgpu::AddressMode::ClampToEdge);

        let mut post = Self {
            exposure_group: bind_group(
                gpu,
                &exposure_layout,
                &[
                    wgpu::BindingResource::TextureView(hdr),
                    histogram.as_entire_binding(),
                    exposure.as_entire_binding(),
                    settings.as_entire_binding(),
                ],
            ),
            settings,
            histogram,
            exposure,
            exposure_layout,
            exposure_pipelines,
            bloom_layout,
            bloom,
            sampler,
            bloom_mips: Vec::new(),
            bloom_sources: Vec::new(),
            hdr_size: (0, 0),
        };
        post.resize(gpu, hdr, width, height);
        post
    }

    pub fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.exposure_pipelines.refresh(gpu, reloads);
        self.bloom.refresh(gpu, reloads);
    }

    /// Binds `hdr`, `width` by `height`, which is new even at an unchanged size when the render
    /// scale changed what the post chain reads.
    pub fn resize(&mut self, gpu: &Gpu, hdr: &wgpu::TextureView, width: u32, height: u32) {
        self.hdr_size = (width, height);
        self.exposure_group = bind_group(
            gpu,
            &self.exposure_layout,
            &[
                wgpu::BindingResource::TextureView(hdr),
                self.histogram.as_entire_binding(),
                self.exposure.as_entire_binding(),
                self.settings.as_entire_binding(),
            ],
        );
        let base = ((width / 2).max(1), (height / 2).max(1));
        let levels = BLOOM_LEVELS.min(32 - base.0.min(base.1).leading_zeros());
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bloom"),
            size: wgpu::Extent3d { width: base.0, height: base.1, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        self.bloom_mips = (0..levels)
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        // Source for each pass: the HDR frame, then each mip in turn.
        self.bloom_sources = std::iter::once(hdr)
            .chain(self.bloom_mips.iter())
            .map(|view| {
                bind_group(
                    gpu,
                    &self.bloom_layout,
                    &[
                        wgpu::BindingResource::TextureView(view),
                        wgpu::BindingResource::Sampler(&self.sampler),
                        self.settings.as_entire_binding(),
                    ],
                )
            })
            .collect();
    }

    pub fn run(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        exposure: Exposure,
        pre_exposure: f32,
        dt: f32,
        timer: &mut Timer,
    ) {
        let (compensation, fixed) = match exposure {
            Exposure::Auto { compensation_ev } => (compensation_ev, 0.0),
            Exposure::Manual(value) => (0.0, value.max(1e-6)),
        };
        let adapt = 1.0 - (-dt.max(0.0) * ADAPTATION_RATE).exp();
        let settings = ExposureSettings {
            range: [HISTOGRAM_MIN_EV, HISTOGRAM_SPAN_EV, compensation, adapt],
            limits: [fixed, DARKEST_ADAPTED_EV, BRIGHTEST_ADAPTED_EV, pre_exposure],
        };
        gpu.queue.write_buffer(&self.settings, 0, bytemuck::bytes_of(&settings));
        {
            let timestamp_writes = timer.compute("exposure");
            let mut pass =
                encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes });
            pass.set_bind_group(0, &self.exposure_group, &[]);
            pass.set_pipeline(&self.exposure_pipelines.build);
            pass.dispatch_workgroups(self.hdr_size.0.div_ceil(32), self.hdr_size.1.div_ceil(32), 1);
            pass.set_pipeline(&self.exposure_pipelines.average);
            pass.dispatch_workgroups(1, 1, 1);
        }

        for (level, target) in self.bloom_mips.iter().enumerate() {
            let pipeline = if level == 0 { &self.bloom.first } else { &self.bloom.down };
            fullscreen(
                encoder,
                target,
                pipeline,
                &self.bloom_sources[level],
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                timer.render("bloom"),
            );
        }
        for level in (0..self.bloom_mips.len().saturating_sub(1)).rev() {
            fullscreen(
                encoder,
                &self.bloom_mips[level],
                &self.bloom.up,
                &self.bloom_sources[level + 2],
                wgpu::LoadOp::Load,
                timer.render("bloom"),
            );
        }
    }
}

fn fullscreen(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
    load: wgpu::LoadOp<wgpu::Color>,
    timestamp_writes: Option<wgpu::RenderPassTimestampWrites>,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("bloom"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        timestamp_writes,
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}
