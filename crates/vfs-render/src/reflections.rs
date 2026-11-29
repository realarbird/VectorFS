//! Screen-space reflections, after the lamp light: every surface that asks for a mirror shows what
//! its reflected ray meets on screen, in place of the sky or ground the resolve gave it. The lit
//! frame is copied, and a fullscreen pass built from the resolve's own sources
//! (`reflections.wgsl` appended to them) marches each mirror pixel's ray through the depth buffer
//! and writes the pixel again where its reflection changes. The mirror is weighed as the resolve
//! weighs it, with the resolve's own functions, so the two can't drift apart. On by default;
//! off, nothing is copied or drawn and the frame is the resolve's.

use crate::atmosphere::{bind_group, pipeline_layout, texture_entry};
use crate::frame::Targets;
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader, Source};
use crate::renderer::HDR_FORMAT;
use crate::timing::Timer;

pub(crate) const REFLECTIONS: Shader = crate::shader!("shaders/reflections.wgsl");
/// The name its pass is timed under.
const NAME: &str = "reflections";

pub(crate) struct Reflections {
    pub enabled: bool,
    layout: wgpu::BindGroupLayout,
    /// The lit frame as the lamp light left it, which the pass reads while it writes the frame.
    lit: wgpu::Texture,
    group: wgpu::BindGroup,
    pipeline: Hot<wgpu::RenderPipeline>,
}

impl Reflections {
    /// `resolve` is the resolve's sources and `groups` its bind group layouts, which the pass
    /// shares at groups 0 and 1.
    pub fn new(
        gpu: &Gpu,
        targets: &Targets,
        mut resolve: Vec<Source>,
        groups: [&wgpu::BindGroupLayout; 2],
    ) -> Self {
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(NAME),
            entries: &[texture_entry(0, fragment)],
        });
        resolve.push(REFLECTIONS.into());
        let layouts = [groups[0].clone(), groups[1].clone(), layout.clone()];
        let pipeline = Hot::new(gpu, NAME, resolve, move |gpu, source| {
            pipeline(gpu, source, &layouts.iter().collect::<Vec<_>>())
        });
        let lit = lit_texture(gpu, targets);
        let group = group(gpu, &layout, &lit);
        Self { enabled: true, layout, lit, group, pipeline }
    }

    pub fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipeline.refresh(gpu, reloads);
    }

    pub fn resize(&mut self, gpu: &Gpu, targets: &Targets) {
        self.lit = lit_texture(gpu, targets);
        self.group = group(gpu, &self.layout, &self.lit);
    }

    /// Copies the lit frame and writes the frame again where a mirror's reflection changes.
    /// `inputs` and `resolve_targets` are the resolve's bind groups.
    pub fn run(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        inputs: &wgpu::BindGroup,
        resolve_targets: &wgpu::BindGroup,
        timer: &mut Timer,
    ) {
        if !self.enabled {
            return;
        }
        encoder.copy_texture_to_texture(
            targets.hdr_texture.as_image_copy(),
            self.lit.as_image_copy(),
            wgpu::Extent3d { width: targets.width, height: targets.height, depth_or_array_layers: 1 },
        );
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(NAME),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.hdr,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            timestamp_writes: timer.render(NAME),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, inputs, &[]);
        pass.set_bind_group(1, resolve_targets, &[]);
        pass.set_bind_group(2, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn pipeline(gpu: &Gpu, source: &str, groups: &[&wgpu::BindGroupLayout]) -> wgpu::RenderPipeline {
    let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(NAME),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = pipeline_layout(gpu, NAME, groups);
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(NAME),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_reflections"),
            compilation_options: Default::default(),
            targets: &[Some(HDR_FORMAT.into())],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn lit_texture(gpu: &Gpu, targets: &Targets) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("reflections lit frame"),
        size: wgpu::Extent3d { width: targets.width, height: targets.height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR_FORMAT,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn group(gpu: &Gpu, layout: &wgpu::BindGroupLayout, lit: &wgpu::Texture) -> wgpu::BindGroup {
    let view = lit.create_view(&wgpu::TextureViewDescriptor::default());
    bind_group(gpu, layout, &[wgpu::BindingResource::TextureView(&view)])
}

#[cfg(test)]
mod tests {
    /// The shader takes depth to distance with the renderer's near plane.
    #[test]
    fn the_shader_takes_the_renderers_near_plane() {
        let line = format!("const REFLECTION_NEAR_M: f32 = {:?};", crate::renderer::NEAR_PLANE_M);
        assert!(super::REFLECTIONS.text.contains(&line), "{line} not in reflections.wgsl");
    }
}
