//! The light forward-drawn transparent surfaces take ([`crate::FORWARD_WGSL`]'s `ForwardLight`,
//! group 3): the sky's irradiance and the sunlight at the eye, under the cloud layer as the
//! resolve has them, worked out on the GPU once a frame after the cloud shadow is drawn
//! (`shaders/forward_light.wgsl`). The atmosphere's clear values had stood in for them, so under
//! an overcast glass and a propeller disc were lit as on a clear day.

use crate::atmosphere::{
    ATMOSPHERE, Atmosphere, bind_group, linear_sampler, pipeline_layout, sampler_entry, texture_entry,
    uniform_entry,
};
use crate::clouds::{CLOUD_SHADOW, CloudShadowMap, HAZE_LIGHT};
use crate::frame::{FOG_WGSL, VIEW_WGSL};
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader, Source};
use crate::timing::Timer;

const SHADER: Shader = crate::shader!("shaders/forward_light.wgsl");

pub(crate) struct ForwardLight {
    /// Two vec4s, as the atmosphere's irradiance: the sky's irradiance on a level surface at the
    /// eye, then the sunlight reaching it, both under the cloud layer.
    pub buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    pipeline: Hot<wgpu::ComputePipeline>,
}

impl ForwardLight {
    pub fn new(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        atmosphere: &Atmosphere,
        cloud_shadow: &CloudShadowMap,
    ) -> Self {
        let device = &gpu.device;
        let compute = wgpu::ShaderStages::COMPUTE;
        let storage = |binding: u32, read_only: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: compute,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("forward light inputs"),
            entries: &[
                texture_entry(0, compute),
                sampler_entry(1, compute),
                storage(2, true),
                uniform_entry(3, compute),
                texture_entry(4, compute),
                sampler_entry(5, compute),
                texture_entry(6, compute),
                storage(7, true),
                storage(8, false),
            ],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forward light"),
            size: 32,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let lut_sampler = linear_sampler(gpu, wgpu::AddressMode::ClampToEdge);
        let group = bind_group(
            gpu,
            &layout,
            &[
                wgpu::BindingResource::TextureView(&atmosphere.transmittance),
                wgpu::BindingResource::Sampler(&lut_sampler),
                atmosphere.irradiance.as_entire_binding(),
                cloud_shadow.uniform.as_entire_binding(),
                wgpu::BindingResource::TextureView(&cloud_shadow.view),
                wgpu::BindingResource::Sampler(&cloud_shadow.sampler),
                wgpu::BindingResource::TextureView(&cloud_shadow.glow_view),
                atmosphere.irradiance.as_entire_binding(),
                buffer.as_entire_binding(),
            ],
        );
        let pipeline_layout = pipeline_layout(gpu, "forward light", &[view_layout, &layout]);
        let sources: Vec<Source> = vec![
            ATMOSPHERE.into(),
            VIEW_WGSL.into(),
            FOG_WGSL.into(),
            CLOUD_SHADOW.into(),
            HAZE_LIGHT.into(),
            SHADER.into(),
        ];
        let pipeline = Hot::new(gpu, "forward light", sources, move |gpu, source| {
            let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("forward light"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("forward light"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some("forward_light"),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        Self { buffer, group, pipeline }
    }

    /// Works this frame's forward light out, once the cloud shadow and its uniform are this
    /// frame's.
    pub fn run(&self, encoder: &mut wgpu::CommandEncoder, view_group: &wgpu::BindGroup, timer: &mut Timer) {
        let timestamp_writes = timer.compute("forward light");
        let mut pass =
            encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, view_group, &[]);
        pass.set_bind_group(1, &self.group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }

    pub fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipeline.refresh(gpu, reloads);
    }
}
