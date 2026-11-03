//! Sky and aerial-perspective lookup tables (Hillaire 2020). Transmittance and multiple scattering
//! depend only on the atmosphere, so they are built once; the sky view follows the eye and sun
//! every frame.

use bytemuck::{Pod, Zeroable};

use crate::gpu::Gpu;

const ATMOSPHERE: &str = include_str!("shaders/atmosphere.wgsl");
const LUTS: &str = include_str!("shaders/atmosphere_luts.wgsl");

pub const LUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const TRANSMITTANCE_SIZE: (u32, u32) = (256, 64);
const MULTISCATTERING_SIZE: (u32, u32) = (32, 32);
const SKY_VIEW_SIZE: (u32, u32) = (192, 108);

/// Matches `Sky` in atmosphere_luts.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SkyUniform {
    sun: [f32; 4],
    eye: [f32; 4],
}

pub struct Atmosphere {
    pub transmittance: wgpu::TextureView,
    pub sky_view: wgpu::TextureView,
    uniform: wgpu::Buffer,
    sky_view_inputs: wgpu::BindGroup,
    sky_view_output: wgpu::BindGroup,
    sky_view_pipeline: wgpu::ComputePipeline,
}

impl Atmosphere {
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("atmosphere luts"),
            source: wgpu::ShaderSource::Wgsl([ATMOSPHERE, LUTS].concat().into()),
        });
        let inputs_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atmosphere inputs"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture_entry(2, wgpu::ShaderStages::COMPUTE),
                texture_entry(3, wgpu::ShaderStages::COMPUTE),
            ],
        });
        let output_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atmosphere output"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: LUT_FORMAT,
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("atmosphere"),
            bind_group_layouts: &[Some(&inputs_layout), Some(&output_layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };

        let transmittance = lut(gpu, "transmittance", TRANSMITTANCE_SIZE);
        let multiscattering = lut(gpu, "multiscattering", MULTISCATTERING_SIZE);
        let sky_view = lut(gpu, "sky view", SKY_VIEW_SIZE);
        let empty = lut(gpu, "empty lut", (1, 1));
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky"),
            size: size_of::<SkyUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lut"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let inputs = |first: &wgpu::TextureView, second: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere inputs"),
                layout: &inputs_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(first) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(second) },
                ],
            })
        };
        let output = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere output"),
                layout: &output_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                }],
            })
        };

        // A LUT cannot be read while it is being written, so earlier passes read placeholders.
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        dispatch(
            &mut encoder,
            &pipeline("transmittance"),
            &inputs(&empty, &empty),
            &output(&transmittance),
            TRANSMITTANCE_SIZE,
        );
        dispatch(
            &mut encoder,
            &pipeline("multiscattering"),
            &inputs(&transmittance, &empty),
            &output(&multiscattering),
            MULTISCATTERING_SIZE,
        );
        gpu.queue.submit([encoder.finish()]);

        Self {
            sky_view_inputs: inputs(&transmittance, &multiscattering),
            sky_view_output: output(&sky_view),
            sky_view_pipeline: pipeline("sky_view"),
            transmittance,
            sky_view,
            uniform,
        }
    }

    /// Rebuilds the sky-view LUT for the current eye height and sun.
    pub fn update(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        sun_local: [f32; 3],
        sun_scale: f32,
        eye_height_km: f32,
    ) {
        let uniform = SkyUniform {
            sun: [sun_local[0], sun_local[1], sun_local[2], sun_scale],
            eye: [eye_height_km, 0.0, 0.0, 0.0],
        };
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        dispatch(
            encoder,
            &self.sky_view_pipeline,
            &self.sky_view_inputs,
            &self.sky_view_output,
            SKY_VIEW_SIZE,
        );
    }
}

fn dispatch(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::ComputePipeline,
    inputs: &wgpu::BindGroup,
    output: &wgpu::BindGroup,
    (width, height): (u32, u32),
) {
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, inputs, &[]);
    pass.set_bind_group(1, output, &[]);
    pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
}

fn lut(gpu: &Gpu, label: &str, (width, height): (u32, u32)) -> wgpu::TextureView {
    gpu.device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: LUT_FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

pub(crate) fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(crate) fn texture_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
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
