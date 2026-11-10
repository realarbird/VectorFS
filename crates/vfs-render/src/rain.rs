//! Falling rain (`shaders/rain.wgsl`): up to `MAX_DROPS` drops in a box around the eye, fixed in
//! the world and falling, each drawn as the streak it makes over a short exposure as it falls and
//! the eye moves past.
//!
//! Drawn after the temporal pass, into the frame the post chain reads, at the output's size. A
//! streak lies somewhere new each frame and carries no motion of its own, so blended into the
//! temporal history it would keep only the history's share of each frame, a tenth or so: rain
//! would all but vanish. Past the temporal pass there is no depth buffer at the output's size, so
//! each drop tests itself against the scene's depth at the render size.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Vec3};

use crate::atmosphere::{bind_group, uniform_entry};
use crate::clouds::CLOUD_SHADOW;
use crate::frame::{FOG_WGSL, FORWARD_WGSL, Targets, VIEW_WGSL, forward_layout, transparent_target};
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader, Source};
use crate::timing::Timer;

const RAIN: Shader = crate::shader!("shaders/rain.wgsl");
/// The drops' box, metres a side. Drops nearer the edge fade out.
const BOX_M: f64 = 30.0;
/// How fast a drop falls, m/s: a raindrop of a millimetre or two at terminal speed.
const FALL_MPS: f64 = 7.0;
/// Drops at the heaviest rain.
pub const MAX_DROPS: u32 = 12_000;
/// How long the eye sees a drop move for one streak, seconds: about a frame at 30 Hz.
const EXPOSURE_S: f64 = 1.0 / 30.0;
/// The eye's speed past which a jump between frames is a move, not motion (a restart or a new
/// view), m/s.
const FASTEST_MPS: f64 = 300.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    clip: [[f32; 4]; 4],
    offset: [f32; 4],
    streak: [f32; 4],
    down: [f32; 4],
    output: [f32; 4],
}

/// How far a drop moves relative to the eye over the exposure, ECEF axes: its fall less the eye's
/// own motion. A jump faster than `FASTEST_MPS` counts as none.
pub(crate) fn streak(down: DVec3, eye_velocity: DVec3) -> DVec3 {
    let eye = if eye_velocity.length() > FASTEST_MPS { DVec3::ZERO } else { eye_velocity };
    (down * FALL_MPS - eye) * EXPOSURE_S
}

/// What one frame's drops are drawn from.
pub(crate) struct RainView {
    pub eye_ecef: DVec3,
    /// m/s, ECEF axes.
    pub eye_velocity: DVec3,
    /// Down at the eye, ECEF axes.
    pub down: Vec3,
    /// The animation clock, seconds.
    pub clock: f32,
    /// Eye-relative world position to clip space, without the temporal jitter: the drops are
    /// drawn after the jitter has been resolved away.
    pub clip: Mat4,
    /// The output's size, pixels, which the drops are drawn at.
    pub output: (u32, u32),
    /// The vertical field of view, radians.
    pub fov_y: f32,
    /// How much of the sky's light at the eye a cloud layer above takes the place of: its
    /// coverage, while the eye is below it.
    pub under_cloud: f32,
}

pub(crate) struct Rain {
    /// How hard it rains, 0 (dry, the default) to 1.
    pub intensity: f32,
    pipeline: Hot<wgpu::RenderPipeline>,
    uniform: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    group: wgpu::BindGroup,
}

impl Rain {
    pub fn new(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout, targets: &Targets) -> Self {
        let device = &gpu.device;
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rain"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rain"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let group = group(gpu, &layout, &uniform, targets);
        let forward = forward_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rain"),
            bind_group_layouts: &[Some(view_layout), Some(&layout), None, Some(&forward)],
            immediate_size: 0,
        });
        let constants = format!("const BOX_M: f32 = {BOX_M:?};\nconst FALL_MPS: f32 = {FALL_MPS:?};\n");
        let sources: Vec<Source> = vec![
            VIEW_WGSL.into(),
            FOG_WGSL.into(),
            FORWARD_WGSL.into(),
            CLOUD_SHADOW.into(),
            constants.into(),
            RAIN.into(),
        ];
        let pipeline = Hot::new(gpu, "rain", sources, move |gpu, source| {
            let device = &gpu.device;
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("rain"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rain"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_rain"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_rain"),
                    compilation_options: Default::default(),
                    targets: &[Some(transparent_target())],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        });
        Self { intensity: 0.0, pipeline, uniform, layout, group }
    }

    pub fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipeline.refresh(gpu, reloads);
    }

    /// New targets: the drops test against their depth.
    pub fn resize(&mut self, gpu: &Gpu, targets: &Targets) {
        self.group = group(gpu, &self.layout, &self.uniform, targets);
    }

    /// Writes this frame's drops; nothing when it is dry.
    pub fn prepare(&self, gpu: &Gpu, frame: &RainView, targets: &Targets) {
        if self.intensity <= 0.0 {
            return;
        }
        let (width, height) = frame.output;
        let per_pixel = 2.0 * (frame.fov_y * 0.5).tan() / height.max(1) as f32;
        let uniform = Uniform {
            clip: frame.clip.to_cols_array_2d(),
            offset: frame
                .eye_ecef
                .map(|c| c.rem_euclid(BOX_M))
                .as_vec3()
                .extend(frame.under_cloud)
                .to_array(),
            streak: streak(frame.down.as_dvec3(), frame.eye_velocity)
                .as_vec3()
                .extend(frame.clock)
                .to_array(),
            down: frame.down.extend(per_pixel).to_array(),
            output: [
                width as f32,
                height as f32,
                targets.width as f32 / width.max(1) as f32,
                targets.height as f32 / height.max(1) as f32,
            ],
        };
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    /// Draws the drops over `target`, the resolved frame at the output's size; nothing when it is
    /// dry.
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        view_group: &wgpu::BindGroup,
        forward_group: &wgpu::BindGroup,
        timer: &mut Timer,
    ) {
        let drops = (self.intensity.clamp(0.0, 1.0) * MAX_DROPS as f32) as u32;
        if drops == 0 {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rain"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            timestamp_writes: timer.render("rain"),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, view_group, &[]);
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_bind_group(3, forward_group, &[]);
        pass.draw(0..6, 0..drops);
    }
}

fn group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    targets: &Targets,
) -> wgpu::BindGroup {
    bind_group(
        gpu,
        layout,
        &[uniform.as_entire_binding(), wgpu::BindingResource::TextureView(&targets.depth)],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drop falls straight down past a still eye, short; past an eye flying at 60 m/s it streaks
    /// back the way the eye came, two metres over the exposure; a jump between frames is ignored.
    #[test]
    fn streaks_follow_the_fall_and_the_eye() {
        let down = DVec3::new(0.0, 0.0, -1.0);
        let still = streak(down, DVec3::ZERO);
        assert!((still - down * (7.0 / 30.0)).length() < 1e-9);
        let flying = streak(down, DVec3::new(60.0, 0.0, 0.0));
        assert!((flying.x + 2.0).abs() < 1e-9 && (flying.z + 7.0 / 30.0).abs() < 1e-9, "{flying}");
        assert_eq!(streak(down, DVec3::new(5_000.0, 0.0, 0.0)), still);
        // The clock wraps every 600 s: the drops fall a whole number of boxes over it.
        let boxes = FALL_MPS * f64::from(crate::CLOCK_WRAP_S) / BOX_M;
        assert_eq!(boxes, boxes.round());
    }
}
