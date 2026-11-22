//! Temporal anti-aliasing. Each frame's projection is shifted by a sub-pixel Halton offset, and
//! the resolved frame is blended into a reprojected history (`shaders/taa.wgsl`), so edges and
//! thin geometry average over eight sample positions.
//!
//! When the scene renders smaller than the output (`Renderer::set_render_scale`), the same pass
//! upscales instead (`shaders/taau.wgsl`): its history is at output size, and each output pixel
//! takes in this frame's samples by how near their jittered positions fell to it.
//!
//! Off by default: captures and tests render exactly what one frame shows. The window turns it on.

use bytemuck::{Pod, Zeroable};
use glam::Vec2;

use crate::atmosphere::{bind_group, linear_sampler, texture_entry, uniform_entry};
use crate::frame::{Targets, VIEW_WGSL};
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader};
use crate::renderer::{HDR_FORMAT, draw_fullscreen, fullscreen_hot};
use crate::timing::Timer;

const COMMON: Shader = crate::shader!("shaders/taa_common.wgsl");
const TAA: Shader = crate::shader!("shaders/taa.wgsl");
const TAAU: Shader = crate::shader!("shaders/taau.wgsl");
/// The current frame's share of each result: about eight frames of history.
const ALPHA: f32 = 0.1;
/// A camera that moves farther than this between frames starts the history again.
pub(crate) const JUMP_M: f64 = 100.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    jitter_delta: [f32; 2],
    alpha: f32,
    reset: f32,
    jitter: [f32; 2],
    history_scale: f32,
    pad: f32,
}

/// The first eight points of the base-2 and base-3 Halton sequences, centred on the pixel.
pub(crate) fn halton(index: u64) -> Vec2 {
    fn radical(mut i: u64, base: u64) -> f32 {
        let (mut f, mut r) = (1.0f32, 0.0f32);
        while i > 0 {
            f /= base as f32;
            r += f * (i % base) as f32;
            i /= base;
        }
        r
    }
    let i = index % 8 + 1;
    Vec2::new(radical(i, 2), radical(i, 3)) - 0.5
}

pub(crate) struct Temporal {
    pub enabled: bool,
    /// The next frame has no usable history.
    pub reset: bool,
    history: [wgpu::Texture; 2],
    views: [wgpu::TextureView; 2],
    /// The histories' size: the output's.
    size: (u32, u32),
    /// Which history this frame writes; the other holds last frame's.
    index: usize,
    uniform: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    groups: [wgpu::BindGroup; 2],
    pipeline: Hot<wgpu::RenderPipeline>,
    /// Built the first time the scene renders smaller than the output.
    upscale: Option<Hot<wgpu::RenderPipeline>>,
    sampler: wgpu::Sampler,
}

impl Temporal {
    /// Histories at `output` size, which is the targets' unless the scene renders smaller.
    pub fn new(
        gpu: &Gpu,
        targets: &Targets,
        output: (u32, u32),
        view: &wgpu::Buffer,
        exposure: &wgpu::Buffer,
    ) -> Self {
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("taa"),
            entries: &[
                uniform_entry(0, fragment),
                uniform_entry(1, fragment),
                texture_entry(2, fragment),
                texture_entry(3, fragment),
                texture_entry(4, fragment),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: fragment,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: fragment,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: fragment,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline = fullscreen_hot(
            gpu,
            "taa",
            vec![VIEW_WGSL.into(), COMMON.into(), TAA.into()],
            &[&layout],
            HDR_FORMAT,
        );
        let uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("taa"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = linear_sampler(gpu, wgpu::AddressMode::ClampToEdge);
        let (history, views) = histories(gpu, output);
        let groups = groups(gpu, &layout, targets, &views, view, &uniform, &sampler, exposure);
        let mut temporal = Self {
            enabled: false,
            reset: true,
            history,
            views,
            size: output,
            index: 0,
            uniform,
            layout,
            groups,
            pipeline,
            upscale: None,
            sampler,
        };
        temporal.ensure_upscale(gpu, targets);
        temporal
    }

    /// Whether the scene renders smaller than the histories, so this pass upscales.
    pub fn upscaling(&self, targets: &Targets) -> bool {
        (targets.width, targets.height) != self.size
    }

    fn ensure_upscale(&mut self, gpu: &Gpu, targets: &Targets) {
        if self.upscaling(targets) && self.upscale.is_none() {
            let sources = vec![VIEW_WGSL.into(), COMMON.into(), TAAU.into()];
            self.upscale = Some(fullscreen_hot(gpu, "taau", sources, &[&self.layout], HDR_FORMAT));
        }
    }

    pub fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipeline.refresh(gpu, reloads);
        if let Some(upscale) = &mut self.upscale {
            upscale.refresh(gpu, reloads);
        }
    }

    /// New targets or output: new histories at `output` size, and no history to blend.
    pub fn resize(
        &mut self,
        gpu: &Gpu,
        targets: &Targets,
        output: (u32, u32),
        view: &wgpu::Buffer,
        exposure: &wgpu::Buffer,
    ) {
        let (history, views) = histories(gpu, output);
        self.groups =
            groups(gpu, &self.layout, targets, &views, view, &self.uniform, &self.sampler, exposure);
        self.history = history;
        self.views = views;
        self.size = output;
        self.reset = true;
        self.ensure_upscale(gpu, targets);
    }

    /// Blends the resolved frame in `targets.hdr` into the history, upscaling it if the targets
    /// are smaller, and copies the result into `output` (the histories' size) for the post chain.
    /// `jitter` is this frame's sub-pixel shift, NDC; `history_scale` this frame's pre-exposure over
    /// the last one's.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        jitter_delta: Vec2,
        jitter: Vec2,
        history_scale: f32,
        output: &wgpu::Texture,
        timer: &mut Timer,
    ) {
        let uniform = Uniform {
            jitter_delta: jitter_delta.to_array(),
            alpha: ALPHA,
            reset: f32::from(u8::from(self.reset)),
            jitter: jitter.to_array(),
            history_scale,
            pad: 0.0,
        };
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        let (view, group) = (&self.views[self.index], &self.groups[self.index]);
        let pipeline = match &self.upscale {
            Some(upscale) if self.upscaling(targets) => upscale,
            _ => &self.pipeline,
        };
        draw_fullscreen(encoder, "taa", view, pipeline, &[group], timer.render("temporal"));
        let (width, height) = self.size;
        encoder.copy_texture_to_texture(
            self.history[self.index].as_image_copy(),
            output.as_image_copy(),
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.index = 1 - self.index;
        self.reset = false;
    }
}

fn histories(gpu: &Gpu, (width, height): (u32, u32)) -> ([wgpu::Texture; 2], [wgpu::TextureView; 2]) {
    let make = |label| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    };
    let history = [make("taa history a"), make("taa history b")];
    let views = [
        history[0].create_view(&wgpu::TextureViewDescriptor::default()),
        history[1].create_view(&wgpu::TextureViewDescriptor::default()),
    ];
    (history, views)
}

/// Group `i` writes history `i` and reads the other.
#[allow(clippy::too_many_arguments)]
fn groups(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    targets: &Targets,
    views: &[wgpu::TextureView; 2],
    view: &wgpu::Buffer,
    uniform: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    exposure: &wgpu::Buffer,
) -> [wgpu::BindGroup; 2] {
    let group = |previous: &wgpu::TextureView| {
        bind_group(
            gpu,
            layout,
            &[
                view.as_entire_binding(),
                uniform.as_entire_binding(),
                wgpu::BindingResource::TextureView(&targets.hdr),
                wgpu::BindingResource::TextureView(previous),
                wgpu::BindingResource::TextureView(&targets.motion),
                wgpu::BindingResource::TextureView(&targets.depth),
                wgpu::BindingResource::Sampler(sampler),
                exposure.as_entire_binding(),
            ],
        )
    };
    [group(&views[1]), group(&views[0])]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jitter_covers_the_pixel_evenly_and_repeats_every_eight_frames() {
        let points: Vec<Vec2> = (0..8).map(halton).collect();
        assert!(points.iter().all(|p| p.x.abs() < 0.5 && p.y.abs() < 0.5));
        let mean = points.iter().copied().sum::<Vec2>() / 8.0;
        assert!(mean.length() < 0.08, "mean {mean}");
        for (i, a) in points.iter().enumerate() {
            for b in &points[i + 1..] {
                assert!(a.distance(*b) > 0.1, "{a} and {b} nearly coincide");
            }
        }
        assert_eq!(halton(3), halton(11));
    }
}
