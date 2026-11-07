use anyhow::{Context, Result, bail, ensure};

use crate::renderer::{FrameInputs, Renderer};

/// Colour the offscreen smoke test clears to and reads back.
const SMOKE: wgpu::Color = wgpu::Color { r: 0.28, g: 0.45, b: 0.72, a: 1.0 };

/// One adapter, device and queue shared by every window and offscreen target.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    /// A wgpu instance on the backends the renderer runs on: Vulkan, Metal and DX12. OpenGL is
    /// left out because the lighting and occlusion passes load depth texels, which wgpu's GLSL
    /// translation refuses, so a machine with only OpenGL finds no adapter instead of failing at
    /// the first pipeline.
    pub fn instance() -> wgpu::Instance {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::PRIMARY;
        wgpu::Instance::new(descriptor)
    }

    /// Whether this adapter executes graphics on the CPU (for example Windows WARP).
    /// Callers may gate driver-sensitive capture checks without disabling the smoke renderer.
    pub fn is_software_adapter(&self) -> bool {
        self.adapter.get_info().device_type == wgpu::DeviceType::Cpu
    }

    /// Picks the high-performance adapter. With `allow_fallback`, a missing hardware adapter falls back
    /// to the software one, which is how Windows CI renders without a GPU.
    pub async fn new(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        allow_fallback: bool,
    ) -> Result<Self> {
        let mut options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: surface,
            apply_limit_buckets: false,
        };
        let adapter = match instance.request_adapter(&options).await {
            Ok(adapter) => adapter,
            Err(error) if allow_fallback => {
                log::warn!("No hardware adapter ({error}); trying the software adapter");
                options.force_fallback_adapter = true;
                instance.request_adapter(&options).await.context("no hardware or software GPU adapter")?
            }
            Err(error) => return Err(error).context("no compatible GPU adapter"),
        };
        let info = adapter.get_info();
        log::info!("GPU: {} ({:?}, {:?})", info.name, info.backend, info.device_type);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("vectorfs"),
                required_limits: adapter.limits(),
                ..Default::default()
            })
            .await
            .context("GPU device request failed")?;
        Ok(Self { instance, adapter, device, queue })
    }

    /// Opens a device for a window and configures its swap chain.
    pub fn for_window(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<(Self, Presenter)> {
        let instance = Self::instance();
        let surface = instance.create_surface(target).context("window surface creation failed")?;
        let gpu = pollster::block_on(Self::new(instance, Some(&surface), false))?;
        let presenter = Presenter::new(&gpu, surface, width, height)?;
        Ok((gpu, presenter))
    }
}

/// A window's swap chain.
pub struct Presenter {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl Presenter {
    fn new(gpu: &Gpu, surface: wgpu::Surface<'static>, width: u32, height: u32) -> Result<Self> {
        let mut config = surface
            .get_default_config(&gpu.adapter, width.max(1), height.max(1))
            .context("window surface is not supported by the adapter")?;
        // Tone mapping writes linear values and relies on an sRGB target to encode them.
        let capabilities = surface.get_capabilities(&gpu.adapter);
        if let Some(&srgb) = capabilities.formats.iter().find(|format| format.is_srgb()) {
            config.format = srgb;
        }
        ensure!(config.format.is_srgb(), "window surface offers no sRGB format");
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);
        Ok(Self { surface, config })
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&gpu.device, &self.config);
    }

    /// Draws one frame. A lost or outdated swap chain is rebuilt and the frame skipped.
    pub fn render(&mut self, gpu: &Gpu, renderer: &mut Renderer, inputs: &FrameInputs) -> Result<()> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.surface.configure(&gpu.device, &self.config);
                frame
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&gpu.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return Ok(()),
            wgpu::CurrentSurfaceTexture::Lost => bail!("window surface lost"),
            wgpu::CurrentSurfaceTexture::Validation => bail!("swap chain validation error"),
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        renderer.resize(gpu, self.config.width, self.config.height);
        renderer.render(gpu, &view, inputs);
        gpu.queue.present(frame);
        Ok(())
    }
}

fn clear(encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, colour: wgpu::Color) {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(colour), store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    });
}

/// Clears an offscreen target and reads it back, proving a device, a render pass and readback work
/// without a window. Returns the adapter description.
pub fn smoke_test() -> Result<String> {
    pollster::block_on(async {
        let gpu = Gpu::new(Gpu::instance(), None, true).await?;
        const SIZE: u32 = 64;
        let extent = wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("smoke"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let bytes_per_row = SIZE * 4;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("smoke readback"),
            size: u64::from(bytes_per_row * SIZE),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        clear(&mut encoder, &texture.create_view(&wgpu::TextureViewDescriptor::default()), SMOKE);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(SIZE),
                },
            },
            extent,
        );
        gpu.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).context("GPU poll failed")?;
        receiver.recv().context("readback never completed")?.context("readback mapping failed")?;
        let pixel: [u8; 4] =
            buffer.slice(..).get_mapped_range().context("readback range unavailable")?[..4].try_into()?;
        let expected = [SMOKE.r, SMOKE.g, SMOKE.b, SMOKE.a].map(|c| (c * 255.0).round() as u8);
        ensure!(
            pixel.iter().zip(expected).all(|(&got, want)| got.abs_diff(want) <= 1),
            "cleared pixel {pixel:?}, expected {expected:?}"
        );
        let info = gpu.adapter.get_info();
        Ok(format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type))
    })
}
