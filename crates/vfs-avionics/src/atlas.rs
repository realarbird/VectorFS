//! `2048 x 2048` 3D cockpit instrument texture atlas and detached 2D display renderer.
//!
//! Maps every `gauge_face_*`, `display_face_*`, and `compass_window_quad` mesh in
//! `trainer180_cockpit.glb` to an exact non-overlapping pixel & UV rectangle in a single
//! `wgpu::Texture` updated by `vello 0.11`.
//!
//! # Atlas Resolution & Eye-Distance Justification
//!
//! In `trainer180_cockpit.glb`, the pilot design eye point is at `[0.04, 0.54, -0.25] m` and the
//! main instrument panel (`gauge_face_*` at `x = 0.974 m`) sits `~0.96 m` forward (`~0.65 m` when
//! leaning into the six-pack). At a `55°` vertical field of view on a `2560 x 1440` (`1440p`)
//! display (`~26.2 px/deg`):
//! - A standard `3.125-in` (`79.375 mm`) flight/tachometer gauge subtends `2 * atan(0.03969 / 0.65)
//!   ≈ 7.0°` (`~183 px` diameter at `0.65 m`, `~124 px` at `0.96 m`, and `~360 px` when zoomed in to
//!   `30°` FOV). Allocating [`GAUGE_3125_ATLAS_PX`] (`480 x 480 px`) per `3.125-in` gauge provides
//!   `~2.0x–2.6x` supersampled texel density at normal pilot eye distance and `>1.3x` even when
//!   zoomed in.
//! - A standard `2.25-in` (`57.15 mm`) engine/chronometer gauge subtends `~5.0°` (`~131 px` at
//!   `0.65 m`). Allocating [`GAUGE_225_ATLAS_PX`] (`384 x 384 px`) per `2.25-in` gauge matches the
//!   same texel-per-millimetre density (`~6.7 px/mm`).
//! - All 8 `3.125-in` gauges (`2` rows of `4` -> `1920 x 960`), 5 `2.25-in` gauges (`1` row of `5`
//!   -> `1920 x 384`), and 6 rectangular radio-stack/glareshield displays (`y = 1360..2032`) pack
//!   into a single `2048 x 2048` (`16 MiB` `Rgba8Unorm`) texture (`COCKPIT_ATLAS_SIZE`) with zero
//!   bind-group switches across all 19 cockpit instrument draw calls.

use std::collections::BTreeMap;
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

/// Mip levels of the cockpit atlas. A level 4 texel covers 16 px, and every instrument rectangle
/// edge in the layout is a multiple of 16 px, so no mip texel mixes two instruments.
pub const COCKPIT_ATLAS_MIPS: u32 = 5;

/// Halves one atlas level into the next, averaging the four parent texels in linear light: the
/// atlas holds sRGB-encoded colour in an `Rgba8Unorm` texture that vello can write as storage.
const DOWNSAMPLE_WGSL: &str = r#"
@group(0) @binding(0) var parent: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let x = f32(i32(index & 1u) * 4 - 1);
    let y = f32(i32(index & 2u) * 2 - 1);
    return vec4f(x, y, 0.0, 1.0);
}

fn to_linear(c: vec3f) -> vec3f {
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

fn to_srgb(c: vec3f) -> vec3f {
    return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

@fragment
fn fs_main(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let base = vec2i(position.xy) * 2;
    var sum = vec4f(0.0);
    for (var i = 0; i < 4; i++) {
        let texel = textureLoad(parent, base + vec2i(i & 1, i >> 1), 0);
        sum += vec4f(to_linear(texel.rgb), texel.a);
    }
    let mean = sum * 0.25;
    return vec4f(to_srgb(mean.rgb), mean.a);
}
"#;

/// Pixel width and height allocated to each `3.125-in` (`79.375 mm`) six-pack / CDI / tach gauge.
pub const GAUGE_3125_ATLAS_PX: u32 = 480;

/// Pixel width and height allocated to each `2.25-in` (`57.15 mm`) engine / clock gauge.
pub const GAUGE_225_ATLAS_PX: u32 = 384;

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
    let trimmed = mesh_name
        .strip_prefix("mat_")
        .unwrap_or(mesh_name)
        .strip_suffix("_mesh")
        .unwrap_or(mesh_name.strip_prefix("mat_").unwrap_or(mesh_name));
    let s = f64::from(COCKPIT_ATLAS_SIZE);
    for g in SteamGaugeKind::ALL {
        if g.mesh_name() == trimmed {
            let r = gauge_atlas_rect(g);
            return Some([(r.x0 / s) as f32, (r.y0 / s) as f32, (r.x1 / s) as f32, (r.y1 / s) as f32]);
        }
    }
    for d in DisplayRectKind::ALL {
        if d.mesh_name() == trimmed {
            let r = display_atlas_rect(d);
            return Some([(r.x0 / s) as f32, (r.y0 / s) as f32, (r.x1 / s) as f32, (r.y1 / s) as f32]);
        }
    }
    None
}

/// Returns a map from all 19 cockpit gauge and display mesh names (`gauge_face_*`,
/// `display_face_*`, `compass_window_quad`) to their normalized `[u0, v0, u1, v1]` atlas sub-rects,
/// suitable for passing directly to `vfs_model::ModelController::set_panel`.
pub fn cockpit_panel_uv_rects() -> BTreeMap<String, [f32; 4]> {
    let mut out = BTreeMap::new();
    for g in SteamGaugeKind::ALL {
        let name = g.mesh_name();
        if let Some(rect) = cockpit_mesh_uv_rect(name) {
            out.insert(name.to_owned(), rect);
        }
    }
    for d in DisplayRectKind::ALL {
        let name = d.mesh_name();
        if let Some(rect) = cockpit_mesh_uv_rect(name) {
            out.insert(name.to_owned(), rect);
        }
    }
    out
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

#[derive(Clone, Debug, PartialEq)]
struct RenderedAtlasState {
    readings: InstrumentReadings,
    avionics: AvionicsState,
    airports: Vec<NavAirport>,
    runway: NavRunway,
}

/// GPU-backed `vello 0.11` renderer for the `2048 x 2048` 3D cockpit atlas texture.
pub struct CockpitAvionicsAtlas {
    vello: VelloRenderer,
    scene: Scene,
    fonts: AvionicsFonts,
    texture: wgpu::Texture,
    /// Every mip level, for sampling.
    view: wgpu::TextureView,
    /// One view per mip level: vello writes level 0, and each later level is a render target.
    levels: Vec<wgpu::TextureView>,
    downsample: wgpu::RenderPipeline,
    /// The bind group reading level `i`, for rendering level `i + 1`.
    parents: Vec<wgpu::BindGroup>,
    pub readings: InstrumentReadings,
    pub avionics: AvionicsState,
    pub airports: Vec<NavAirport>,
    pub runway: NavRunway,
    last_rendered: Option<RenderedAtlasState>,
    redraw_count: u64,
}

impl CockpitAvionicsAtlas {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        let use_cpu = gpu.is_software_adapter();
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
            mip_level_count: COCKPIT_ATLAS_MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let levels: Vec<_> = (0..COCKPIT_ATLAS_MIPS)
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("vfs-avionics cockpit atlas level"),
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let (downsample, parents) = downsample_pipeline(gpu, &levels);

        Ok(Self {
            vello,
            scene: Scene::new(),
            fonts: AvionicsFonts::new(),
            texture,
            view,
            levels,
            downsample,
            parents,
            readings: InstrumentReadings::default(),
            avionics: AvionicsState::default(),
            airports: default_teton_airports(),
            runway: NavRunway::kjac_rwy_19(),
            last_rendered: None,
            redraw_count: 0,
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

    /// Total number of GPU `vello` atlas redraws performed since creation.
    pub fn redraw_count(&self) -> u64 {
        self.redraw_count
    }

    /// Returns `true` if `self.readings`, `self.avionics`, `self.airports`, or `self.runway`
    /// differ from the state most recently rendered into the atlas texture.
    pub fn needs_redraw(&self) -> bool {
        self.last_rendered.as_ref().is_none_or(|prev| {
            prev.readings != self.readings
                || prev.avionics != self.avionics
                || prev.airports != self.airports
                || prev.runway != self.runway
        })
    }

    /// Re-renders the `2048 x 2048` atlas texture only when [`Self::needs_redraw`] is `true`,
    /// returning `Ok(true)` if a GPU redraw occurred or `Ok(false)` if skipped.
    pub fn render_if_changed(&mut self, gpu: &Gpu) -> Result<bool> {
        if !self.needs_redraw() {
            return Ok(false);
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
                &self.levels[0],
                &RenderParams {
                    base_color: palette::ATLAS_BG,
                    width: COCKPIT_ATLAS_SIZE,
                    height: COCKPIT_ATLAS_SIZE,
                    antialiasing_method: AaConfig::Area,
                },
            )
            .context("vello render_to_texture failed for cockpit atlas")?;
        self.render_mips(gpu);
        self.last_rendered = Some(RenderedAtlasState {
            readings: self.readings.clone(),
            avionics: self.avionics.clone(),
            airports: self.airports.clone(),
            runway: self.runway.clone(),
        });
        self.redraw_count += 1;
        Ok(true)
    }

    /// Rebuilds every level below the first from the one above it.
    fn render_mips(&self, gpu: &Gpu) {
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("vfs-avionics cockpit atlas mips"),
        });
        for (target, parent) in self.levels[1..].iter().zip(&self.parents) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vfs-avionics cockpit atlas mip"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.downsample);
            pass.set_bind_group(0, parent, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([encoder.finish()]);
    }

    /// Updates `self.readings` to `readings` and renders the atlas if changed, returning `Ok(true)`
    /// when a redraw was performed or `Ok(false)` when skipped.
    pub fn render_readings(&mut self, gpu: &Gpu, readings: &InstrumentReadings) -> Result<bool> {
        self.readings = readings.clone();
        self.render_if_changed(gpu)
    }

    /// Steps instrument dynamics from `snapshot` of an aircraft wired as `systems` says, and
    /// re-renders the `2048 x 2048` atlas texture if the resulting [`InstrumentReadings`] or
    /// [`AvionicsState`] changed.
    ///
    /// Returns `Ok(true)` if the atlas texture was redrawn, or `Ok(false)` if skipped.
    pub fn update_and_render(
        &mut self,
        gpu: &Gpu,
        snapshot: Option<&SimulationSnapshot>,
        systems: Option<&vfs_core::systems::SystemsDefinition>,
        dt: f64,
    ) -> Result<bool> {
        if let Some(snap) = snapshot {
            self.readings.update_wired(snap, systems, &mut self.avionics, &self.runway, dt);
        }
        self.render_if_changed(gpu)
    }
}

/// The pipeline that renders each atlas level from the one above, and a bind group per parent.
fn downsample_pipeline(
    gpu: &Gpu,
    levels: &[wgpu::TextureView],
) -> (wgpu::RenderPipeline, Vec<wgpu::BindGroup>) {
    let device = &gpu.device;
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("vfs-avionics atlas downsample"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vfs-avionics atlas downsample"),
        source: wgpu::ShaderSource::Wgsl(DOWNSAMPLE_WGSL.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("vfs-avionics atlas downsample"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vfs-avionics atlas downsample"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    let parents = levels[..levels.len() - 1]
        .iter()
        .map(|parent| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vfs-avionics atlas downsample parent"),
                layout: &layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(parent),
                }],
            })
        })
        .collect();
    (pipeline, parents)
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
    let use_cpu = gpu.is_software_adapter();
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

#[cfg(test)]
mod mip_tests {
    use super::*;
    use vfs_render::Capture;

    #[test]
    fn every_instrument_edge_lies_on_the_coarsest_mip_texel_grid() {
        let texel = f64::from(1_u32 << (COCKPIT_ATLAS_MIPS - 1));
        let rects = cockpit_panel_uv_rects();
        assert_eq!(rects.len(), 19);
        for (name, rect) in rects {
            for edge in rect {
                let px = f64::from(edge) * f64::from(COCKPIT_ATLAS_SIZE);
                assert!((px / texel - (px / texel).round()).abs() < 1e-3, "{name} edge at {px} px");
            }
        }
    }

    fn read_level(gpu: &Gpu, texture: &wgpu::Texture, level: u32) -> (u32, Vec<u8>) {
        let size = COCKPIT_ATLAS_SIZE >> level;
        let row = (size * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("atlas level readback"),
            size: u64::from(row * size),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(size),
                },
            },
            wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        );
        gpu.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let pixels = buffer
            .slice(..)
            .get_mapped_range()
            .unwrap()
            .chunks(row as usize)
            .flat_map(|padded| padded[..(size * 4) as usize].to_vec())
            .collect();
        (size, pixels)
    }

    fn linear(c: u8) -> f64 {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }

    fn encoded(c: f64) -> f64 {
        255.0 * if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
    }

    #[test]
    fn each_mip_level_is_the_linear_light_mean_of_the_one_above() {
        let Ok(capture) = Capture::new(64, 64) else {
            eprintln!("Skipping atlas mip test: no GPU adapter");
            return;
        };
        let gpu = capture.gpu();
        if gpu.is_software_adapter() {
            eprintln!("Skipping atlas mip test on software adapter ({})", capture.adapter());
            return;
        }
        let mut atlas = CockpitAvionicsAtlas::new(gpu).unwrap();
        let mut readings = InstrumentReadings::default();
        readings.ias_knots = 95.0;
        readings.indicated_altitude_ft = 6_450.0;
        assert!(atlas.render_readings(gpu, &readings).unwrap());
        assert_eq!(atlas.view().texture().mip_level_count(), COCKPIT_ATLAS_MIPS);
        let (mut size, mut parent) = read_level(gpu, atlas.texture(), 0);
        for level in 1..COCKPIT_ATLAS_MIPS {
            let (child_size, child) = read_level(gpu, atlas.texture(), level);
            assert_eq!(child_size * 2, size);
            let mut worst = 0.0_f64;
            let mut varied = 0;
            for y in 0..child_size {
                for x in 0..child_size {
                    let texel = |dx: u32, dy: u32, c: usize| {
                        parent[(((2 * y + dy) * size + 2 * x + dx) * 4) as usize + c]
                    };
                    for c in 0..3 {
                        let corners = [texel(0, 0, c), texel(1, 0, c), texel(0, 1, c), texel(1, 1, c)];
                        if corners.iter().any(|&v| v != corners[0]) {
                            varied += 1;
                        }
                        let mean = encoded(corners.iter().map(|&v| linear(v)).sum::<f64>() / 4.0);
                        let got = f64::from(child[((y * child_size + x) * 4) as usize + c]);
                        worst = worst.max((got - mean).abs());
                    }
                }
            }
            assert!(varied > 1_000, "level {level} has too little detail to check ({varied})");
            assert!(worst <= 1.5, "level {level} differs from the linear-light mean by {worst}");
            (size, parent) = (child_size, child);
        }
    }
}
