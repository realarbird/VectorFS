//! Offscreen frames read back to the CPU, for fixed-shot comparisons and CI checks without a window.

use anyhow::{Context, Result};

use crate::frame::GeometryPass;
use crate::gpu::{Gpu, NoAdapter};
use crate::ground::ReferenceGround;
use crate::renderer::{FrameInputs, Renderer};

pub const CAPTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Renders frames into an sRGB texture of a fixed size and returns tightly packed RGBA8 rows.
pub struct Capture {
    gpu: Gpu,
    renderer: Renderer,
    width: u32,
    height: u32,
    target: wgpu::Texture,
    readback: wgpu::Buffer,
    padded_row: u32,
}

impl Capture {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let gpu = pollster::block_on(Gpu::new(Gpu::instance(), None, true))?;
        let renderer = Renderer::new(&gpu, CAPTURE_FORMAT, width, height);
        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: CAPTURE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let padded_row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture readback"),
            size: u64::from(padded_row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Ok(Self { gpu, renderer, width, height, target, readback, padded_row })
    }

    /// For GPU tests: a capture, or `None` on a machine without a Vulkan, Metal or DX12 adapter,
    /// after saying so on stderr. Any other failure to open one, a failed device request
    /// included, panics, so the test fails instead of skipping.
    pub fn for_test(width: u32, height: u32) -> Option<Self> {
        match Self::new(width, height) {
            Ok(capture) => Some(capture),
            Err(error) if NoAdapter::caused(&error) => {
                eprintln!("Skipping the GPU part of this test: {error:#}");
                None
            }
            Err(error) => panic!("GPU capture setup failed: {error:#}"),
        }
    }

    /// Adds the WGS84 reference ground, so captures show lit terrain-scale geometry without streaming.
    pub fn add_reference_ground(&mut self) {
        let ground = ReferenceGround::new(&self.gpu, self.renderer.view_layout());
        self.renderer.add_pass(Box::new(ground));
    }

    /// Adds a geometry pass built against this capture's device and view layout.
    pub fn add_pass_with(
        &mut self,
        make: impl FnOnce(&Gpu, &wgpu::BindGroupLayout) -> Box<dyn GeometryPass>,
    ) {
        let pass = make(&self.gpu, self.renderer.view_layout());
        self.renderer.add_pass(pass);
    }

    /// The device, for building geometry passes and overlays that share this capture's renderer.
    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// [`Renderer::reload`] on this capture's device.
    pub fn reload(&mut self) -> crate::Reloads {
        self.renderer.reload(&self.gpu)
    }

    pub fn renderer_mut(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    /// The device and the renderer at once, as the window's code holds them.
    pub fn parts(&mut self) -> (&Gpu, &mut Renderer) {
        (&self.gpu, &mut self.renderer)
    }

    /// [`Renderer::set_render_scale`] on this capture's device.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.renderer.set_render_scale(&self.gpu, scale);
    }

    /// [`Renderer::set_gpu_timing`] on this capture's device.
    pub fn set_gpu_timing(&mut self, on: bool) -> bool {
        self.renderer.set_gpu_timing(&self.gpu, on)
    }

    /// [`Renderer::gpu_times`] on this capture's device: the last frame's GPU milliseconds per pass.
    pub fn gpu_times(&mut self) -> Option<Vec<(&'static str, f64)>> {
        self.renderer.gpu_times(&self.gpu)
    }

    /// [`Renderer::poll_gpu_times`] on this capture's device.
    pub fn poll_gpu_times(&mut self) -> Option<Vec<(&'static str, f64)>> {
        self.renderer.poll_gpu_times(&self.gpu)
    }

    pub fn adapter(&self) -> String {
        let info = self.gpu.adapter.get_info();
        format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type)
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Renders one frame without reading it back and waits until the GPU has finished it: the
    /// whole cost of a frame, CPU encoding and GPU work in series.
    pub fn time_frame(&mut self, inputs: &FrameInputs) -> Result<std::time::Duration> {
        let start = std::time::Instant::now();
        let view = self.target.create_view(&wgpu::TextureViewDescriptor::default());
        self.renderer.render(&self.gpu, &view, inputs);
        self.gpu.device.poll(wgpu::PollType::wait_indefinitely()).context("GPU poll failed")?;
        Ok(start.elapsed())
    }

    pub fn frame(&mut self, inputs: &FrameInputs) -> Result<Vec<u8>> {
        let view = self.target.create_view(&wgpu::TextureViewDescriptor::default());
        self.renderer.render(&self.gpu, &view, inputs);
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d { width: self.width, height: self.height, depth_or_array_layers: 1 },
        );
        self.gpu.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        self.readback.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.gpu.device.poll(wgpu::PollType::wait_indefinitely()).context("GPU poll failed")?;
        receiver.recv().context("readback never completed")?.context("readback mapping failed")?;
        let row = (self.width * 4) as usize;
        let pixels = {
            let mapped = self.readback.slice(..).get_mapped_range().context("readback range unavailable")?;
            mapped.chunks(self.padded_row as usize).flat_map(|padded| &padded[..row]).copied().collect()
        };
        self.readback.unmap();
        Ok(pixels)
    }
}
