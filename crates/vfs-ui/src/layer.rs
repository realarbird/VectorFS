//! A window-sized vello target composited over the frame: the shared plumbing of small overlays
//! that redraw only when what they show changes.

use anyhow::{Context, Result};
use vello::{AaConfig, AaSupport, RenderParams, Renderer as VelloRenderer, RendererOptions, Scene};
use vfs_render::Gpu;

use crate::overlay::{composite_pipeline, create_composite_bind_group, create_vello_target};
use crate::tokens;

pub(crate) struct Layer {
    label: &'static str,
    vello: VelloRenderer,
    size: (u32, u32),
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    params: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

impl Layer {
    pub fn new(gpu: &Gpu, output_format: wgpu::TextureFormat, label: &'static str) -> Result<Self> {
        let vello = VelloRenderer::new(
            &gpu.device,
            RendererOptions {
                use_cpu: false,
                antialiasing_support: AaSupport::area_only(),
                ..Default::default()
            },
        )
        .with_context(|| format!("failed to initialize vello for the {label}"))?;
        let (texture, view) = create_vello_target(&gpu.device, 1, 1);
        let (params, layout, pipeline) = composite_pipeline(gpu, output_format);
        let bind_group = create_composite_bind_group(&gpu.device, &layout, &params, &view);
        Ok(Self { label, vello, size: (1, 1), texture, view, params, layout, bind_group, pipeline })
    }

    /// Matches the target to the window, returning whether it had to change.
    pub fn resize(&mut self, gpu: &Gpu, size: (u32, u32)) -> bool {
        if self.size == size {
            return false;
        }
        self.size = size;
        (self.texture, self.view) = create_vello_target(&gpu.device, size.0, size.1);
        self.bind_group = create_composite_bind_group(&gpu.device, &self.layout, &self.params, &self.view);
        true
    }

    /// Renders `scene` into the target, replacing what was there.
    pub fn render(&mut self, gpu: &Gpu, scene: &Scene) -> Result<()> {
        let params = RenderParams {
            base_color: tokens::TRANSPARENT,
            width: self.size.0,
            height: self.size.1,
            antialiasing_method: AaConfig::Area,
        };
        self.vello
            .render_to_texture(&gpu.device, &gpu.queue, scene, &self.view, &params)
            .with_context(|| format!("the {} did not render", self.label))
    }

    /// Draws the target over `target`.
    pub fn composite(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(self.label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
