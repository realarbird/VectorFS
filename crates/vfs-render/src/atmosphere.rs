//! Atmosphere lookup tables (Hillaire 2020). Transmittance and multiple scattering depend only on
//! the atmosphere, so they are built once. The sky view, aerial perspective froxels and sky
//! irradiance follow the eye and sun every frame.

use crate::frame::VIEW_WGSL;
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader};
use crate::timing::Timer;

pub(crate) const ATMOSPHERE: Shader = crate::shader!("shaders/atmosphere.wgsl");
const LUTS: Shader = crate::shader!("shaders/atmosphere_luts.wgsl");
const AERIAL: Shader = crate::shader!("shaders/aerial.wgsl");

pub const LUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const TRANSMITTANCE_SIZE: (u32, u32) = (256, 64);
const MULTISCATTERING_SIZE: (u32, u32) = (32, 32);
const SKY_VIEW_SIZE: (u32, u32) = (192, 108);
const AERIAL_SIZE: u32 = 32;

struct LutPipelines {
    transmittance: wgpu::ComputePipeline,
    multiscattering: wgpu::ComputePipeline,
    sky_view: wgpu::ComputePipeline,
}

struct ViewPipelines {
    aerial: wgpu::ComputePipeline,
    irradiance: wgpu::ComputePipeline,
}

pub struct Atmosphere {
    pub transmittance: wgpu::TextureView,
    pub sky_view: wgpu::TextureView,
    pub aerial: wgpu::TextureView,
    /// Two vec4s: the sky's irradiance on a level surface at the eye, then the sunlight reaching
    /// the eye. Shaders that need only the first bind it as one vec4.
    pub irradiance: wgpu::Buffer,
    /// Inputs and output of the tables built once: transmittance, then multiple scattering.
    tables: [(wgpu::BindGroup, wgpu::BindGroup); 2],
    sky_view_inputs: wgpu::BindGroup,
    sky_view_output: wgpu::BindGroup,
    luts: Hot<LutPipelines>,
    view_inputs: wgpu::BindGroup,
    view_outputs: wgpu::BindGroup,
    view_pipelines: Hot<ViewPipelines>,
}

impl Atmosphere {
    /// `view` is the frame's view uniform buffer; every per-frame table reads the eye and sun from it.
    pub fn new(gpu: &Gpu, view: &wgpu::Buffer) -> Self {
        let device = &gpu.device;
        let compute = wgpu::ShaderStages::COMPUTE;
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
        let sources = vec![ATMOSPHERE.into(), VIEW_WGSL.into(), LUTS.into()];
        let luts = Hot::new(gpu, "atmosphere luts", sources, move |gpu, source| {
            let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("atmosphere luts"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            LutPipelines {
                transmittance: compute_pipeline(gpu, "transmittance", &lut_layout, &module),
                multiscattering: compute_pipeline(gpu, "multiscattering", &lut_layout, &module),
                sky_view: compute_pipeline(gpu, "sky_view", &lut_layout, &module),
            }
        });

        let transmittance = texture(gpu, "transmittance", TRANSMITTANCE_SIZE, 1);
        let multiscattering = texture(gpu, "multiscattering", MULTISCATTERING_SIZE, 1);
        let sky_view = texture(gpu, "sky view", SKY_VIEW_SIZE, 1);
        let aerial = texture(gpu, "aerial perspective", (AERIAL_SIZE, AERIAL_SIZE), AERIAL_SIZE);
        let empty = texture(gpu, "empty lut", (1, 1), 1);
        let irradiance = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky irradiance"),
            size: 32,
            // Copied out by a test to compare with the forward light.
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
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
        let empty_2d = view_2d(&empty);
        let tables = [
            (inputs(&empty_2d, &empty_2d), output(&view_2d(&transmittance))),
            (inputs(&view_2d(&transmittance), &empty_2d), output(&view_2d(&multiscattering))),
        ];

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
        let sources = vec![ATMOSPHERE.into(), VIEW_WGSL.into(), AERIAL.into()];
        let view_pipelines = Hot::new(gpu, "aerial perspective", sources, move |gpu, source| {
            let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("aerial perspective"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            ViewPipelines {
                aerial: compute_pipeline(gpu, "aerial", &view_layout, &module),
                irradiance: compute_pipeline(gpu, "irradiance", &view_layout, &module),
            }
        });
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

        let atmosphere = Self {
            tables,
            sky_view_inputs: inputs(&view_2d(&transmittance), &view_2d(&multiscattering)),
            sky_view_output: output(&sky_view_2d),
            luts,
            view_inputs,
            view_outputs,
            view_pipelines,
            transmittance: view_2d(&transmittance),
            sky_view: sky_view_2d,
            aerial: aerial_3d,
            irradiance,
        };
        atmosphere.build_tables(gpu);
        atmosphere
    }

    /// Transmittance, then multiple scattering from it.
    fn build_tables(&self, gpu: &Gpu) {
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let [(inputs, output), (scattering_inputs, scattering_output)] = &self.tables;
        dispatch(
            &mut encoder,
            &self.luts.transmittance,
            &[inputs, output],
            (TRANSMITTANCE_SIZE.0, TRANSMITTANCE_SIZE.1, 1),
            (8, 8, 1),
            None,
        );
        dispatch(
            &mut encoder,
            &self.luts.multiscattering,
            &[scattering_inputs, scattering_output],
            (MULTISCATTERING_SIZE.0, MULTISCATTERING_SIZE.1, 1),
            (8, 8, 1),
            None,
        );
        gpu.queue.submit([encoder.finish()]);
    }

    /// Refreshes the table pipelines, building the fixed tables again if theirs changed.
    pub fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        if self.luts.refresh(gpu, reloads) {
            self.build_tables(gpu);
        }
        self.view_pipelines.refresh(gpu, reloads);
    }

    /// Rebuilds the sky view, aerial perspective and sky irradiance from the view uniform as written
    /// for this frame. The sky view must finish before the irradiance integral reads it; separate
    /// compute passes give that ordering.
    pub fn update(&self, encoder: &mut wgpu::CommandEncoder, timer: &mut Timer) {
        dispatch(
            encoder,
            &self.luts.sky_view,
            &[&self.sky_view_inputs, &self.sky_view_output],
            (SKY_VIEW_SIZE.0, SKY_VIEW_SIZE.1, 1),
            (8, 8, 1),
            timer.compute("sky view"),
        );
        let groups = [&self.view_inputs, &self.view_outputs];
        let pipelines = &self.view_pipelines;
        let aerial = (AERIAL_SIZE, AERIAL_SIZE, AERIAL_SIZE);
        dispatch(encoder, &pipelines.aerial, &groups, aerial, (4, 4, 4), timer.compute("aerial perspective"));
        dispatch(
            encoder,
            &pipelines.irradiance,
            &groups,
            (1, 1, 1),
            (1, 1, 1),
            timer.compute("sky irradiance"),
        );
    }
}

fn dispatch(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::ComputePipeline,
    groups: &[&wgpu::BindGroup],
    (width, height, depth): (u32, u32, u32),
    (x, y, z): (u32, u32, u32),
    timestamp_writes: Option<wgpu::ComputePassTimestampWrites>,
) {
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes });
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
