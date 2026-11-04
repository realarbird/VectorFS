//! Data credits drawn over the world at all times, as the imagery and map data terms require.

use anyhow::{Context, Result};
use vello::kurbo::{Affine, Rect, RoundedRect};
use vello::peniko::Fill;
use vello::{AaConfig, AaSupport, RenderParams, Renderer as VelloRenderer, RendererOptions, Scene};
use vfs_render::{Gpu, OverlayPass};

use crate::fonts::{TextSpec, UiFonts, draw_layout};
use crate::overlay::{composite_pipeline, create_composite_bind_group, create_vello_target};
use crate::tokens;

/// One small block of credit lines in the bottom-left corner, independent of every other screen.
/// The scene is rebuilt only when the lines, scale or window size change.
pub struct Credits {
    lines: Vec<String>,
    scale: f64,
    fonts: UiFonts,
    scene: Scene,
    vello: VelloRenderer,
    size: (u32, u32),
    dirty: bool,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    params: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

impl Credits {
    pub fn new(gpu: &Gpu, output_format: wgpu::TextureFormat, lines: Vec<String>) -> Result<Self> {
        let vello = VelloRenderer::new(
            &gpu.device,
            RendererOptions {
                use_cpu: false,
                antialiasing_support: AaSupport::area_only(),
                ..Default::default()
            },
        )
        .context("failed to initialize vello for the credits")?;
        let (texture, view) = create_vello_target(&gpu.device, 1, 1);
        let (params, layout, pipeline) = composite_pipeline(gpu, output_format);
        let bind_group = create_composite_bind_group(&gpu.device, &layout, &params, &view);
        Ok(Self {
            lines,
            scale: 1.0,
            fonts: UiFonts::new(),
            scene: Scene::new(),
            vello,
            size: (1, 1),
            dirty: true,
            texture,
            view,
            params,
            layout,
            bind_group,
            pipeline,
        })
    }

    /// Display points to physical pixels, from the window.
    pub fn set_scale_factor(&mut self, scale: f64) {
        if scale.is_finite() && scale > 0.0 && scale != self.scale {
            self.scale = scale;
            self.dirty = true;
        }
    }

    pub fn set_lines(&mut self, lines: Vec<String>) {
        if lines != self.lines {
            self.lines = lines;
            self.dirty = true;
        }
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Encodes the credits into `scene` for a `width` × `height` pixel target. Returns the block's
    /// rectangle, or `None` when there is nothing to credit.
    pub fn build_scene(
        scene: &mut Scene,
        fonts: &mut UiFonts,
        lines: &[String],
        scale: f64,
        (width, height): (u32, u32),
    ) -> Option<Rect> {
        scene.reset();
        if lines.is_empty() {
            return None;
        }
        let spec = TextSpec::ui(tokens::TYPE_11 * scale as f32, 400, tokens::CHALK_0);
        let layouts: Vec<_> = lines.iter().map(|line| fonts.shape(line, spec, None)).collect();
        let pad = f64::from(tokens::SP_1) * scale;
        let margin = f64::from(tokens::SP_2) * scale;
        let text_width = layouts.iter().map(|l| f64::from(l.width())).fold(0.0, f64::max);
        let text_height: f64 = layouts.iter().map(|l| f64::from(l.height())).sum();
        let block = Rect::new(
            margin,
            f64::from(height) - margin - text_height - 2.0 * pad,
            (margin + text_width + 2.0 * pad).min(f64::from(width) - margin),
            f64::from(height) - margin,
        );
        let backing = RoundedRect::from_rect(block, tokens::RADIUS_SM * scale);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SCRIM, None, &backing);
        let mut y = block.y0 + pad;
        for layout in &layouts {
            draw_layout(scene, layout, block.x0 + pad, y);
            y += f64::from(layout.height());
        }
        Some(block)
    }
}

impl OverlayPass for Credits {
    fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
    ) {
        if self.lines.is_empty() || size.0 == 0 || size.1 == 0 {
            return;
        }
        if self.size != size {
            self.size = size;
            (self.texture, self.view) = create_vello_target(&gpu.device, size.0, size.1);
            self.bind_group =
                create_composite_bind_group(&gpu.device, &self.layout, &self.params, &self.view);
            self.dirty = true;
        }
        if self.dirty {
            Self::build_scene(&mut self.scene, &mut self.fonts, &self.lines, self.scale, size);
            let params = RenderParams {
                base_color: tokens::TRANSPARENT,
                width: size.0,
                height: size.1,
                antialiasing_method: AaConfig::Area,
            };
            if let Err(error) =
                self.vello.render_to_texture(&gpu.device, &gpu.queue, &self.scene, &self.view, &params)
            {
                log::error!("credits did not render: {error:#}");
                return;
            }
            self.dirty = false;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vfs-ui credits"),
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

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_core::geodesy::{ned_basis, to_ecef};
    use vfs_core::math::DEG;
    use vfs_render::glam::DVec3;
    use vfs_render::{CAPTURE_FORMAT, Capture, Exposure, FrameInputs};

    fn lines() -> Vec<String> {
        vec!["Imagery: Esri and the GIS User Community".into(), "© OpenStreetMap contributors".into()]
    }

    #[test]
    fn credits_sit_in_the_bottom_left_and_scale_with_the_display() {
        let (mut scene, mut fonts) = (Scene::new(), UiFonts::new());
        assert_eq!(Credits::build_scene(&mut scene, &mut fonts, &[], 1.0, (1600, 900)), None);
        assert!(scene.encoding().is_empty());
        let block = Credits::build_scene(&mut scene, &mut fonts, &lines(), 1.0, (1600, 900)).unwrap();
        assert!(!scene.encoding().resources.glyph_runs.is_empty(), "credit text missing");
        assert!(block.x0 > 0.0 && block.x1 < 800.0 && block.y1 < 900.0 && block.y0 > 800.0, "{block:?}");
        let retina = Credits::build_scene(&mut scene, &mut fonts, &lines(), 2.0, (3200, 1800)).unwrap();
        assert!((retina.height() / block.height() - 2.0).abs() < 0.1, "{retina:?} vs {block:?}");
    }

    #[test]
    fn credits_draw_over_the_world_with_no_other_screen_open() {
        let Ok(mut capture) = Capture::new(640, 360) else {
            eprintln!("Skipping credits capture: no GPU adapter");
            return;
        };
        if capture.gpu().is_software_adapter() {
            eprintln!("Skipping credits capture on software adapter ({})", capture.adapter());
            return;
        }
        capture.add_reference_ground();
        let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
        let [north, _, down] = ned_basis(lat, lon).map(|axis| DVec3::from(axis).as_vec3());
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, 2_000.0)),
            forward: north,
            up: -down,
            fov_y: 55_f32.to_radians(),
            sun: (north - down).normalize(),
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let bare = capture.frame(&inputs).unwrap();
        let credits = Credits::new(capture.gpu(), CAPTURE_FORMAT, lines()).unwrap();
        capture.renderer_mut().add_overlay(Box::new(credits));
        let credited = capture.frame(&inputs).unwrap();
        let changed = |x0: u32, x1: u32, y0: u32, y1: u32| {
            (y0..y1)
                .flat_map(|y| (x0..x1).map(move |x| ((y * 640 + x) * 4) as usize))
                .filter(|&i| bare[i..i + 3] != credited[i..i + 3])
                .count()
        };
        assert!(changed(0, 320, 300, 360) > 500, "the credits did not draw in the bottom left");
        assert_eq!(changed(320, 640, 0, 360) + changed(0, 320, 0, 280), 0, "the credits drew elsewhere");
    }
}
