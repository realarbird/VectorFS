//! Atmosphere lookup tables (Hillaire 2020). Transmittance and multiple scattering depend only on
//! the atmosphere, so they are built once. The sky view, aerial perspective froxels and sky
//! irradiance follow the eye and sun every frame.

use crate::frame::VIEW_WGSL;
use crate::gpu::Gpu;

const ATMOSPHERE: &str = include_str!("shaders/atmosphere.wgsl");
const LUTS: &str = include_str!("shaders/atmosphere_luts.wgsl");
const AERIAL: &str = include_str!("shaders/aerial.wgsl");

pub const LUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const TRANSMITTANCE_SIZE: (u32, u32) = (256, 64);
const MULTISCATTERING_SIZE: (u32, u32) = (32, 32);
const SKY_VIEW_SIZE: (u32, u32) = (192, 108);
const AERIAL_SIZE: u32 = 32;

pub struct Atmosphere {
    pub transmittance: wgpu::TextureView,
    pub sky_view: wgpu::TextureView,
    pub aerial: wgpu::TextureView,
    /// Two vec4s: the sky's irradiance on a level surface at the eye, then the sunlight reaching
    /// the eye. Shaders that need only the first bind it as one vec4.
    pub irradiance: wgpu::Buffer,
    sky_view_inputs: wgpu::BindGroup,
    sky_view_output: wgpu::BindGroup,
    sky_view_pipeline: wgpu::ComputePipeline,
    view_inputs: wgpu::BindGroup,
    view_outputs: wgpu::BindGroup,
    aerial_pipeline: wgpu::ComputePipeline,
    irradiance_pipeline: wgpu::ComputePipeline,
}

impl Atmosphere {
    /// `view` is the frame's view uniform buffer; every per-frame table reads the eye and sun from it.
    pub fn new(gpu: &Gpu, view: &wgpu::Buffer) -> Self {
        let device = &gpu.device;
        let compute = wgpu::ShaderStages::COMPUTE;
        let lut_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("atmosphere luts"),
            source: wgpu::ShaderSource::Wgsl([ATMOSPHERE, VIEW_WGSL, LUTS].concat().into()),
        });
        let inputs_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atmosphere inputs"),
            entries: &[
                uniform_entry(0, compute),
                sampler_entry(1, compute),
                texture_entry(2, compute),
                texture_entry(3, compute),
            ],
        });
        let output_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atmosphere output"),
            entries: &[storage_texture_entry(0, wgpu::TextureViewDimension::D2)],
        });
        let lut_layout = pipeline_layout(gpu, "atmosphere", &[&inputs_layout, &output_layout]);
        let lut_pipeline = |entry: &str| compute_pipeline(gpu, entry, &lut_layout, &lut_module);

        let transmittance = texture(gpu, "transmittance", TRANSMITTANCE_SIZE, 1);
        let multiscattering = texture(gpu, "multiscattering", MULTISCATTERING_SIZE, 1);
        let sky_view = texture(gpu, "sky view", SKY_VIEW_SIZE, 1);
        let aerial = texture(gpu, "aerial perspective", (AERIAL_SIZE, AERIAL_SIZE), AERIAL_SIZE);
        let empty = texture(gpu, "empty lut", (1, 1), 1);
        let irradiance = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky irradiance"),
            size: 32,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let lut_sampler = linear_sampler(gpu, wgpu::AddressMode::ClampToEdge);
        let sky_view_sampler = linear_sampler(gpu, wgpu::AddressMode::Repeat);

        let inputs = |first: &wgpu::TextureView, second: &wgpu::TextureView| {
            bind_group(
                gpu,
                &inputs_layout,
                &[
                    view.as_entire_binding(),
                    wgpu::BindingResource::Sampler(&lut_sampler),
                    wgpu::BindingResource::TextureView(first),
                    wgpu::BindingResource::TextureView(second),
                ],
            )
        };
        let output = |view: &wgpu::TextureView| {
            bind_group(gpu, &output_layout, &[wgpu::BindingResource::TextureView(view)])
        };

        // A LUT cannot be read while it is being written, so earlier passes read placeholders.
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let empty_2d = view_2d(&empty);
        dispatch(
            &mut encoder,
            &lut_pipeline("transmittance"),
            &[&inputs(&empty_2d, &empty_2d), &output(&view_2d(&transmittance))],
            (TRANSMITTANCE_SIZE.0, TRANSMITTANCE_SIZE.1, 1),
            (8, 8, 1),
        );
        dispatch(
            &mut encoder,
            &lut_pipeline("multiscattering"),
            &[&inputs(&view_2d(&transmittance), &empty_2d), &output(&view_2d(&multiscattering))],
            (MULTISCATTERING_SIZE.0, MULTISCATTERING_SIZE.1, 1),
            (8, 8, 1),
        );
        gpu.queue.submit([encoder.finish()]);

        let aerial_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aerial perspective"),
            source: wgpu::ShaderSource::Wgsl([ATMOSPHERE, VIEW_WGSL, AERIAL].concat().into()),
        });
        let view_inputs_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view atmosphere inputs"),
            entries: &[
                uniform_entry(0, compute),
                sampler_entry(1, compute),
                texture_entry(2, compute),
                texture_entry(3, compute),
                texture_entry(4, compute),
                sampler_entry(5, compute),
            ],
        });
        let view_outputs_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view atmosphere outputs"),
            entries: &[
                storage_texture_entry(0, wgpu::TextureViewDimension::D3),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: compute,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let view_layout =
            pipeline_layout(gpu, "view atmosphere", &[&view_inputs_layout, &view_outputs_layout]);
        let sky_view_2d = view_2d(&sky_view);
        let aerial_3d = aerial.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D3),
            ..Default::default()
        });
        let view_inputs = bind_group(
            gpu,
            &view_inputs_layout,
            &[
                view.as_entire_binding(),
                wgpu::BindingResource::Sampler(&lut_sampler),
                wgpu::BindingResource::TextureView(&view_2d(&transmittance)),
                wgpu::BindingResource::TextureView(&view_2d(&multiscattering)),
                wgpu::BindingResource::TextureView(&sky_view_2d),
                wgpu::BindingResource::Sampler(&sky_view_sampler),
            ],
        );
        let view_outputs = bind_group(
            gpu,
            &view_outputs_layout,
            &[wgpu::BindingResource::TextureView(&aerial_3d), irradiance.as_entire_binding()],
        );

        Self {
            sky_view_inputs: inputs(&view_2d(&transmittance), &view_2d(&multiscattering)),
            sky_view_output: output(&sky_view_2d),
            sky_view_pipeline: lut_pipeline("sky_view"),
            view_inputs,
            view_outputs,
            aerial_pipeline: compute_pipeline(gpu, "aerial", &view_layout, &aerial_module),
            irradiance_pipeline: compute_pipeline(gpu, "irradiance", &view_layout, &aerial_module),
            transmittance: view_2d(&transmittance),
            sky_view: sky_view_2d,
            aerial: aerial_3d,
            irradiance,
        }
    }

    /// Rebuilds the sky view, aerial perspective and sky irradiance from the view uniform as written
    /// for this frame. The sky view must finish before the irradiance integral reads it; separate
    /// compute passes give that ordering.
    pub fn update(&self, encoder: &mut wgpu::CommandEncoder) {
        dispatch(
            encoder,
            &self.sky_view_pipeline,
            &[&self.sky_view_inputs, &self.sky_view_output],
            (SKY_VIEW_SIZE.0, SKY_VIEW_SIZE.1, 1),
            (8, 8, 1),
        );
        let groups = [&self.view_inputs, &self.view_outputs];
        dispatch(encoder, &self.aerial_pipeline, &groups, (AERIAL_SIZE, AERIAL_SIZE, AERIAL_SIZE), (4, 4, 4));
        dispatch(encoder, &self.irradiance_pipeline, &groups, (1, 1, 1), (1, 1, 1));
    }
}

fn dispatch(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::ComputePipeline,
    groups: &[&wgpu::BindGroup],
    (width, height, depth): (u32, u32, u32),
    (x, y, z): (u32, u32, u32),
) {
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(pipeline);
    for (index, group) in groups.iter().enumerate() {
        pass.set_bind_group(index as u32, *group, &[]);
    }
    pass.dispatch_workgroups(width.div_ceil(x), height.div_ceil(y), depth.div_ceil(z));
}

fn texture(gpu: &Gpu, label: &str, (width, height): (u32, u32), depth: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: depth },
        mip_level_count: 1,
        sample_count: 1,
        dimension: if depth > 1 { wgpu::TextureDimension::D3 } else { wgpu::TextureDimension::D2 },
        format: LUT_FORMAT,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn view_2d(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn compute_pipeline(
    gpu: &Gpu,
    entry: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
) -> wgpu::ComputePipeline {
    gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: Some(layout),
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

pub(crate) fn pipeline_layout(
    gpu: &Gpu,
    label: &str,
    groups: &[&wgpu::BindGroupLayout],
) -> wgpu::PipelineLayout {
    let groups: Vec<Option<&wgpu::BindGroupLayout>> = groups.iter().map(|group| Some(*group)).collect();
    gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &groups,
        immediate_size: 0,
    })
}

pub(crate) fn bind_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    resources: &[wgpu::BindingResource<'_>],
) -> wgpu::BindGroup {
    let entries: Vec<wgpu::BindGroupEntry> = resources
        .iter()
        .enumerate()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: binding as u32,
            resource: resource.clone(),
        })
        .collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
}

pub(crate) fn linear_sampler(gpu: &Gpu, address_u: wgpu::AddressMode) -> wgpu::Sampler {
    gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("linear"),
        address_mode_u: address_u,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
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

pub(crate) fn sampler_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

pub(crate) fn texture_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    texture_entry_dim(binding, visibility, wgpu::TextureViewDimension::D2)
}

pub(crate) fn texture_entry_dim(
    binding: u32,
    visibility: wgpu::ShaderStages,
    view_dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension,
            multisampled: false,
        },
        count: None,
    }
}

fn storage_texture_entry(
    binding: u32,
    view_dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: LUT_FORMAT,
            view_dimension,
        },
        count: None,
    }
}
