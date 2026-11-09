//! A stand-in load for passes not written yet, so the bench can check the frame budget they will
//! share: M2's gate is the M4 meeting the Balanced target with it. It is a fullscreen pass of
//! arithmetic at the render size, into a scratch target nothing reads, so it costs GPU time and
//! changes nothing in the frame. While pass times are being taken, each reading scales its rounds
//! towards the target time; without them it keeps the rounds it has. Off by default.

use bytemuck::{Pod, Zeroable};

use crate::atmosphere::{bind_group, uniform_entry};
use crate::frame::Targets;
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader};
use crate::renderer::{draw_fullscreen, fullscreen_hot};
use crate::timing::Timer;

const STAND_IN: Shader = crate::shader!("shaders/stand_in.wgsl");
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
/// Rounds before any calibration.
const FIRST_ROUNDS: f64 = 64.0;
const MAX_ROUNDS: f64 = 65_536.0;
/// The most one reading may scale the rounds by, either way, so a noisy frame can't swing them.
const MAX_STEP: f64 = 2.0;
/// The name its pass is timed under.
pub(crate) const NAME: &str = "stand-in";

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    rounds: u32,
    pad: [u32; 3],
}

pub(crate) struct StandIn {
    /// GPU milliseconds to cost, or `None` to cost nothing.
    pub target_ms: Option<f32>,
    rounds: f64,
    /// Whether a reading has scaled the rounds since the target was set.
    pub calibrated: bool,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
    pipeline: Hot<wgpu::RenderPipeline>,
    scratch: wgpu::TextureView,
}

impl StandIn {
    pub fn new(gpu: &Gpu, targets: &Targets) -> Self {
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stand-in"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::FRAGMENT)],
        });
        let uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stand-in"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = bind_group(gpu, &layout, &[uniform.as_entire_binding()]);
        let pipeline = fullscreen_hot(gpu, NAME, vec![STAND_IN.into()], &[&layout], FORMAT);
        Self {
            target_ms: None,
            rounds: FIRST_ROUNDS,
            calibrated: false,
            uniform,
            group,
            pipeline,
            scratch: scratch(gpu, targets),
        }
    }

    pub fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipeline.refresh(gpu, reloads);
    }

    pub fn resize(&mut self, gpu: &Gpu, targets: &Targets) {
        self.scratch = scratch(gpu, targets);
    }

    pub fn set(&mut self, target_ms: Option<f32>) {
        let target_ms = target_ms.filter(|ms| ms.is_finite() && *ms > 0.0);
        if target_ms != self.target_ms {
            self.target_ms = target_ms;
            self.calibrated = false;
        }
    }

    pub fn run(&self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, timer: &mut Timer) {
        if self.target_ms.is_none() {
            return;
        }
        let uniform = Uniform { rounds: self.rounds as u32, pad: [0; 3] };
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        draw_fullscreen(encoder, NAME, &self.scratch, &self.pipeline, &[&self.group], timer.render(NAME));
    }

    /// Scales the rounds towards the target from a frame's pass times, if they include this pass.
    pub fn calibrate(&mut self, times: &[(&'static str, f64)]) {
        let Some(target) = self.target_ms else { return };
        let Some(&(_, measured)) = times.iter().find(|(name, _)| *name == NAME) else { return };
        self.rounds = next_rounds(self.rounds, f64::from(target), measured);
        self.calibrated = true;
    }

    /// The rounds now asked for, for reports.
    pub fn rounds(&self) -> u32 {
        self.rounds as u32
    }
}

/// Rounds that would take `target` milliseconds if the time were proportional to them, at most
/// [`MAX_STEP`] times more or fewer than `rounds`.
fn next_rounds(rounds: f64, target: f64, measured: f64) -> f64 {
    let ratio = if measured > 1e-3 { (target / measured).clamp(1.0 / MAX_STEP, MAX_STEP) } else { MAX_STEP };
    (rounds * ratio).clamp(1.0, MAX_ROUNDS)
}

fn scratch(gpu: &Gpu, targets: &Targets) -> wgpu::TextureView {
    gpu.device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("stand-in"),
            size: wgpu::Extent3d { width: targets.width, height: targets.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_move_towards_the_target_by_at_most_a_step() {
        assert_eq!(next_rounds(100.0, 4.0, 2.0), 200.0);
        assert_eq!(next_rounds(100.0, 4.0, 1.0), 200.0);
        assert_eq!(next_rounds(100.0, 1.0, 4.0), 50.0);
        assert!((next_rounds(100.0, 3.0, 2.0) - 150.0).abs() < 1e-9);
        // An unmeasurably short pass doubles; the rounds stay in range.
        assert_eq!(next_rounds(100.0, 4.0, 0.0), 200.0);
        assert_eq!(next_rounds(1.0, 1.0, 10.0), 1.0);
        assert_eq!(next_rounds(MAX_ROUNDS, 10.0, 1.0), MAX_ROUNDS);
    }
}
