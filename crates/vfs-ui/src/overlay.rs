//! `vello 0.11` display-space `OverlayPass` implementation and offscreen capture helpers.

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use vello::{AaConfig, AaSupport, RenderParams, Renderer as VelloRenderer, RendererOptions, Scene};
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::glam::DVec3;
use vfs_render::{CAPTURE_FORMAT, Capture, FrameInputs, Gpu, OverlayPass};
use winit::event::WindowEvent;

use crate::airport_finder::AirportSource;
use crate::controls_calibration::{ControlsAction, ControlsCalibration};
use crate::first_run::{FirstRunAction, FirstRunSheet};
use crate::fonts::UiFonts;
use crate::graphics_sheet::{GraphicsAction, GraphicsAudioSheet, GraphicsState};
use crate::hangar_home::{HangarAction, HangarHome};
use crate::in_flight::{CameraMode, InFlightAction, InFlightHud};
use crate::pause_menu::{FlightSummary, PauseAction, PauseMenu, SampleFlightSummary};
use crate::preflight_sheet::{AircraftHandbookSpecs, PreflightAction, PreflightSheet};
use crate::tokens;
use crate::weather_sheet::{SeasonChoice, WeatherAction, WeatherDraft, WeatherTimeSheet};
use crate::world_map::{AirportChoice, InitialAircraftState, WorldMapAction, WorldMapPlanner};

/// Active native UI screen rendered by [`UiOverlay`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiScreen {
    InFlight,
    PauseMenu,
    HangarHome,
    WorldMapPlanner,
    ControlsCalibration,
    WeatherTime,
    GraphicsAudio,
    Preflight,
    FirstRun,
}

/// The world map's back-button label for a map opened from `from`, which
/// [`WorldMapAction::Back`] returns to.
pub fn back_label_for(from: UiScreen) -> &'static str {
    match from {
        UiScreen::InFlight => "← Flight",
        UiScreen::PauseMenu => "← Pause",
        UiScreen::HangarHome => "← Hangar",
        UiScreen::ControlsCalibration => "← Controls",
        UiScreen::WorldMapPlanner => "← Back",
        UiScreen::WeatherTime => "← Weather",
        UiScreen::GraphicsAudio => "← Graphics",
        UiScreen::Preflight => "← Preflight",
        UiScreen::FirstRun => "← Welcome",
    }
}

/// Unified action emitted by [`UiOverlay::handle_screen_event`] across all product screens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiEventAction {
    InFlight(InFlightAction),
    Pause(PauseAction),
    Hangar(HangarAction),
    WorldMap(WorldMapAction),
    Controls(ControlsAction),
    Weather(WeatherAction),
    Graphics(GraphicsAction),
    Preflight(PreflightAction),
    FirstRun(FirstRunAction),
}

const COMPOSITE_WGSL: &str = r#"
struct CompositeParams {
    target_is_srgb: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0) var<uniform> params: CompositeParams;
@group(0) @binding(1) var ui_tex: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    let x = f32(i32(vertex_index & 1u) * 4 - 1);
    let y = f32(i32(vertex_index & 2u) * 2 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn srgb_to_linear_channel(c: f32) -> f32 {
    if c <= 0.04045 {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_to_linear_channel(rgb.r),
        srgb_to_linear_channel(rgb.g),
        srgb_to_linear_channel(rgb.b),
    );
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let coords = vec2<i32>(pos.xy);
    let src = textureLoad(ui_tex, coords, 0);
    if src.a <= 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let rgb = select(src.rgb, srgb_to_linear(src.rgb), params.target_is_srgb != 0u);
    return vec4<f32>(rgb, src.a);
}
"#;

fn build_scaled_scene(
    scene: &mut Scene,
    scale_factor: f64,
    phys_width: u32,
    phys_height: u32,
    draw_logical: impl FnOnce(&mut Scene, u32, u32),
) {
    scene.reset();
    let scale = scale_factor.clamp(0.5, 4.0);
    let lw = ((f64::from(phys_width.max(1)) / scale).round() as u32).max(1);
    let lh = ((f64::from(phys_height.max(1)) / scale).round() as u32).max(1);
    if (scale - 1.0).abs() > 1e-4 {
        let mut logical = Scene::new();
        draw_logical(&mut logical, lw, lh);
        scene.append(&logical, Some(vello::kurbo::Affine::scale(scale)));
    } else {
        draw_logical(scene, lw, lh);
    }
}

/// Display-space UI overlay rendered via `vello 0.11` into an `Rgba8Unorm` storage texture and
/// composited over the post-tonemap sRGB target.
pub struct UiOverlay<S: FlightSummary = SampleFlightSummary> {
    vello: VelloRenderer,
    scene: Scene,
    fonts: UiFonts,
    screen: UiScreen,
    previous_screen: UiScreen,
    in_flight: InFlightHud,
    pause_menu: PauseMenu,
    hangar_home: HangarHome,
    world_map: WorldMapPlanner,
    controls_calibration: ControlsCalibration,
    weather_sheet: WeatherTimeSheet,
    graphics_sheet: GraphicsAudioSheet,
    preflight_sheet: PreflightSheet,
    first_run: FirstRunSheet,
    summary: S,
    size: (u32, u32),
    scene_dirty: bool,
    vello_texture: wgpu::Texture,
    vello_view: wgpu::TextureView,
    params_buffer: wgpu::Buffer,
    bind_group_layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

impl UiOverlay<SampleFlightSummary> {
    /// Creates a new `UiOverlay` with the default KJAC Teton approach `SampleFlightSummary`.
    pub fn new(gpu: &Gpu, output_format: wgpu::TextureFormat, width: u32, height: u32) -> Result<Self> {
        Self::with_summary(gpu, output_format, width, height, SampleFlightSummary::default())
    }
}

impl<S: FlightSummary> UiOverlay<S> {
    /// Creates a new `UiOverlay` bound to `summary`.
    pub fn with_summary(
        gpu: &Gpu,
        output_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        summary: S,
    ) -> Result<Self> {
        let width = width.max(1);
        let height = height.max(1);
        let vello = VelloRenderer::new(
            &gpu.device,
            RendererOptions {
                use_cpu: false,
                antialiasing_support: AaSupport::area_only(),
                ..Default::default()
            },
        )
        .context("failed to initialize vello 0.11 renderer")?;

        let (vello_texture, vello_view) = create_vello_target(&gpu.device, width, height);

        let (params_buffer, bind_group_layout, pipeline) = composite_pipeline(gpu, output_format);
        let bind_group =
            create_composite_bind_group(&gpu.device, &bind_group_layout, &params_buffer, &vello_view);

        let mut pause_menu = PauseMenu::new();
        pause_menu.ensure_layout(width, height);
        let mut in_flight = InFlightHud::new();
        in_flight.ensure_layout(width, height);
        let mut hangar_home = HangarHome::new();
        hangar_home.ensure_layout(width, height);
        let mut world_map = WorldMapPlanner::new();
        world_map.ensure_layout(width, height);
        let mut controls_calibration = ControlsCalibration::new();
        controls_calibration.ensure_layout(width, height);
        let mut weather_sheet = WeatherTimeSheet::new();
        weather_sheet.ensure_layout(width, height);
        let mut graphics_sheet = GraphicsAudioSheet::new();
        graphics_sheet.ensure_layout(width, height);
        let mut preflight_sheet = PreflightSheet::new();
        preflight_sheet.ensure_layout(width, height);
        let mut first_run = FirstRunSheet::new();
        first_run.ensure_layout(width, height);

        Ok(Self {
            vello,
            scene: Scene::new(),
            fonts: UiFonts::new(),
            screen: UiScreen::PauseMenu,
            previous_screen: UiScreen::InFlight,
            in_flight,
            pause_menu,
            hangar_home,
            world_map,
            controls_calibration,
            weather_sheet,
            graphics_sheet,
            preflight_sheet,
            first_run,
            summary,
            size: (width, height),
            scene_dirty: true,
            vello_texture,
            vello_view,
            params_buffer,
            bind_group_layout,
            bind_group,
            pipeline,
        })
    }

    pub fn screen(&self) -> UiScreen {
        self.screen
    }

    pub fn set_screen(&mut self, screen: UiScreen) {
        if self.screen != screen {
            let from = self.screen;
            match screen {
                UiScreen::WorldMapPlanner => self.world_map.set_back_label(back_label_for(from)),
                UiScreen::WeatherTime => {
                    let flown = self.world_map.flown().or(self.world_map.active_launch());
                    let station = flown.map_or("KJAC", |(icao, _)| icao).to_owned();
                    self.weather_sheet.set_context(
                        &station,
                        back_label_for(from),
                        from == UiScreen::InFlight,
                    );
                }
                UiScreen::GraphicsAudio => self.graphics_sheet.set_back_label(back_label_for(from)),
                UiScreen::Preflight => self.preflight_sheet.set_back_label(back_label_for(from)),
                _ => {}
            }
            self.previous_screen = from;
            self.screen = screen;
            self.scene_dirty = true;
        }
    }

    pub fn in_flight(&self) -> &InFlightHud {
        &self.in_flight
    }

    pub fn in_flight_mut(&mut self) -> &mut InFlightHud {
        self.scene_dirty = true;
        &mut self.in_flight
    }

    pub fn pause_menu(&self) -> &PauseMenu {
        &self.pause_menu
    }

    pub fn pause_menu_mut(&mut self) -> &mut PauseMenu {
        self.scene_dirty = true;
        &mut self.pause_menu
    }

    pub fn hangar_home(&self) -> &HangarHome {
        &self.hangar_home
    }

    pub fn hangar_home_mut(&mut self) -> &mut HangarHome {
        self.scene_dirty = true;
        &mut self.hangar_home
    }

    pub fn world_map(&self) -> &WorldMapPlanner {
        &self.world_map
    }

    pub fn world_map_mut(&mut self) -> &mut WorldMapPlanner {
        self.scene_dirty = true;
        &mut self.world_map
    }

    pub fn controls_calibration(&self) -> &ControlsCalibration {
        &self.controls_calibration
    }

    pub fn controls_calibration_mut(&mut self) -> &mut ControlsCalibration {
        self.scene_dirty = true;
        &mut self.controls_calibration
    }

    pub fn weather_sheet(&self) -> &WeatherTimeSheet {
        &self.weather_sheet
    }

    pub fn weather_sheet_mut(&mut self) -> &mut WeatherTimeSheet {
        self.scene_dirty = true;
        &mut self.weather_sheet
    }

    pub fn graphics_sheet(&self) -> &GraphicsAudioSheet {
        &self.graphics_sheet
    }

    pub fn graphics_sheet_mut(&mut self) -> &mut GraphicsAudioSheet {
        self.scene_dirty = true;
        &mut self.graphics_sheet
    }

    pub fn preflight_sheet(&self) -> &PreflightSheet {
        &self.preflight_sheet
    }

    pub fn preflight_sheet_mut(&mut self) -> &mut PreflightSheet {
        self.scene_dirty = true;
        &mut self.preflight_sheet
    }

    pub fn first_run(&self) -> &FirstRunSheet {
        &self.first_run
    }

    pub fn first_run_mut(&mut self) -> &mut FirstRunSheet {
        self.scene_dirty = true;
        &mut self.first_run
    }

    /// Advances time-dependent UI state (such as the `2.5 s` in-flight toolbar auto-hide timer).
    pub fn tick(&mut self, dt_seconds: f32) {
        if self.screen == UiScreen::InFlight && self.in_flight.tick(dt_seconds) {
            self.scene_dirty = true;
        }
    }

    /// Returns the HiDPI / Retina display scale factor (`1.0` standard, `2.0` macOS Retina).
    pub fn scale_factor(&self) -> f64 {
        self.pause_menu.scale_factor()
    }

    /// Sets the HiDPI / Retina display scale factor so logical pixel tokens (`14 px` = `14 pt`)
    /// scale cleanly to physical device pixels across all screens.
    pub fn set_scale_factor(&mut self, scale_factor: f64) {
        self.in_flight.set_scale_factor(scale_factor);
        self.pause_menu.set_scale_factor(scale_factor);
        self.hangar_home.set_scale_factor(scale_factor);
        self.world_map.set_scale_factor(scale_factor);
        self.controls_calibration.set_scale_factor(scale_factor);
        self.scene_dirty = true;
    }

    pub fn summary(&self) -> &S {
        &self.summary
    }

    pub fn set_summary(&mut self, summary: S) {
        self.summary = summary;
        self.scene_dirty = true;
    }

    /// Forwards a `winit::event::WindowEvent` to the Pause Menu and returns any triggered
    /// `PauseAction`.
    pub fn handle_window_event(&mut self, event: &WindowEvent) -> Option<PauseAction> {
        let (changed, action) = self.pause_menu.handle_window_event(event);
        if changed {
            self.scene_dirty = true;
        }
        action
    }

    /// Routes `event` to the currently active [`UiScreen`], performing automatic screen transitions
    /// and returning any [`UiEventAction`].
    pub fn handle_screen_event(&mut self, event: &WindowEvent) -> Option<UiEventAction> {
        if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
            self.set_scale_factor(*scale_factor);
            return None;
        }
        let scale = self.scale_factor();

        match self.screen {
            UiScreen::InFlight => {
                let (changed, action) = self.in_flight.handle_window_event(event);
                if changed {
                    self.scene_dirty = true;
                }
                if let Some(act) = action {
                    match act {
                        InFlightAction::PauseSimulation => self.set_screen(UiScreen::PauseMenu),
                        InFlightAction::OpenSectionalMap => self.set_screen(UiScreen::WorldMapPlanner),
                        InFlightAction::OpenWeatherAndTime => self.set_screen(UiScreen::WeatherTime),
                        _ => {}
                    }
                    return Some(UiEventAction::InFlight(act));
                }
                None
            }
            UiScreen::PauseMenu => {
                let (changed, action) = self.pause_menu.handle_window_event(event);
                if changed {
                    self.scene_dirty = true;
                }
                if let Some(act) = action {
                    match act {
                        PauseAction::ResumeFlight | PauseAction::RestartApproach => {
                            self.set_screen(UiScreen::InFlight);
                        }
                        PauseAction::SectionalMap => self.set_screen(UiScreen::WorldMapPlanner),
                        PauseAction::WeatherAndTime => self.set_screen(UiScreen::WeatherTime),
                        PauseAction::GraphicsAndAudio => self.set_screen(UiScreen::GraphicsAudio),
                        PauseAction::ControlsAndCalibration => {
                            self.set_screen(UiScreen::ControlsCalibration);
                        }
                        PauseAction::EndFlightToHangar => self.set_screen(UiScreen::HangarHome),
                        _ => {}
                    }
                    return Some(UiEventAction::Pause(act));
                }
                None
            }
            UiScreen::HangarHome => {
                let (changed, action) = self.hangar_home.handle_window_event(event);
                if changed {
                    self.scene_dirty = true;
                }
                if let Some(act) = action {
                    match act {
                        HangarAction::FlyNow => self.set_screen(UiScreen::InFlight),
                        HangarAction::PlanFlightOnMap => self.set_screen(UiScreen::WorldMapPlanner),
                        HangarAction::WeightFuelAndPreflight => self.set_screen(UiScreen::Preflight),
                        HangarAction::ControlsAxesAndCalibration => {
                            self.set_screen(UiScreen::ControlsCalibration);
                        }
                        HangarAction::GraphicsAudioAndScenery => self.set_screen(UiScreen::GraphicsAudio),
                        _ => {}
                    }
                    return Some(UiEventAction::Hangar(act));
                }
                None
            }
            UiScreen::WorldMapPlanner => {
                let (changed, action) = self.world_map.handle_window_event(event);
                if changed {
                    self.scene_dirty = true;
                }
                if let Some(act) = action {
                    match act {
                        WorldMapAction::Back => self.set_screen(self.previous_screen),
                        WorldMapAction::SelectInitialState(st) => {
                            self.preflight_sheet.set_start_state(st);
                        }
                        WorldMapAction::LaunchFlight(_) => self.set_screen(UiScreen::InFlight),
                        _ => {}
                    }
                    return Some(UiEventAction::WorldMap(act));
                }
                None
            }
            UiScreen::ControlsCalibration => {
                let (changed, action) = self.controls_calibration.handle_window_event(event);
                if changed {
                    self.scene_dirty = true;
                }
                if let Some(act) = action {
                    if matches!(act, ControlsAction::Back) {
                        self.set_screen(self.previous_screen);
                    }
                    return Some(UiEventAction::Controls(act));
                }
                None
            }
            UiScreen::WeatherTime => {
                self.scene_dirty = true;
                if let Some(act) = self.weather_sheet.handle_event(event, scale) {
                    if matches!(act, WeatherAction::Back) {
                        self.set_screen(self.previous_screen);
                    }
                    return Some(UiEventAction::Weather(act));
                }
                None
            }
            UiScreen::GraphicsAudio => {
                self.scene_dirty = true;
                if let Some(act) = self.graphics_sheet.handle_event(event, scale) {
                    match act {
                        GraphicsAction::Back => self.set_screen(self.previous_screen),
                        GraphicsAction::ToggleMute(muted) => self.in_flight.audio_muted = muted,
                        _ => {}
                    }
                    return Some(UiEventAction::Graphics(act));
                }
                None
            }
            UiScreen::Preflight => {
                self.scene_dirty = true;
                if let Some(act) = self.preflight_sheet.handle_event(event, scale) {
                    match act {
                        PreflightAction::Back => self.set_screen(self.previous_screen),
                        PreflightAction::SelectStartState(st) => self.world_map.initial_state = st,
                    }
                    return Some(UiEventAction::Preflight(act));
                }
                None
            }
            UiScreen::FirstRun => {
                self.scene_dirty = true;
                if let Some(act) = self.first_run.handle_event(event, scale) {
                    match act {
                        FirstRunAction::EnterHangar => self.set_screen(UiScreen::HangarHome),
                        FirstRunAction::StartDefaultFlight => self.set_screen(UiScreen::InFlight),
                        FirstRunAction::OpenControls => self.set_screen(UiScreen::ControlsCalibration),
                        FirstRunAction::DismissNotice => self.hangar_home.set_quarantine_notice(None),
                    }
                    return Some(UiEventAction::FirstRun(act));
                }
                None
            }
        }
    }

    fn is_active_screen_visible(&self) -> bool {
        match self.screen {
            UiScreen::InFlight => self.in_flight.is_visible(),
            UiScreen::PauseMenu => self.pause_menu.visible,
            UiScreen::HangarHome => self.hangar_home.visible,
            UiScreen::WorldMapPlanner => self.world_map.visible,
            UiScreen::ControlsCalibration => self.controls_calibration.visible,
            UiScreen::WeatherTime | UiScreen::GraphicsAudio | UiScreen::Preflight | UiScreen::FirstRun => {
                true
            }
        }
    }

    fn ensure_size(&mut self, gpu: &Gpu, width: u32, height: u32) {
        let next = (width.max(1), height.max(1));
        if self.size != next {
            self.size = next;
            let (tex, view) = create_vello_target(&gpu.device, next.0, next.1);
            self.vello_texture = tex;
            self.vello_view = view;
            self.bind_group = create_composite_bind_group(
                &gpu.device,
                &self.bind_group_layout,
                &self.params_buffer,
                &self.vello_view,
            );
            self.scene_dirty = true;
        }
    }
}

impl<S: FlightSummary> OverlayPass for UiOverlay<S> {
    fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
    ) {
        if !self.is_active_screen_visible() || size.0 == 0 || size.1 == 0 {
            return;
        }
        self.ensure_size(gpu, size.0, size.1);

        if self.scene_dirty {
            let scale = self.scale_factor();
            match self.screen {
                UiScreen::InFlight => {
                    self.in_flight.build_scene(&mut self.scene, &mut self.fonts, self.size.0, self.size.1);
                }
                UiScreen::PauseMenu => {
                    self.pause_menu.build_scene(
                        &mut self.scene,
                        &mut self.fonts,
                        &self.summary,
                        self.size.0,
                        self.size.1,
                    );
                }
                UiScreen::HangarHome => {
                    self.hangar_home.build_scene(&mut self.scene, &mut self.fonts, self.size.0, self.size.1);
                }
                UiScreen::WorldMapPlanner => {
                    self.world_map.build_scene(&mut self.scene, &mut self.fonts, self.size.0, self.size.1);
                }
                UiScreen::ControlsCalibration => {
                    self.controls_calibration.build_scene(
                        &mut self.scene,
                        &mut self.fonts,
                        self.size.0,
                        self.size.1,
                    );
                }
                UiScreen::WeatherTime => {
                    let sheet = &mut self.weather_sheet;
                    let fonts = &mut self.fonts;
                    build_scaled_scene(&mut self.scene, scale, self.size.0, self.size.1, |s, w, h| {
                        sheet.build_scene(s, fonts, w, h);
                    });
                }
                UiScreen::GraphicsAudio => {
                    let sheet = &mut self.graphics_sheet;
                    let fonts = &mut self.fonts;
                    build_scaled_scene(&mut self.scene, scale, self.size.0, self.size.1, |s, w, h| {
                        sheet.build_scene(s, fonts, w, h);
                    });
                }
                UiScreen::Preflight => {
                    let sheet = &mut self.preflight_sheet;
                    let fonts = &mut self.fonts;
                    build_scaled_scene(&mut self.scene, scale, self.size.0, self.size.1, |s, w, h| {
                        sheet.build_scene(s, fonts, w, h);
                    });
                }
                UiScreen::FirstRun => {
                    let sheet = &mut self.first_run;
                    let fonts = &mut self.fonts;
                    build_scaled_scene(&mut self.scene, scale, self.size.0, self.size.1, |s, w, h| {
                        sheet.build_scene(s, fonts, w, h);
                    });
                }
            }

            if let Err(err) = self.vello.render_to_texture(
                &gpu.device,
                &gpu.queue,
                &self.scene,
                &self.vello_view,
                &RenderParams {
                    base_color: tokens::TRANSPARENT,
                    width: self.size.0,
                    height: self.size.1,
                    antialiasing_method: AaConfig::Area,
                },
            ) {
                log::error!("vello render_to_texture failed: {err:#}");
                return;
            }
            self.scene_dirty = false;
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vfs-ui overlay composite"),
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

/// Pure CPU UI state shared between [`UiOverlayHandle`] (driven by the window shell) and
/// [`UiOverlayPass`] (owned by [`vfs_render::Renderer`]).
struct UiOverlayState<S: FlightSummary> {
    screen: UiScreen,
    previous_screen: UiScreen,
    in_flight: InFlightHud,
    pause_menu: PauseMenu,
    hangar_home: HangarHome,
    world_map: WorldMapPlanner,
    controls_calibration: ControlsCalibration,
    weather_sheet: WeatherTimeSheet,
    graphics_sheet: GraphicsAudioSheet,
    preflight_sheet: PreflightSheet,
    first_run: FirstRunSheet,
    summary: S,
    scene_dirty: bool,
}

impl<S: FlightSummary> UiOverlayState<S> {
    fn new(width: u32, height: u32, summary: S) -> Self {
        let mut in_flight = InFlightHud::new();
        // Start with the pointer idle so the opening in-flight frame is unobstructed 3D world.
        in_flight.set_pointer_idle(true);
        in_flight.ensure_layout(width, height);
        let mut pause_menu = PauseMenu::new();
        pause_menu.ensure_layout(width, height);
        let mut hangar_home = HangarHome::new();
        hangar_home.ensure_layout(width, height);
        let mut world_map = WorldMapPlanner::new();
        world_map.ensure_layout(width, height);
        let mut controls_calibration = ControlsCalibration::new();
        controls_calibration.ensure_layout(width, height);
        let mut weather_sheet = WeatherTimeSheet::new();
        weather_sheet.ensure_layout(width, height);
        let mut graphics_sheet = GraphicsAudioSheet::new();
        graphics_sheet.ensure_layout(width, height);
        let mut preflight_sheet = PreflightSheet::new();
        preflight_sheet.ensure_layout(width, height);
        let mut first_run = FirstRunSheet::new();
        first_run.ensure_layout(width, height);
        Self {
            screen: UiScreen::InFlight,
            previous_screen: UiScreen::InFlight,
            in_flight,
            pause_menu,
            hangar_home,
            world_map,
            controls_calibration,
            weather_sheet,
            graphics_sheet,
            preflight_sheet,
            first_run,
            summary,
            scene_dirty: true,
        }
    }

    fn set_screen(&mut self, screen: UiScreen) {
        if self.screen != screen {
            let from = self.screen;
            match screen {
                UiScreen::WorldMapPlanner => self.world_map.set_back_label(back_label_for(from)),
                UiScreen::WeatherTime => {
                    let flown = self.world_map.flown().or(self.world_map.active_launch());
                    let station = flown.map_or("KJAC", |(icao, _)| icao).to_owned();
                    self.weather_sheet.set_context(
                        &station,
                        back_label_for(from),
                        from == UiScreen::InFlight,
                    );
                }
                UiScreen::GraphicsAudio => self.graphics_sheet.set_back_label(back_label_for(from)),
                UiScreen::Preflight => self.preflight_sheet.set_back_label(back_label_for(from)),
                _ => {}
            }
            self.previous_screen = from;
            self.screen = screen;
            self.scene_dirty = true;
        }
    }

    fn is_modal(&self) -> bool {
        !matches!(self.screen, UiScreen::InFlight)
    }

    fn wants_pointer(&self) -> bool {
        self.is_modal() || self.in_flight.wants_pointer()
    }

    fn is_active_screen_visible(&self) -> bool {
        match self.screen {
            UiScreen::InFlight => self.in_flight.is_visible(),
            UiScreen::PauseMenu => self.pause_menu.visible,
            UiScreen::HangarHome => self.hangar_home.visible,
            UiScreen::WorldMapPlanner => self.world_map.visible,
            UiScreen::ControlsCalibration => self.controls_calibration.visible,
            UiScreen::WeatherTime | UiScreen::GraphicsAudio | UiScreen::Preflight | UiScreen::FirstRun => {
                true
            }
        }
    }

    fn set_scale_factor(&mut self, scale_factor: f64) {
        self.in_flight.set_scale_factor(scale_factor);
        self.pause_menu.set_scale_factor(scale_factor);
        self.hangar_home.set_scale_factor(scale_factor);
        self.world_map.set_scale_factor(scale_factor);
        self.controls_calibration.set_scale_factor(scale_factor);
        self.scene_dirty = true;
    }

    fn handle_screen_event(&mut self, event: &WindowEvent) -> Option<UiEventAction> {
        if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
            self.set_scale_factor(*scale_factor);
            return None;
        }
        let scale = self.pause_menu.scale_factor();

        match self.screen {
            UiScreen::InFlight => {
                let (changed, action) = self.in_flight.handle_window_event(event);
                if changed {
                    self.scene_dirty = true;
                }
                if let Some(act) = action {
                    match act {
                        InFlightAction::PauseSimulation => self.set_screen(UiScreen::PauseMenu),
                        InFlightAction::OpenSectionalMap => self.set_screen(UiScreen::WorldMapPlanner),
                        InFlightAction::OpenWeatherAndTime => self.set_screen(UiScreen::WeatherTime),
                        _ => {}
                    }
                    return Some(UiEventAction::InFlight(act));
                }
                None
            }
            UiScreen::PauseMenu => {
                let (changed, action) = self.pause_menu.handle_window_event(event);
                if changed {
                    self.scene_dirty = true;
                }
                if let Some(act) = action {
                    match act {
                        PauseAction::ResumeFlight | PauseAction::RestartApproach => {
                            self.set_screen(UiScreen::InFlight);
                        }
                        PauseAction::SectionalMap => self.set_screen(UiScreen::WorldMapPlanner),
                        PauseAction::WeatherAndTime => self.set_screen(UiScreen::WeatherTime),
                        PauseAction::GraphicsAndAudio => self.set_screen(UiScreen::GraphicsAudio),
                        PauseAction::ControlsAndCalibration => {
                            self.set_screen(UiScreen::ControlsCalibration);
                        }
                        PauseAction::EndFlightToHangar => self.set_screen(UiScreen::HangarHome),
                        _ => {}
                    }
                    return Some(UiEventAction::Pause(act));
                }
                None
            }
            UiScreen::HangarHome => {
                let (changed, action) = self.hangar_home.handle_window_event(event);
                if changed {
                    self.scene_dirty = true;
                }
                if let Some(act) = action {
                    match act {
                        HangarAction::FlyNow => self.set_screen(UiScreen::InFlight),
                        HangarAction::PlanFlightOnMap => self.set_screen(UiScreen::WorldMapPlanner),
                        HangarAction::WeightFuelAndPreflight => self.set_screen(UiScreen::Preflight),
                        HangarAction::ControlsAxesAndCalibration => {
                            self.set_screen(UiScreen::ControlsCalibration);
                        }
                        HangarAction::GraphicsAudioAndScenery => self.set_screen(UiScreen::GraphicsAudio),
                        _ => {}
                    }
                    return Some(UiEventAction::Hangar(act));
                }
                None
            }
            UiScreen::WorldMapPlanner => {
                let (changed, action) = self.world_map.handle_window_event(event);
                if changed {
                    self.scene_dirty = true;
                }
                if let Some(act) = action {
                    match act {
                        WorldMapAction::Back => self.set_screen(self.previous_screen),
                        WorldMapAction::SelectInitialState(st) => {
                            self.preflight_sheet.set_start_state(st);
                        }
                        WorldMapAction::LaunchFlight(_) => self.set_screen(UiScreen::InFlight),
                        _ => {}
                    }
                    return Some(UiEventAction::WorldMap(act));
                }
                None
            }
            UiScreen::ControlsCalibration => {
                let (changed, action) = self.controls_calibration.handle_window_event(event);
                if changed {
                    self.scene_dirty = true;
                }
                if let Some(act) = action {
                    if matches!(act, ControlsAction::Back) {
                        self.set_screen(self.previous_screen);
                    }
                    return Some(UiEventAction::Controls(act));
                }
                None
            }
            UiScreen::WeatherTime => {
                self.scene_dirty = true;
                if let Some(act) = self.weather_sheet.handle_event(event, scale) {
                    if matches!(act, WeatherAction::Back) {
                        self.set_screen(self.previous_screen);
                    }
                    return Some(UiEventAction::Weather(act));
                }
                None
            }
            UiScreen::GraphicsAudio => {
                self.scene_dirty = true;
                if let Some(act) = self.graphics_sheet.handle_event(event, scale) {
                    match act {
                        GraphicsAction::Back => self.set_screen(self.previous_screen),
                        GraphicsAction::ToggleMute(muted) => self.in_flight.audio_muted = muted,
                        _ => {}
                    }
                    return Some(UiEventAction::Graphics(act));
                }
                None
            }
            UiScreen::Preflight => {
                self.scene_dirty = true;
                if let Some(act) = self.preflight_sheet.handle_event(event, scale) {
                    match act {
                        PreflightAction::Back => self.set_screen(self.previous_screen),
                        PreflightAction::SelectStartState(st) => self.world_map.initial_state = st,
                    }
                    return Some(UiEventAction::Preflight(act));
                }
                None
            }
            UiScreen::FirstRun => {
                self.scene_dirty = true;
                if let Some(act) = self.first_run.handle_event(event, scale) {
                    match act {
                        FirstRunAction::EnterHangar => self.set_screen(UiScreen::HangarHome),
                        FirstRunAction::StartDefaultFlight => self.set_screen(UiScreen::InFlight),
                        FirstRunAction::OpenControls => self.set_screen(UiScreen::ControlsCalibration),
                        FirstRunAction::DismissNotice => self.hangar_home.set_quarantine_notice(None),
                    }
                    return Some(UiEventAction::FirstRun(act));
                }
                None
            }
        }
    }

    fn build_scene(&mut self, scene: &mut Scene, fonts: &mut UiFonts, phys_width: u32, phys_height: u32) {
        let scale = self.pause_menu.scale_factor();
        match self.screen {
            UiScreen::InFlight => {
                self.in_flight.build_scene(scene, fonts, phys_width, phys_height);
            }
            UiScreen::PauseMenu => {
                self.pause_menu.build_scene(scene, fonts, &self.summary, phys_width, phys_height);
            }
            UiScreen::HangarHome => {
                self.hangar_home.build_scene(scene, fonts, phys_width, phys_height);
            }
            UiScreen::WorldMapPlanner => {
                self.world_map.build_scene(scene, fonts, phys_width, phys_height);
            }
            UiScreen::ControlsCalibration => {
                self.controls_calibration.build_scene(scene, fonts, phys_width, phys_height);
            }
            UiScreen::WeatherTime => {
                let sheet = &mut self.weather_sheet;
                build_scaled_scene(scene, scale, phys_width, phys_height, |s, w, h| {
                    sheet.build_scene(s, fonts, w, h);
                });
            }
            UiScreen::GraphicsAudio => {
                let sheet = &mut self.graphics_sheet;
                build_scaled_scene(scene, scale, phys_width, phys_height, |s, w, h| {
                    sheet.build_scene(s, fonts, w, h);
                });
            }
            UiScreen::Preflight => {
                let sheet = &mut self.preflight_sheet;
                build_scaled_scene(scene, scale, phys_width, phys_height, |s, w, h| {
                    sheet.build_scene(s, fonts, w, h);
                });
            }
            UiScreen::FirstRun => {
                let sheet = &mut self.first_run;
                build_scaled_scene(scene, scale, phys_width, phys_height, |s, w, h| {
                    sheet.build_scene(s, fonts, w, h);
                });
            }
        }
        self.scene_dirty = false;
    }
}

/// Interactive handle to [`UiOverlayPass`], allowing `vfs-app`'s window shell to route events,
/// advance timers, and push live telemetry after transferring the pass to [`vfs_render::Renderer`].
pub struct UiOverlayHandle<S: FlightSummary = SampleFlightSummary>(Arc<Mutex<UiOverlayState<S>>>);

impl<S: FlightSummary> Clone for UiOverlayHandle<S> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<S: FlightSummary> UiOverlayHandle<S> {
    /// Creates a detached CPU-only handle (for headless unit tests without a GPU).
    pub fn detached(width: u32, height: u32, summary: S) -> Self {
        Self(Arc::new(Mutex::new(UiOverlayState::new(width.max(1), height.max(1), summary))))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, UiOverlayState<S>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn screen(&self) -> UiScreen {
        self.lock().screen
    }

    pub fn set_screen(&self, screen: UiScreen) {
        self.lock().set_screen(screen);
    }

    /// True on full-window modal screens (everything except [`UiScreen::InFlight`]).
    pub fn is_modal(&self) -> bool {
        self.lock().is_modal()
    }

    /// True when the product UI owns the pointer (either modal, or over the visible in-flight
    /// toolbar / open kneeboard).
    pub fn wants_pointer(&self) -> bool {
        self.lock().wants_pointer()
    }

    /// Whether keys go to what's typed over the flight, and not to the flight.
    pub fn is_typing(&self) -> bool {
        let state = self.lock();
        !state.is_modal() && state.in_flight.is_typing()
    }

    pub fn handle_screen_event(&self, event: &WindowEvent) -> Option<UiEventAction> {
        self.lock().handle_screen_event(event)
    }

    pub fn tick(&self, dt_seconds: f32) {
        let mut state = self.lock();
        if state.screen == UiScreen::InFlight && state.in_flight.tick(dt_seconds) {
            state.scene_dirty = true;
        }
    }

    pub fn set_scale_factor(&self, scale_factor: f64) {
        self.lock().set_scale_factor(scale_factor);
    }

    pub fn set_summary(&self, summary: S) {
        let mut state = self.lock();
        state.summary = summary;
        if state.screen == UiScreen::PauseMenu {
            state.scene_dirty = true;
        }
    }

    pub fn set_muted(&self, muted: bool) {
        let mut state = self.lock();
        let mut dirty = false;
        if state.in_flight.audio_muted != muted {
            state.in_flight.audio_muted = muted;
            dirty = true;
        }
        if state.graphics_sheet.state().audio_muted != muted {
            let mut gs = state.graphics_sheet.state().clone();
            gs.audio_muted = muted;
            state.graphics_sheet.set_state(gs);
            dirty = true;
        }
        if dirty && matches!(state.screen, UiScreen::InFlight | UiScreen::GraphicsAudio) {
            state.scene_dirty = true;
        }
    }

    pub fn set_camera(&self, camera: CameraMode) {
        let mut state = self.lock();
        if state.in_flight.active_camera != camera {
            state.in_flight.active_camera = camera;
            if state.screen == UiScreen::InFlight {
                state.scene_dirty = true;
            }
        }
    }

    pub fn set_weather_summary(&self, summary: String) {
        let mut state = self.lock();
        if state.in_flight.weather_summary != summary {
            state.in_flight.weather_summary = summary;
            if state.screen == UiScreen::InFlight {
                state.scene_dirty = true;
            }
        }
    }

    pub fn set_hangar_release(&self, airport_code: &str, route_title: &str, meta: &str, aircraft_name: &str) {
        let mut state = self.lock();
        let h = &mut state.hangar_home;
        let changed = h.release_airport_code != airport_code
            || h.release_route_title != route_title
            || h.release_meta != meta
            || h.aircraft_name != aircraft_name;
        if changed {
            h.release_airport_code = airport_code.to_owned();
            h.release_route_title = route_title.to_owned();
            h.release_meta = meta.to_owned();
            h.aircraft_name = aircraft_name.to_owned();
            if state.screen == UiScreen::HangarHome {
                state.scene_dirty = true;
            }
        }
    }

    pub fn set_quarantine_notice(&self, notice: Option<String>) {
        let mut state = self.lock();
        state.hangar_home.set_quarantine_notice(notice.clone());
        state.first_run.set_quarantine_notice(notice);
        if matches!(state.screen, UiScreen::HangarHome | UiScreen::FirstRun) {
            state.scene_dirty = true;
        }
    }

    /// Sets or clears an optional non-blocking in-flight pavement notice (zero coupling to
    /// `vfs-app::pavement`).
    pub fn set_pavement_notice(&self, notice: Option<String>) {
        let mut state = self.lock();
        if state.in_flight.set_pavement_notice(notice) && state.screen == UiScreen::InFlight {
            state.scene_dirty = true;
        }
    }

    /// Sets or clears the in-flight notice of what isn't loaded, or of why the flight waits
    /// (docs/design/m8-missing-data-notice.md); `stays` for the second. The same one again redraws
    /// nothing.
    pub fn set_data_notice(&self, notice: Option<String>, stays: bool) {
        let mut state = self.lock();
        if state.in_flight.set_data_notice(notice, stays) && state.screen == UiScreen::InFlight {
            state.scene_dirty = true;
        }
    }

    /// Tells `WorldMapPlanner` the flight's `(icao, runway)`, every frame. A new one is chosen there;
    /// the same one leaves the airport chosen on the map alone.
    pub fn set_world_map_launch(&self, icao: &str, runway: &str) {
        let mut state = self.lock();
        if state.world_map.set_flown(icao, runway) && state.screen == UiScreen::WorldMapPlanner {
            state.scene_dirty = true;
        }
    }

    /// Gives the world map every airport there is to find.
    pub fn set_world_map_source(&self, source: Arc<dyn AirportSource>) {
        let mut state = self.lock();
        state.world_map.set_airport_source(source);
        if state.screen == UiScreen::WorldMapPlanner {
            state.scene_dirty = true;
        }
    }

    pub fn set_world_map_airports(&self, airports: Vec<AirportChoice>) {
        let mut state = self.lock();
        state.world_map.set_airports(airports);
        if state.screen == UiScreen::WorldMapPlanner {
            state.scene_dirty = true;
        }
    }

    pub fn selected_world_map_launch(&self) -> Option<(String, String, InitialAircraftState)> {
        let state = self.lock();
        state.world_map.selected_launch().map(|(i, r, s)| (i.to_owned(), r.to_owned(), s))
    }

    pub fn set_weather_sheet_state(
        &self,
        live_metar: bool,
        draft: WeatherDraft,
        time_minutes: u16,
        season: SeasonChoice,
    ) {
        let mut state = self.lock();
        state.weather_sheet.set_state(live_metar, draft, time_minutes, season);
        if state.screen == UiScreen::WeatherTime {
            state.scene_dirty = true;
        }
    }

    pub fn set_weather_metar_status(
        &self,
        raw: Option<String>,
        observed_utc: Option<String>,
        error: Option<String>,
    ) {
        let mut state = self.lock();
        state.weather_sheet.set_metar_status(raw, observed_utc, error);
        if state.screen == UiScreen::WeatherTime {
            state.scene_dirty = true;
        }
    }

    pub fn set_graphics_state(&self, graphics: GraphicsState) {
        let mut state = self.lock();
        state.in_flight.audio_muted = graphics.audio_muted;
        state.graphics_sheet.set_state(graphics);
        if matches!(state.screen, UiScreen::GraphicsAudio | UiScreen::InFlight) {
            state.scene_dirty = true;
        }
    }

    pub fn set_preflight_specs(&self, specs: AircraftHandbookSpecs) {
        let mut state = self.lock();
        state.preflight_sheet.set_specs(specs);
        if state.screen == UiScreen::Preflight {
            state.scene_dirty = true;
        }
    }

    pub fn set_preflight_start_state(&self, start_state: InitialAircraftState) {
        let mut state = self.lock();
        state.preflight_sheet.set_start_state(start_state);
        state.world_map.initial_state = start_state;
        if matches!(state.screen, UiScreen::Preflight | UiScreen::WorldMapPlanner) {
            state.scene_dirty = true;
        }
    }

    pub fn set_first_run_info(
        &self,
        cache_path: impl Into<String>,
        detected_device: Option<String>,
        attribution_lines: Vec<String>,
    ) {
        let mut state = self.lock();
        state.first_run.set_cache_path(cache_path);
        state.first_run.set_detected_device(detected_device);
        state.first_run.set_attribution_lines(attribution_lines);
        if state.screen == UiScreen::FirstRun {
            state.scene_dirty = true;
        }
    }

    pub fn with_in_flight_mut<R>(&self, f: impl FnOnce(&mut InFlightHud) -> R) -> R {
        let mut state = self.lock();
        let out = f(&mut state.in_flight);
        state.scene_dirty = true;
        out
    }

    pub fn with_controls_mut<R>(&self, f: impl FnOnce(&mut ControlsCalibration) -> R) -> R {
        let mut state = self.lock();
        let out = f(&mut state.controls_calibration);
        if state.screen == UiScreen::ControlsCalibration {
            state.scene_dirty = true;
        }
        out
    }

    pub fn with_weather_mut<R>(&self, f: impl FnOnce(&mut WeatherTimeSheet) -> R) -> R {
        let mut state = self.lock();
        let out = f(&mut state.weather_sheet);
        if state.screen == UiScreen::WeatherTime {
            state.scene_dirty = true;
        }
        out
    }

    pub fn with_graphics_mut<R>(&self, f: impl FnOnce(&mut GraphicsAudioSheet) -> R) -> R {
        let mut state = self.lock();
        let out = f(&mut state.graphics_sheet);
        if state.screen == UiScreen::GraphicsAudio {
            state.scene_dirty = true;
        }
        out
    }

    pub fn with_world_map_mut<R>(&self, f: impl FnOnce(&mut WorldMapPlanner) -> R) -> R {
        let mut state = self.lock();
        let out = f(&mut state.world_map);
        if state.screen == UiScreen::WorldMapPlanner {
            state.scene_dirty = true;
        }
        out
    }

    pub fn world_map_back_label(&self) -> &'static str {
        self.lock().world_map.back_label()
    }
}

/// [`OverlayPass`] half of the [`UiOverlayHandle`] / [`UiOverlayPass`] pair (mirroring
/// [`crate::Tooltip`] / [`crate::TooltipHandle`]).
pub struct UiOverlayPass<S: FlightSummary = SampleFlightSummary> {
    handle: UiOverlayHandle<S>,
    vello: VelloRenderer,
    scene: Scene,
    fonts: UiFonts,
    size: (u32, u32),
    vello_texture: wgpu::Texture,
    vello_view: wgpu::TextureView,
    params_buffer: wgpu::Buffer,
    bind_group_layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

impl<S: FlightSummary> UiOverlayPass<S> {
    /// Creates an interactive `(UiOverlayPass<S>, UiOverlayHandle<S>)` pair starting on
    /// [`UiScreen::InFlight`] with the toolbar hidden until the pointer moves.
    pub fn new(
        gpu: &Gpu,
        output_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        summary: S,
    ) -> Result<(Self, UiOverlayHandle<S>)> {
        let width = width.max(1);
        let height = height.max(1);
        let vello = VelloRenderer::new(
            &gpu.device,
            RendererOptions {
                use_cpu: false,
                antialiasing_support: AaSupport::area_only(),
                ..Default::default()
            },
        )
        .context("failed to initialize vello 0.11 renderer")?;
        let (vello_texture, vello_view) = create_vello_target(&gpu.device, width, height);
        let (params_buffer, bind_group_layout, pipeline) = composite_pipeline(gpu, output_format);
        let bind_group =
            create_composite_bind_group(&gpu.device, &bind_group_layout, &params_buffer, &vello_view);
        let handle = UiOverlayHandle::detached(width, height, summary);
        Ok((
            Self {
                handle: handle.clone(),
                vello,
                scene: Scene::new(),
                fonts: UiFonts::new(),
                size: (width, height),
                vello_texture,
                vello_view,
                params_buffer,
                bind_group_layout,
                bind_group,
                pipeline,
            },
            handle,
        ))
    }

    fn ensure_size(&mut self, gpu: &Gpu, width: u32, height: u32) -> bool {
        let next = (width.max(1), height.max(1));
        if self.size != next {
            self.size = next;
            let (tex, view) = create_vello_target(&gpu.device, next.0, next.1);
            self.vello_texture = tex;
            self.vello_view = view;
            self.bind_group = create_composite_bind_group(
                &gpu.device,
                &self.bind_group_layout,
                &self.params_buffer,
                &self.vello_view,
            );
            return true;
        }
        false
    }
}

impl<S: FlightSummary + Send + 'static> OverlayPass for UiOverlayPass<S> {
    fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
    ) {
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        let resized = self.ensure_size(gpu, size.0, size.1);
        let needs_render = {
            let mut state = self.handle.lock();
            if !state.is_active_screen_visible() {
                return;
            }
            if resized || state.scene_dirty {
                state.build_scene(&mut self.scene, &mut self.fonts, self.size.0, self.size.1);
                true
            } else {
                false
            }
        };

        if needs_render
            && let Err(err) = self.vello.render_to_texture(
                &gpu.device,
                &gpu.queue,
                &self.scene,
                &self.vello_view,
                &RenderParams {
                    base_color: tokens::TRANSPARENT,
                    width: self.size.0,
                    height: self.size.1,
                    antialiasing_method: AaConfig::Area,
                },
            )
        {
            log::error!("vello render_to_texture failed: {err:#}");
            return;
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vfs-ui overlay composite"),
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

/// The uniform, bind group layout and pipeline that composite a vello storage texture over
/// `output_format`, converting to linear first when the target is sRGB.
pub(crate) fn composite_pipeline(
    gpu: &Gpu,
    output_format: wgpu::TextureFormat,
) -> (wgpu::Buffer, wgpu::BindGroupLayout, wgpu::RenderPipeline) {
    let target_is_srgb: u32 = u32::from(output_format.is_srgb());
    let params_data: [u32; 4] = [target_is_srgb, 0, 0, 0];
    let params_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("vfs-ui composite params"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&params_buffer, 0, bytemuck::cast_slice(&params_data));

    let bind_group_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("vfs-ui composite layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    });

    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vfs-ui composite shader"),
        source: wgpu::ShaderSource::Wgsl(COMPOSITE_WGSL.into()),
    });
    let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("vfs-ui composite pipeline layout"),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });
    let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vfs-ui composite pipeline"),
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
            targets: &[Some(wgpu::ColorTargetState {
                format: output_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    (params_buffer, bind_group_layout, pipeline)
}

pub(crate) fn create_vello_target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("vfs-ui vello storage target"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

pub(crate) fn create_composite_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    params_buffer: &wgpu::Buffer,
    vello_view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("vfs-ui composite bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: params_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(vello_view) },
        ],
    })
}

/// Renders an offscreen `width x height` frame at KJAC (Jackson Hole, looking south down Rwy 19)
/// with the `UiOverlay` Pause Menu composited over the sky and reference ground, and writes a PNG.
pub fn capture_pause_menu_png(
    path: &Path,
    width: u32,
    height: u32,
    summary: impl FlightSummary + 'static,
) -> Result<Vec<u8>> {
    capture_ui_screen_png(path, width, height, 1.0, UiScreen::PauseMenu, summary)
}

/// Renders an offscreen `width x height` frame at KJAC with `scale_factor` and `screen` composited
/// over the sky and reference ground, and writes a PNG to `path`.
pub fn capture_ui_screen_png(
    path: &Path,
    width: u32,
    height: u32,
    scale_factor: f64,
    screen: UiScreen,
    summary: impl FlightSummary + 'static,
) -> Result<Vec<u8>> {
    let mut capture = Capture::new(width, height)?;
    capture.add_reference_ground();
    let mut overlay = UiOverlay::with_summary(capture.gpu(), CAPTURE_FORMAT, width, height, summary)?;
    overlay.set_scale_factor(scale_factor);
    overlay.set_screen(screen);
    if screen == UiScreen::InFlight {
        overlay.in_flight_mut().kneeboard_open = true;
    }
    capture.renderer_mut().add_overlay(Box::new(overlay));

    // Jackson Hole (KJAC) approach at 7,340 ft MSL (2,237.2 m), looking south (194 deg) with afternoon sun
    let (lat, lon) = (43.6533 * DEG, -110.7300 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(|axis| DVec3::from(axis).as_vec3());
    let direction = |azimuth_deg: f32, elevation_deg: f32| {
        let az = azimuth_deg.to_radians();
        let el = elevation_deg.to_radians();
        (east * az.sin() + north * az.cos()) * el.cos() - down * el.sin()
    };
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 2_237.2)),
        forward: direction(194.0, -3.0),
        up: -down,
        fov_y: 55_f32.to_radians(),
        sun: direction(225.0, 26.0),
        exposure: vfs_render::Exposure::Manual(10.0),
        dt: 1.0 / 60.0,
    };

    let pixels = capture.frame(&inputs)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::File::create(path).with_context(|| format!("failed to create {}", path.display()))?;
    let mut png_encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    png_encoder.set_color(png::ColorType::Rgba);
    png_encoder.set_depth(png::BitDepth::Eight);
    png_encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    png_encoder.write_header()?.write_image_data(&pixels).context("failed to write PNG image data")?;
    Ok(pixels)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn pause_menu_scene_encodes_without_a_gpu_across_resolutions() {
        let mut fonts = UiFonts::new();
        let mut menu = PauseMenu::new();
        let mut scene = Scene::new();
        let summary = SampleFlightSummary::default();
        for (width, height, scale) in
            [(1920, 1080, 1.0), (1280, 720, 1.0), (1024, 768, 1.0), (2560, 1440, 2.0), (3440, 1440, 1.0)]
        {
            menu.set_scale_factor(scale);
            menu.build_scene(&mut scene, &mut fonts, &summary, width, height);
            assert!(!scene.encoding().is_empty(), "empty pause menu at {width}x{height}/{scale}");
            assert!(scene.encoding().n_paths > 7, "pause menu controls were not encoded");
            assert!(!scene.encoding().resources.glyph_runs.is_empty(), "pause menu text missing");
        }
        menu.visible = false;
        menu.build_scene(&mut scene, &mut fonts, &summary, 1920, 1080);
        assert!(scene.encoding().is_empty(), "hidden pause menu must leave the world unobstructed");
    }

    /// A window's state in flight, its pointer still for long enough to hide the toolbar.
    fn steady_flight() -> UiOverlayHandle<SampleFlightSummary> {
        let handle = UiOverlayHandle::detached(1920, 1080, SampleFlightSummary::default());
        handle.tick(crate::in_flight::POINTER_AUTO_HIDE_SECONDS + 1.0);
        assert!(!handle.lock().is_active_screen_visible());
        handle
    }

    /// m8-missing-data-notice.md, MN9: what a window draws, its pointer still.
    #[test]
    fn mn9_a_notice_is_seen_and_then_goes() {
        let texts = |handle: &UiOverlayHandle<SampleFlightSummary>| {
            let (mut scene, mut fonts) = (Scene::new(), UiFonts::new());
            let mut state = handle.lock();
            let drawn = state.is_active_screen_visible();
            state.build_scene(&mut scene, &mut fonts, 1920, 1080);
            assert_eq!(drawn, !scene.encoding().is_empty());
            if drawn { scene.encoding().n_paths } else { 0 }
        };
        // A changed text starts its time again; the same one doesn't.
        type Set = fn(&UiOverlayHandle<SampleFlightSummary>, &str);
        let sets: [Set; 2] = [
            |handle, text| handle.set_pavement_notice(Some(text.to_owned())),
            |handle, text| handle.set_data_notice(Some(text.to_owned()), false),
        ];
        for set in sets {
            let handle = steady_flight();
            set(&handle, "one");
            handle.tick(19.9);
            set(&handle, "one");
            assert!(texts(&handle) > 0, "at 19.9 s");
            handle.tick(0.2);
            assert!(handle.lock().scene_dirty, "drawn without it");
            assert_eq!(texts(&handle), 0, "at 20.1 s");
            set(&handle, "two");
            handle.tick(19.9);
            assert!(texts(&handle) > 0, "a changed one, at 19.9 s");
            handle.tick(0.2);
            assert_eq!(texts(&handle), 0, "a changed one, at 20.1 s");
            // With the toolbar it's back.
            let toolbar = |notice: bool| {
                let handle = steady_flight();
                if notice {
                    set(&handle, "one");
                    handle.tick(30.0);
                }
                handle.lock().in_flight.set_pointer_idle(false);
                texts(&handle)
            };
            assert!(toolbar(true) > toolbar(false) && toolbar(false) > 0);
        }
        let handle = steady_flight();
        handle.set_data_notice(Some("Paused".to_owned()), true);
        handle.tick(600.0);
        assert!(texts(&handle) > 0, "a flight that waits, at 600 s");
        handle.set_data_notice(None, false);
        assert_eq!(texts(&handle), 0, "flying again");
    }

    /// m8-missing-data-notice.md, MN3: the notice is the in-flight screen's alone.
    #[test]
    fn mn3_other_screens_draw_as_they_did() {
        let drawn = |notice: Option<&str>, screen| {
            let handle = steady_flight();
            handle.set_screen(screen);
            handle.set_data_notice(notice.map(str::to_owned), true);
            let (mut scene, mut fonts) = (Scene::new(), UiFonts::new());
            handle.lock().build_scene(&mut scene, &mut fonts, 1920, 1080);
            let e = scene.encoding();
            (e.path_data.clone(), e.draw_data.clone(), e.n_paths, e.resources.glyphs.len())
        };
        for screen in
            [UiScreen::PauseMenu, UiScreen::HangarHome, UiScreen::WorldMapPlanner, UiScreen::FirstRun]
        {
            assert_eq!(drawn(Some("Paused"), screen), drawn(None, screen), "{screen:?}");
        }
        assert_ne!(drawn(Some("Paused"), UiScreen::InFlight), drawn(None, UiScreen::InFlight));
    }

    /// m8-missing-data-notice.md, MN6: 1,000 frames with the same notices draw the screen once.
    #[test]
    fn mn6_the_same_notice_is_drawn_once() {
        let handle = steady_flight();
        let (mut scene, mut fonts, mut drawn) = (Scene::new(), UiFonts::new(), 0);
        handle.lock().build_scene(&mut scene, &mut fonts, 1920, 1080);
        for _ in 0..1000 {
            handle.set_pavement_notice(Some("No taxiways".to_owned()));
            handle.set_data_notice(Some("Paused".to_owned()), true);
            handle.tick(1.0 / 60.0);
            let mut state = handle.lock();
            if state.scene_dirty {
                state.build_scene(&mut scene, &mut fonts, 1920, 1080);
                drawn += 1;
            }
        }
        assert_eq!(drawn, 1);
    }

    #[test]
    fn all_product_screens_encode_without_a_gpu() {
        let mut fonts = UiFonts::new();
        let mut scene = Scene::new();

        // 1. In-Flight toolbar + POH Kneeboard
        let mut in_flight = InFlightHud::new();
        in_flight.kneeboard_open = true;
        in_flight.build_scene(&mut scene, &mut fonts, 1920, 1080);
        assert!(!scene.encoding().is_empty(), "empty in-flight scene");
        assert!(scene.encoding().n_paths > 6, "in-flight toolbar/kneeboard paths missing");
        assert!(!scene.encoding().resources.glyph_runs.is_empty(), "in-flight text missing");
        in_flight.kneeboard_open = false;
        in_flight.set_pointer_idle(true);
        in_flight.build_scene(&mut scene, &mut fonts, 1920, 1080);
        assert!(scene.encoding().is_empty(), "idle in-flight screen must clear scene");

        // 2. World-Map Flight Planner
        let mut world_map = WorldMapPlanner::new();
        world_map.build_scene(&mut scene, &mut fonts, 1920, 1080);
        assert!(!scene.encoding().is_empty(), "empty world-map planner scene");
        assert!(scene.encoding().n_paths > 12, "world-map planner chart/sheet paths missing");
        assert!(!scene.encoding().resources.glyph_runs.is_empty(), "world-map planner text missing");

        // 3. Hangar & Home
        let mut hangar = HangarHome::new();
        hangar.build_scene(&mut scene, &mut fonts, 1920, 1080);
        assert!(!scene.encoding().is_empty(), "empty hangar-home scene");
        assert!(scene.encoding().n_paths > 10, "hangar-home dispatch card paths missing");
        assert!(!scene.encoding().resources.glyph_runs.is_empty(), "hangar-home text missing");

        // 4. Controls & Calibration
        let mut controls = ControlsCalibration::new();
        controls.build_scene(&mut scene, &mut fonts, 1920, 1080);
        assert!(!scene.encoding().is_empty(), "empty controls-calibration scene");
        assert!(scene.encoding().n_paths > 10, "controls-calibration curve/binding paths missing");
        assert!(!scene.encoding().resources.glyph_runs.is_empty(), "controls-calibration text missing");

        // 5. Weather & Time sheet
        let mut weather = WeatherTimeSheet::new();
        weather.build_scene(&mut scene, &mut fonts, 1280, 720);
        assert!(!scene.encoding().is_empty(), "empty weather-time scene");
        assert!(scene.encoding().n_paths > 10, "weather-time controls missing");
        assert!(!scene.encoding().resources.glyph_runs.is_empty(), "weather-time text missing");

        // 6. Graphics, Audio & Cache sheet
        let mut graphics = GraphicsAudioSheet::new();
        graphics.build_scene(&mut scene, &mut fonts, 1280, 720);
        assert!(!scene.encoding().is_empty(), "empty graphics-audio scene");
        assert!(scene.encoding().n_paths > 8, "graphics-audio controls missing");
        assert!(!scene.encoding().resources.glyph_runs.is_empty(), "graphics-audio text missing");

        // 7. Preflight handbook sheet
        let mut preflight = PreflightSheet::new();
        preflight.build_scene(&mut scene, &mut fonts, 1280, 720);
        assert!(!scene.encoding().is_empty(), "empty preflight scene");
        assert!(scene.encoding().n_paths > 6, "preflight controls missing");
        assert!(!scene.encoding().resources.glyph_runs.is_empty(), "preflight text missing");

        // 8. First-Run welcome sheet
        let mut first_run = FirstRunSheet::new();
        first_run.build_scene(&mut scene, &mut fonts, 1280, 720);
        assert!(!scene.encoding().is_empty(), "empty first-run scene");
        assert!(scene.encoding().n_paths > 4, "first-run controls missing");
        assert!(!scene.encoding().resources.glyph_runs.is_empty(), "first-run text missing");
    }

    fn hardware_capture_available() -> Result<bool> {
        // A machine without a Vulkan, Metal or DX12 adapter skips the capture; the CPU tests
        // still run. Any other setup failure fails.
        let Some(capture) = Capture::for_test(16, 16) else {
            return Ok(false);
        };
        if !capture.gpu().runs_capture_checks() {
            eprintln!(
                "Skipping only Vello GPU capture on {}: software DX12/Vello compute can terminate \
                 the process with STATUS_ACCESS_VIOLATION; CPU scene, layout, fonts \
                 and input tests still run. See docs/rendering.md#checks.",
                capture.adapter(),
            );
            return Ok(false);
        }
        Ok(true)
    }

    #[test]
    fn offscreen_capture_renders_pause_menu_overlay() -> Result<()> {
        if !hardware_capture_available()? {
            return Ok(());
        }
        let out_dir =
            std::env::var("VFS_ASSETS_OUT").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let png_path = out_dir.join("ui-captures").join("02-pause-menu-live.png");
        let (width, height) = (1920_u32, 1080_u32);
        let pixels = capture_pause_menu_png(&png_path, width, height, SampleFlightSummary::default())?;
        assert!(png_path.is_file(), "expected PNG at {}", png_path.display());

        let sample_rgb = |x: u32, y: u32| -> [u8; 3] {
            let idx = ((y * width + x) * 4) as usize;
            [pixels[idx], pixels[idx + 1], pixels[idx + 2]]
        };

        // 1. Top-left margin inside the paper sheet (`x=16, y=16`) matches `tokens::PAPER_0`
        let paper_want = tokens::PAPER_0.to_rgba8().to_u8_array();
        let paper_got = sample_rgb(16, 16);
        for c in 0..3 {
            assert!(
                paper_got[c].abs_diff(paper_want[c]) <= 2,
                "paper pixel channel {c}: got {:?}, want {:?}",
                paper_got,
                &paper_want[..3]
            );
        }

        // 2. Primary "Resume flight" button right-center background matches `tokens::SIGN_YELLOW`
        let layout = crate::pause_menu::PauseMenuLayout::compute(width, height);
        let btn0 = layout.button_rects[0];
        let yellow_want = tokens::SIGN_YELLOW.to_rgba8().to_u8_array();
        let yellow_got = sample_rgb((btn0.x1 as u32) - 80, ((btn0.y0 + btn0.y1) * 0.5) as u32);
        for c in 0..3 {
            assert!(
                yellow_got[c].abs_diff(yellow_want[c]) <= 2,
                "sign-yellow button pixel channel {c}: got {:?}, want {:?}",
                yellow_got,
                &yellow_want[..3]
            );
        }

        // 3. Bottom-right airport briefing strip background matches `tokens::SLATE_0`
        let strip = layout.airport_strip_rect;
        let slate_want = tokens::SLATE_0.to_rgba8().to_u8_array();
        let slate_got = sample_rgb((strip.x0 as u32) + 8, (strip.y1 as u32) - 6);
        for c in 0..3 {
            assert!(
                slate_got[c].abs_diff(slate_want[c]) <= 2,
                "slate airport strip pixel channel {c}: got {:?}, want {:?}",
                slate_got,
                &slate_want[..3]
            );
        }

        // 4. Also capture 1280x720, 1024x768, 2560x1440 (2x Retina), and 3440x1440 ultrawide
        let png_720 = out_dir.join("ui-captures").join("02-pause-menu-1280x720.png");
        capture_pause_menu_png(&png_720, 1280, 720, SampleFlightSummary::default())?;
        assert!(png_720.is_file());

        let png_768 = out_dir.join("ui-captures").join("02-pause-menu-1024x768.png");
        capture_pause_menu_png(&png_768, 1024, 768, SampleFlightSummary::default())?;
        assert!(png_768.is_file());

        let png_retina = out_dir.join("ui-captures").join("02-pause-menu-2560x1440-2x.png");
        capture_ui_screen_png(
            &png_retina,
            2560,
            1440,
            2.0,
            UiScreen::PauseMenu,
            SampleFlightSummary::default(),
        )?;
        assert!(png_retina.is_file());

        let png_uw = out_dir.join("ui-captures").join("02-pause-menu-3440x1440.png");
        capture_pause_menu_png(&png_uw, 3440, 1440, SampleFlightSummary::default())?;
        assert!(png_uw.is_file());

        Ok(())
    }

    #[test]
    fn offscreen_capture_renders_in_flight_hangar_world_map_and_controls() -> Result<()> {
        if !hardware_capture_available()? {
            return Ok(());
        }
        let out_dir =
            std::env::var("VFS_ASSETS_OUT").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let ui_dir = out_dir.join("ui-captures");

        // 1. In-Flight toolbar + POH Kneeboard (`01-in-flight-live.png`)
        let in_flight_png = ui_dir.join("01-in-flight-live.png");
        let px_in_flight = capture_ui_screen_png(
            &in_flight_png,
            1920,
            1080,
            1.0,
            UiScreen::InFlight,
            SampleFlightSummary::default(),
        )?;
        assert!(in_flight_png.is_file());
        let if_layout = crate::in_flight::InFlightLayout::compute(1920, 1080);
        let kb = if_layout.kneeboard_rect;
        let kb_idx = (((kb.y0 as u32 + 60) * 1920 + (kb.x1 as u32 - 8)) * 4) as usize;
        let paper_want = tokens::PAPER_0.to_rgba8().to_u8_array();
        for c in 0..3 {
            assert!(
                px_in_flight[kb_idx + c].abs_diff(paper_want[c]) <= 2,
                "kneeboard paper pixel channel {c} mismatch"
            );
        }

        // 2. World-Map Flight Planner (`03-world-map-planner-live.png`)
        let map_png = ui_dir.join("03-world-map-planner-live.png");
        let px_map = capture_ui_screen_png(
            &map_png,
            1920,
            1080,
            1.0,
            UiScreen::WorldMapPlanner,
            SampleFlightSummary::default(),
        )?;
        assert!(map_png.is_file());
        // Left sheet margin `(12, 12)` is `PAPER_0`, and valley floor `(600, 120)` is `TERRAIN_0`
        let map_sheet_idx = ((12 * 1920 + 12) * 4) as usize;
        let terrain_want = tokens::TERRAIN_0.to_rgba8().to_u8_array();
        let map_valley_idx = ((120 * 1920 + 600) * 4) as usize;
        for c in 0..3 {
            assert!(px_map[map_sheet_idx + c].abs_diff(paper_want[c]) <= 2);
            assert!(px_map[map_valley_idx + c].abs_diff(terrain_want[c]) <= 2);
        }

        // 3. Hangar & Home (`04-hangar-home-live.png`)
        let hangar_png = ui_dir.join("04-hangar-home-live.png");
        let px_hangar = capture_ui_screen_png(
            &hangar_png,
            1920,
            1080,
            1.0,
            UiScreen::HangarHome,
            SampleFlightSummary::default(),
        )?;
        assert!(hangar_png.is_file());
        let hh_layout = crate::hangar_home::HangarHomeLayout::compute(1920, 1080);
        let hs = hh_layout.sheet_rect;
        let hh_idx = (((hs.y0 as u32 + 12) * 1920 + (hs.x0 as u32 + 12)) * 4) as usize;
        for c in 0..3 {
            assert!(px_hangar[hh_idx + c].abs_diff(paper_want[c]) <= 2);
        }

        // 4. Controls & Calibration (`05-controls-calibration-live.png`)
        let ctrl_png = ui_dir.join("05-controls-calibration-live.png");
        let px_ctrl = capture_ui_screen_png(
            &ctrl_png,
            1920,
            1080,
            1.0,
            UiScreen::ControlsCalibration,
            SampleFlightSummary::default(),
        )?;
        assert!(ctrl_png.is_file());
        let ctrl_idx = ((16 * 1920 + 16) * 4) as usize;
        for c in 0..3 {
            assert!(px_ctrl[ctrl_idx + c].abs_diff(paper_want[c]) <= 2);
        }

        Ok(())
    }

    #[test]
    fn world_map_back_returns_to_previous_screen() -> Result<()> {
        let Some(capture) = Capture::for_test(16, 16) else {
            return Ok(());
        };
        let mut overlay = UiOverlay::new(capture.gpu(), CAPTURE_FORMAT, 1280, 720)?;
        let back_rect = overlay.world_map_mut().ensure_layout(1280, 720).back_button_rect;
        let click_back = |ov: &mut UiOverlay<SampleFlightSummary>| {
            let _ = ov.handle_screen_event(&WindowEvent::CursorMoved {
                device_id: winit::event::DeviceId::dummy(),
                position: winit::dpi::PhysicalPosition::new(
                    (back_rect.x0 + back_rect.x1) * 0.5,
                    (back_rect.y0 + back_rect.y1) * 0.5,
                ),
            });
            ov.handle_screen_event(&WindowEvent::MouseInput {
                device_id: winit::event::DeviceId::dummy(),
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Left,
            })
        };

        overlay.set_screen(UiScreen::InFlight);
        overlay.set_screen(UiScreen::WorldMapPlanner);
        assert_eq!(overlay.world_map().back_label(), "← Flight");
        assert_eq!(click_back(&mut overlay), Some(UiEventAction::WorldMap(WorldMapAction::Back)));
        assert_eq!(overlay.screen(), UiScreen::InFlight);

        overlay.set_screen(UiScreen::PauseMenu);
        overlay.set_screen(UiScreen::WorldMapPlanner);
        assert_eq!(overlay.world_map().back_label(), "← Pause");
        assert_eq!(click_back(&mut overlay), Some(UiEventAction::WorldMap(WorldMapAction::Back)));
        assert_eq!(overlay.screen(), UiScreen::PauseMenu);

        overlay.set_screen(UiScreen::HangarHome);
        overlay.set_screen(UiScreen::WorldMapPlanner);
        assert_eq!(overlay.world_map().back_label(), "← Hangar");
        assert_eq!(click_back(&mut overlay), Some(UiEventAction::WorldMap(WorldMapAction::Back)));
        assert_eq!(overlay.screen(), UiScreen::HangarHome);
        Ok(())
    }

    /// Runs without a GPU: every screen that can open the map names itself on the back button,
    /// and none of them reads "Hangar" unless it is the hangar.
    #[test]
    fn world_map_back_label_names_where_back_goes() {
        let mut map = crate::world_map::WorldMapPlanner::new();
        assert_eq!(map.back_label(), "← Hangar");
        for (from, want) in [
            (UiScreen::InFlight, "← Flight"),
            (UiScreen::PauseMenu, "← Pause"),
            (UiScreen::HangarHome, "← Hangar"),
            (UiScreen::ControlsCalibration, "← Controls"),
        ] {
            map.set_back_label(back_label_for(from));
            assert_eq!(map.back_label(), want, "{from:?}");
            assert_eq!(want.contains("Hangar"), from == UiScreen::HangarHome, "{from:?}");
        }
    }
}
