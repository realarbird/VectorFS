//! `2048 x 2048` 3D cockpit instrument texture atlas and detached 2D display renderer.
//!
//! Maps every `gauge_face_*`, `display_face_*`, and `compass_window_quad` mesh in
//! `trainer180_cockpit.glb` to an exact non-overlapping pixel & UV rectangle in a single
//! `wgpu::Texture` updated by `vello 0.11`.

use std::path::Path;

use anyhow::{Context, Result};
use vello::kurbo::Rect;
use vello::{AaConfig, AaSupport, RenderParams, Renderer as VelloRenderer, RendererOptions, Scene};
use vfs_core::types::{SimulationSnapshot, Weather};
use vfs_render::Gpu;

use crate::displays::{draw_engine, draw_engineering, draw_nd, draw_pfd};
use crate::fonts::AvionicsFonts;
use crate::palette;
use crate::radio_stack::{DisplayRectKind, draw_rectangular_display};
use crate::state::{AvionicsState, InstrumentReadings, NavAirport, NavRunway, default_teton_airports};
use crate::steam_gauges::{SteamGaugeKind, draw_steam_gauge};

/// Width and height of the 3D cockpit instrument & display atlas texture in pixels.
pub const COCKPIT_ATLAS_SIZE: u32 = 2048;

/// Returns the pixel rectangle within the `2048 x 2048` cockpit atlas for a circular [`SteamGaugeKind`].
pub const fn gauge_atlas_rect(kind: SteamGaugeKind) -> Rect {
    match kind {
        // Row 0: four 3.125-in gauges (480 x 480)
        SteamGaugeKind::Airspeed => Rect::new(0.0, 0.0, 480.0, 480.0),
        SteamGaugeKind::Attitude => Rect::new(480.0, 0.0, 960.0, 480.0),
        SteamGaugeKind::Altimeter => Rect::new(960.0, 0.0, 1440.0, 480.0),
        SteamGaugeKind::Cdi1 => Rect::new(1440.0, 0.0, 1920.0, 480.0),
        // Row 1: four 3.125-in gauges (480 x 480)
        SteamGaugeKind::TurnCoordinator => Rect::new(0.0, 480.0, 480.0, 960.0),
        SteamGaugeKind::DirectionalGyro => Rect::new(480.0, 480.0, 960.0, 960.0),
        SteamGaugeKind::VerticalSpeed => Rect::new(960.0, 480.0, 1440.0, 960.0),
        SteamGaugeKind::Tachometer => Rect::new(1440.0, 480.0, 1920.0, 960.0),
        // Row 2: five 2.25-in gauges (384 x 384)
        SteamGaugeKind::Clock => Rect::new(0.0, 960.0, 384.0, 1344.0),
        SteamGaugeKind::FuelQuantity => Rect::new(384.0, 960.0, 768.0, 1344.0),
        SteamGaugeKind::EgtFuelFlow => Rect::new(768.0, 960.0, 1152.0, 1344.0),
        SteamGaugeKind::OilTempPress => Rect::new(1152.0, 960.0, 1536.0, 1344.0),
        SteamGaugeKind::VacuumAmmeter => Rect::new(1536.0, 960.0, 1920.0, 1344.0),
    }
}

/// Returns the pixel rectangle within the `2048 x 2048` cockpit atlas for a rectangular [`DisplayRectKind`].
pub const fn display_atlas_rect(kind: DisplayRectKind) -> Rect {
    match kind {
        DisplayRectKind::Annunciator => Rect::new(16.0, 1360.0, 960.0, 1520.0),
        DisplayRectKind::WetCompass => Rect::new(976.0, 1360.0, 1456.0, 1520.0),
        DisplayRectKind::Autopilot => Rect::new(16.0, 1536.0, 960.0, 1680.0),
        DisplayRectKind::Transponder => Rect::new(976.0, 1536.0, 1616.0, 1680.0),
        DisplayRectKind::NavCom => Rect::new(16.0, 1696.0, 496.0, 2032.0),
        DisplayRectKind::GpsMap => Rect::new(512.0, 1696.0, 1408.0, 2032.0),
    }
}

/// Returns the normalized `[u0, v0, u1, v1]` UV rectangle in `[0.0, 1.0]` for any cockpit
/// gauge or display mesh name (`gauge_face_*`, `display_face_*`, `compass_window_quad`).
pub fn cockpit_mesh_uv_rect(mesh_name: &str) -> Option<[f32; 4]> {
    let s = f64::from(COCKPIT_ATLAS_SIZE);
    for g in SteamGaugeKind::ALL {
        if g.mesh_name() == mesh_name {
            let r = gauge_atlas_rect(g);
            return Some([(r.x0 / s) as f32, (r.y0 / s) as f32, (r.x1 / s) as f32, (r.y1 / s) as f32]);
        }
    }
    for d in DisplayRectKind::ALL {
        if d.mesh_name() == mesh_name {
            let r = display_atlas_rect(d);
            return Some([(r.x0 / s) as f32, (r.y0 / s) as f32, (r.x1 / s) as f32, (r.y1 / s) as f32]);
        }
    }
    None
}

/// Builds the complete `2048 x 2048` 3D cockpit instrument and radio-stack `vello::Scene`.
pub fn build_cockpit_atlas_scene(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    readings: &InstrumentReadings,
    avionics: &AvionicsState,
    airports: &[NavAirport],
    runway: &NavRunway,
) {
    scene.reset();
    for kind in SteamGaugeKind::ALL {
        let rect = gauge_atlas_rect(kind);
        draw_steam_gauge(scene, fonts, kind, rect, readings, avionics);
    }
    for kind in DisplayRectKind::ALL {
        let rect = display_atlas_rect(kind);
        draw_rectangular_display(scene, fonts, kind, rect, readings, avionics, airports, runway);
    }
}

/// Builds the detached 2D avionics panel (`980 x 480` logical frame: `PFD 460x320`, `ND 350x320`,
/// `Engine 170x320` on top row; `Engineering 980x160` on bottom row).
pub fn build_detached_panel_scene(
    scene: &mut Scene,
    fonts: &mut AvionicsFonts,
    snapshot: Option<&SimulationSnapshot>,
    airports: &[NavAirport],
    runway: &NavRunway,
    weather: &Weather,
    history: &[SimulationSnapshot],
) {
    scene.reset();
    draw_pfd(scene, fonts, Rect::new(0.0, 0.0, 460.0, 320.0), snapshot, weather.qnh);
    draw_nd(scene, fonts, Rect::new(460.0, 0.0, 810.0, 320.0), snapshot, airports, runway, weather, history);
    draw_engine(scene, fonts, Rect::new(810.0, 0.0, 980.0, 320.0), snapshot);
    draw_engineering(scene, fonts, Rect::new(0.0, 320.0, 980.0, 480.0), history);
}

/// GPU-backed `vello 0.11` renderer for the `2048 x 2048` 3D cockpit atlas texture.
pub struct CockpitAvionicsAtlas {
    vello: VelloRenderer,
    scene: Scene,
    fonts: AvionicsFonts,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    pub readings: InstrumentReadings,
    pub avionics: AvionicsState,
    pub airports: Vec<NavAirport>,
    pub runway: NavRunway,
}

impl CockpitAvionicsAtlas {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        let use_cpu = gpu.adapter.get_info().device_type == wgpu::DeviceType::Cpu;
        let vello = VelloRenderer::new(
            &gpu.device,
            RendererOptions { use_cpu, antialiasing_support: AaSupport::area_only(), ..Default::default() },
        )
        .context("failed to create vello renderer for CockpitAvionicsAtlas")?;

        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vfs-avionics cockpit atlas"),
            size: wgpu::Extent3d {
                width: COCKPIT_ATLAS_SIZE,
                height: COCKPIT_ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        Ok(Self {
            vello,
            scene: Scene::new(),
            fonts: AvionicsFonts::new(),
            texture,
            view,
            readings: InstrumentReadings::default(),
            avionics: AvionicsState::default(),
            airports: default_teton_airports(),
            runway: NavRunway::kjac_rwy_19(),
        })
    }

    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Steps instrument dynamics from `snapshot` and re-renders the `2048 x 2048` atlas texture.
    pub fn update_and_render(
        &mut self,
        gpu: &Gpu,
        snapshot: Option<&SimulationSnapshot>,
        dt: f64,
    ) -> Result<()> {
        if let Some(snap) = snapshot {
            self.readings.update(snap, &mut self.avionics, &self.runway, dt);
        }
        build_cockpit_atlas_scene(
            &mut self.scene,
            &mut self.fonts,
            &self.readings,
            &self.avionics,
            &self.airports,
            &self.runway,
        );
        self.vello
            .render_to_texture(
                &gpu.device,
                &gpu.queue,
                &self.scene,
                &self.view,
                &RenderParams {
                    base_color: palette::ATLAS_BG,
                    width: COCKPIT_ATLAS_SIZE,
                    height: COCKPIT_ATLAS_SIZE,
                    antialiasing_method: AaConfig::Area,
                },
            )
            .context("vello render_to_texture failed for cockpit atlas")?;
        Ok(())
    }
}

/// Renders an arbitrary `vello::Scene` of `width x height` to an offscreen RGBA8 buffer and saves a PNG.
pub fn render_scene_to_png(
    gpu: &Gpu,
    scene: &Scene,
    width: u32,
    height: u32,
    base_color: vello::peniko::Color,
    path: &Path,
) -> Result<Vec<u8>> {
    let use_cpu = gpu.adapter.get_info().device_type == wgpu::DeviceType::Cpu;
    let mut vello = VelloRenderer::new(
        &gpu.device,
        RendererOptions { use_cpu, antialiasing_support: AaSupport::area_only(), ..Default::default() },
    )
    .context("failed to initialize vello renderer")?;

    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("vfs-avionics offscreen target"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

    vello
        .render_to_texture(
            &gpu.device,
            &gpu.queue,
            scene,
            &view,
            &RenderParams { base_color, width, height, antialiasing_method: AaConfig::Area },
        )
        .context("vello render_to_texture failed")?;

    let bytes_per_row = (width * 4).div_ceil(256) * 256;
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("vfs-avionics readback"),
        size: u64::from(bytes_per_row) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("vfs-avionics readback copy"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    gpu.queue.submit(Some(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().context("map_async channel closed")??;

    let mapped = slice.get_mapped_range()?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * bytes_per_row) as usize;
        let end = start + (width * 4) as usize;
        pixels.extend_from_slice(&mapped[start..end]);
    }
    drop(mapped);
    readback.unmap();

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::File::create(path).with_context(|| format!("failed to create {}", path.display()))?;
    let mut png_encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    png_encoder.set_color(png::ColorType::Rgba);
    png_encoder.set_depth(png::BitDepth::Eight);
    png_encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    png_encoder.write_header()?.write_image_data(&pixels)?;
    Ok(pixels)
}
