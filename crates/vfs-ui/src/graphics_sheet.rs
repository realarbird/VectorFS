//! Graphics, Audio, Scenery Cache & Attribution sheet (`docs/design/m8-ui-step2.md` §3.2,
//! mockup `06-graphics-audio.html`).
//!
//! - Graphics presets (`Performance`, `Balanced`, `Quality`, plus `Custom` when manual overrides
//!   diverge from a preset) backed by a single preset table so M8 Part 4 drops in M4-bench values
//!   without editing `vfs-ui`.
//! - Audio: mute-only toggle synchronized with `InFlightHud` plus plain caption
//!   `"Volume: not yet adjustable"` (no fake or disabled slider).
//! - Scenery cache: Hangar-only two-step confirmation scheduling clear at next launch
//!   (`"Cleared when VectorFS next starts"`, per Claude review `4a69868a`/`8b1559d1`).
//! - Attribution: renders the exact single-source lines passed from `vfs-app`'s `credits()`.

use vello::Scene;
use vello::kurbo::{Affine, Line as KurboLine, Point, Rect as KurboRect, RoundedRect, Stroke};
use vello::peniko::Fill;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use crate::fonts::{TextSpec, UiFonts};
use crate::tokens;

/// Discrete internal render scale factors offered in manual graphics overrides.
pub const RENDER_SCALES: [f32; 5] = [0.50, 2.0 / 3.0, 0.75, 0.85, 1.00];

/// Named graphics quality preset (plain values are supplied by `vfs-app::presets`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GraphicsPreset {
    Performance,
    #[default]
    Balanced,
    Quality,
    Custom,
}

impl GraphicsPreset {
    pub const SELECTABLE: [Self; 3] = [Self::Performance, Self::Balanced, Self::Quality];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::Balanced => "Balanced",
            Self::Quality => "Quality",
            Self::Custom => "Custom",
        }
    }

    pub const fn index(self) -> Option<usize> {
        match self {
            Self::Performance => Some(0),
            Self::Balanced => Some(1),
            Self::Quality => Some(2),
            Self::Custom => None,
        }
    }

    /// Infers whether manual values still match `current` or have diverged into `Custom`.
    pub fn classify_with(
        current: Self,
        preset_values: [(f32, bool, bool); 3],
        render_scale: f32,
        sharpen: bool,
        reflections: bool,
    ) -> Self {
        if let Some(i) = current.index() {
            let (s, sh, rf) = preset_values[i];
            if (s - render_scale).abs() < 1e-3 && sh == sharpen && rf == reflections {
                return current;
            }
        }
        for preset in Self::SELECTABLE {
            if let Some(i) = preset.index() {
                let (s, sh, rf) = preset_values[i];
                if (s - render_scale).abs() < 1e-3 && sh == sharpen && rf == reflections {
                    return preset;
                }
            }
        }
        Self::Custom
    }
}

fn preset_subtitle((scale, sharpen, reflections): (f32, bool, bool)) -> String {
    let pct = (scale * 100.0).round() as u32;
    match (sharpen, reflections) {
        (true, true) => format!("{pct}% · sharpen & refl"),
        (true, false) => format!("{pct}% · reflections off"),
        (false, true) => format!("{pct}% · sharpen off"),
        (false, false) => format!("{pct}% · sharpen & refl off"),
    }
}

/// Snapshot of graphics, audio, cache, and attribution state displayed by [`GraphicsAudioSheet`].
#[derive(Clone, Debug, PartialEq)]
pub struct GraphicsState {
    pub preset: GraphicsPreset,
    /// `(render_scale, sharpen, reflections)` supplied from `vfs-app` in
    /// `[Performance, Balanced, Quality]` order.
    pub preset_values: [(f32, bool, bool); 3],
    pub render_scale: f32,
    pub sharpen: bool,
    pub reflections: bool,
    pub audio_muted: bool,
    pub in_flight: bool,
    pub cache_path_label: String,
    pub cache_size_mb: Option<f64>,
    pub cache_clear_scheduled: bool,
    pub attribution_lines: Vec<String>,
}

impl Default for GraphicsState {
    fn default() -> Self {
        Self {
            preset: GraphicsPreset::Balanced,
            preset_values: [(1.0, true, true); 3],
            render_scale: 1.0,
            sharpen: true,
            reflections: true,
            audio_muted: false,
            in_flight: false,
            cache_path_label: "Disabled (checkout default)".to_owned(),
            cache_size_mb: None,
            cache_clear_scheduled: false,
            attribution_lines: Vec::new(),
        }
    }
}

/// Actions emitted by [`GraphicsAudioSheet`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GraphicsAction {
    SelectPreset(GraphicsPreset),
    SetRenderScale(f32),
    SetSharpen(bool),
    SetReflections(bool),
    ToggleMute(bool),
    ScheduleCacheClear,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusItem {
    Back,
    PresetPerf,
    PresetBal,
    PresetQual,
    RenderScale,
    Sharpen,
    Reflections,
    AudioMute,
    ClearCache,
}

impl FocusItem {
    const ALL: [Self; 9] = [
        Self::Back,
        Self::PresetPerf,
        Self::PresetBal,
        Self::PresetQual,
        Self::RenderScale,
        Self::Sharpen,
        Self::Reflections,
        Self::AudioMute,
        Self::ClearCache,
    ];
}

/// Computed logical-pixel layout for [`GraphicsAudioSheet`].
#[derive(Clone, Debug)]
pub struct GraphicsAudioLayout {
    pub viewport_rect: KurboRect,
    pub sheet_rect: KurboRect,
    pub back_rect: KurboRect,
    pub preset_rects: [KurboRect; 3],
    pub scale_rects: [KurboRect; 5],
    pub sharpen_rect: KurboRect,
    pub reflections_rect: KurboRect,
    pub mute_rect: KurboRect,
    pub clear_rect: KurboRect,
    pub clear_cancel_rect: KurboRect,
    pub attribution_rect: KurboRect,
}

impl GraphicsAudioLayout {
    pub fn compute(width: u32, height: u32) -> Self {
        let vw = f64::from(width.max(1));
        let vh = f64::from(height.max(1));
        let sheet_w = 640.0_f64.min(vw - 24.0).max(400.0);
        let sheet_rect = KurboRect::new(0.0, 0.0, sheet_w, vh);

        let pad_x = 22.0;
        let inner_l = sheet_rect.x0 + pad_x;
        let inner_r = sheet_rect.x1 - pad_x;
        let inner_w = (inner_r - inner_l).max(240.0);
        let compact = vh < 760.0;
        let mut y = if compact { 12.0 } else { 20.0 };

        let back_rect = KurboRect::new(inner_l, y, inner_l + 116.0, y + 26.0);
        y += 32.0;
        // Title
        y += if compact { 32.0 } else { 40.0 };

        // Graphics preset cards (3 across)
        let card_gap = 8.0;
        let card_w = (inner_w - 2.0 * card_gap) / 3.0;
        let card_h = if compact { 48.0 } else { 56.0 };
        let mut preset_rects = [KurboRect::ZERO; 3];
        for (i, slot) in preset_rects.iter_mut().enumerate() {
            let x0 = inner_l + (i as f64) * (card_w + card_gap);
            *slot = KurboRect::new(x0, y, x0 + card_w, y + card_h);
        }
        y += card_h + if compact { 8.0 } else { 14.0 };

        // Render scale buttons (5 across, below label)
        y += 18.0;
        let scale_gap = 6.0;
        let scale_w = (inner_w - 4.0 * scale_gap) / 5.0;
        let scale_h = 26.0;
        let mut scale_rects = [KurboRect::ZERO; 5];
        for (i, slot) in scale_rects.iter_mut().enumerate() {
            let x0 = inner_l + (i as f64) * (scale_w + scale_gap);
            *slot = KurboRect::new(x0, y, x0 + scale_w, y + scale_h);
        }
        y += scale_h + 8.0;

        // Toggles: Sharpen & Reflections
        let row_h = if compact { 30.0 } else { 34.0 };
        let sharpen_rect = KurboRect::new(inner_l, y, inner_r, y + row_h);
        y += row_h + 5.0;
        let reflections_rect = KurboRect::new(inner_l, y, inner_r, y + row_h);
        y += row_h + if compact { 10.0 } else { 16.0 };

        // Audio section (mute toggle + plain caption)
        y += 20.0;
        let mute_rect = KurboRect::new(inner_l, y, inner_r, y + row_h);
        y += row_h + 20.0 + if compact { 6.0 } else { 12.0 };

        // Scenery cache section
        y += 48.0;
        let clear_rect = KurboRect::new(inner_l, y, inner_l + 220.0, y + 30.0);
        let clear_cancel_rect = KurboRect::new(clear_rect.x1 + 8.0, y, clear_rect.x1 + 96.0, y + 30.0);
        y += 38.0;

        // Attribution box fills remaining space down to bottom padding
        let attr_bottom = (vh - 14.0).max(y + 90.0);
        let attribution_rect = KurboRect::new(inner_l, y, inner_r, attr_bottom);

        Self {
            viewport_rect: KurboRect::new(0.0, 0.0, vw, vh),
            sheet_rect,
            back_rect,
            preset_rects,
            scale_rects,
            sharpen_rect,
            reflections_rect,
            mute_rect,
            clear_rect,
            clear_cancel_rect,
            attribution_rect,
        }
    }
}

/// Interactive Graphics, Audio, Scenery Cache & Attribution POH sheet.
pub struct GraphicsAudioSheet {
    back_label: String,
    state: GraphicsState,
    clear_confirming: bool,
    focus_index: usize,
    hover_point: Option<Point>,
    modifiers: ModifiersState,
    layout: Option<GraphicsAudioLayout>,
    viewport: (u32, u32),
}

impl Default for GraphicsAudioSheet {
    fn default() -> Self {
        Self::new()
    }
}

impl GraphicsAudioSheet {
    pub fn new() -> Self {
        Self {
            back_label: "← Hangar".to_owned(),
            state: GraphicsState::default(),
            clear_confirming: false,
            focus_index: 2,
            hover_point: None,
            modifiers: ModifiersState::empty(),
            layout: None,
            viewport: (1280, 720),
        }
    }

    pub fn set_back_label(&mut self, label: &str) {
        self.back_label = label.to_owned();
    }

    pub fn set_state(&mut self, state: GraphicsState) {
        if state.in_flight || state.cache_clear_scheduled {
            self.clear_confirming = false;
        }
        self.state = state;
    }

    pub fn state(&self) -> &GraphicsState {
        &self.state
    }

    pub fn clear_confirming(&self) -> bool {
        self.clear_confirming
    }

    pub fn ensure_layout(&mut self, width: u32, height: u32) -> &GraphicsAudioLayout {
        if self.viewport != (width, height) || self.layout.is_none() {
            self.viewport = (width, height);
            self.layout = Some(GraphicsAudioLayout::compute(width, height));
        }
        self.layout.as_ref().expect("graphics layout computed")
    }

    fn focused(&self) -> FocusItem {
        FocusItem::ALL[self.focus_index.min(FocusItem::ALL.len() - 1)]
    }

    fn select_preset(&mut self, preset: GraphicsPreset) -> GraphicsAction {
        if let Some(i) = preset.index() {
            let (scale, sharpen, reflections) = self.state.preset_values[i];
            self.state.preset = preset;
            self.state.render_scale = scale;
            self.state.sharpen = sharpen;
            self.state.reflections = reflections;
        }
        GraphicsAction::SelectPreset(preset)
    }

    fn set_render_scale(&mut self, scale: f32) -> GraphicsAction {
        self.state.render_scale = scale;
        self.state.preset = GraphicsPreset::classify_with(
            self.state.preset,
            self.state.preset_values,
            self.state.render_scale,
            self.state.sharpen,
            self.state.reflections,
        );
        GraphicsAction::SetRenderScale(scale)
    }

    fn toggle_sharpen(&mut self) -> GraphicsAction {
        self.state.sharpen = !self.state.sharpen;
        self.state.preset = GraphicsPreset::classify_with(
            self.state.preset,
            self.state.preset_values,
            self.state.render_scale,
            self.state.sharpen,
            self.state.reflections,
        );
        GraphicsAction::SetSharpen(self.state.sharpen)
    }

    fn toggle_reflections(&mut self) -> GraphicsAction {
        self.state.reflections = !self.state.reflections;
        self.state.preset = GraphicsPreset::classify_with(
            self.state.preset,
            self.state.preset_values,
            self.state.render_scale,
            self.state.sharpen,
            self.state.reflections,
        );
        GraphicsAction::SetReflections(self.state.reflections)
    }

    fn toggle_mute(&mut self) -> GraphicsAction {
        self.state.audio_muted = !self.state.audio_muted;
        GraphicsAction::ToggleMute(self.state.audio_muted)
    }

    fn trigger_clear(&mut self) -> Option<GraphicsAction> {
        if self.state.in_flight || self.state.cache_clear_scheduled {
            return None;
        }
        if !self.clear_confirming {
            self.clear_confirming = true;
            return None;
        }
        self.clear_confirming = false;
        self.state.cache_clear_scheduled = true;
        Some(GraphicsAction::ScheduleCacheClear)
    }

    pub fn handle_event(&mut self, event: &WindowEvent, scale_factor: f64) -> Option<GraphicsAction> {
        let scale = scale_factor.max(0.5);
        match event {
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
                None
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.hover_point = Some(Point::new(position.x / scale, position.y / scale));
                None
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let pt = self.hover_point?;
                let layout = self.layout.clone()?;
                if layout.back_rect.contains(pt) {
                    self.clear_confirming = false;
                    return Some(GraphicsAction::Back);
                }
                for (i, rect) in layout.preset_rects.iter().enumerate() {
                    if rect.contains(pt) {
                        return Some(self.select_preset(GraphicsPreset::SELECTABLE[i]));
                    }
                }
                for (i, rect) in layout.scale_rects.iter().enumerate() {
                    if rect.contains(pt) {
                        return Some(self.set_render_scale(RENDER_SCALES[i]));
                    }
                }
                if layout.sharpen_rect.contains(pt) {
                    return Some(self.toggle_sharpen());
                }
                if layout.reflections_rect.contains(pt) {
                    return Some(self.toggle_reflections());
                }
                if layout.mute_rect.contains(pt) {
                    return Some(self.toggle_mute());
                }
                if layout.clear_rect.contains(pt) {
                    return self.trigger_clear();
                }
                if self.clear_confirming && layout.clear_cancel_rect.contains(pt) {
                    self.clear_confirming = false;
                    return None;
                }
                if !layout.sheet_rect.contains(pt) {
                    self.clear_confirming = false;
                    return Some(GraphicsAction::Back);
                }
                None
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { state: ElementState::Pressed, physical_key: PhysicalKey::Code(code), .. },
                ..
            } => match code {
                KeyCode::Escape => {
                    if self.clear_confirming {
                        self.clear_confirming = false;
                        None
                    } else {
                        Some(GraphicsAction::Back)
                    }
                }
                KeyCode::ArrowDown => {
                    self.focus_index = (self.focus_index + 1) % FocusItem::ALL.len();
                    None
                }
                KeyCode::ArrowUp => {
                    self.focus_index = (self.focus_index + FocusItem::ALL.len() - 1) % FocusItem::ALL.len();
                    None
                }
                KeyCode::Tab => {
                    if self.modifiers.shift_key() {
                        self.focus_index =
                            (self.focus_index + FocusItem::ALL.len() - 1) % FocusItem::ALL.len();
                    } else {
                        self.focus_index = (self.focus_index + 1) % FocusItem::ALL.len();
                    }
                    None
                }
                KeyCode::ArrowLeft | KeyCode::ArrowRight if self.focused() == FocusItem::RenderScale => {
                    let cur = RENDER_SCALES
                        .iter()
                        .position(|&s| (s - self.state.render_scale).abs() < 0.02)
                        .unwrap_or(RENDER_SCALES.len() - 1);
                    let next = if *code == KeyCode::ArrowRight {
                        (cur + 1).min(RENDER_SCALES.len() - 1)
                    } else {
                        cur.saturating_sub(1)
                    };
                    Some(self.set_render_scale(RENDER_SCALES[next]))
                }
                KeyCode::Enter | KeyCode::Space => match self.focused() {
                    FocusItem::Back => Some(GraphicsAction::Back),
                    FocusItem::PresetPerf => Some(self.select_preset(GraphicsPreset::Performance)),
                    FocusItem::PresetBal => Some(self.select_preset(GraphicsPreset::Balanced)),
                    FocusItem::PresetQual => Some(self.select_preset(GraphicsPreset::Quality)),
                    FocusItem::RenderScale => {
                        let cur = RENDER_SCALES
                            .iter()
                            .position(|&s| (s - self.state.render_scale).abs() < 0.02)
                            .unwrap_or(RENDER_SCALES.len() - 1);
                        let next = (cur + 1) % RENDER_SCALES.len();
                        Some(self.set_render_scale(RENDER_SCALES[next]))
                    }
                    FocusItem::Sharpen => Some(self.toggle_sharpen()),
                    FocusItem::Reflections => Some(self.toggle_reflections()),
                    FocusItem::AudioMute => Some(self.toggle_mute()),
                    FocusItem::ClearCache => self.trigger_clear(),
                },
                _ => None,
            },
            _ => None,
        }
    }

    pub fn build_scene(&mut self, scene: &mut Scene, fonts: &mut UiFonts, width: u32, height: u32) {
        let layout = self.ensure_layout(width, height).clone();
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SCRIM, None, &layout.viewport_rect);

        let sheet_r = RoundedRect::from_rect(layout.sheet_rect, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &sheet_r);
        scene.stroke(&Stroke::new(tokens::STROKE_STRONG), Affine::IDENTITY, tokens::INK_0, None, &sheet_r);

        let focused = self.focused();
        draw_chip(
            scene,
            fonts,
            layout.back_rect,
            &self.back_label,
            false,
            focused == FocusItem::Back,
            self.hover_point.is_some_and(|p| layout.back_rect.contains(p)),
            tokens::PAPER_RULE_STRONG,
        );

        let title_x = layout.back_rect.x0;
        let title_y = layout.back_rect.y1 + 8.0;
        fonts.draw_text(
            scene,
            "Graphics, audio & cache",
            title_x,
            title_y,
            TextSpec::ui(tokens::TYPE_24, 700, tokens::INK_0),
            None,
        );
        if self.state.preset == GraphicsPreset::Custom {
            fonts.draw_text_right(
                scene,
                "Custom overrides",
                layout.sharpen_rect.x1,
                title_y + 8.0,
                TextSpec::data(tokens::TYPE_12, 700, tokens::AVIONICS_AMBER),
            );
        }

        // Preset radio cards
        let preset_focus = [FocusItem::PresetPerf, FocusItem::PresetBal, FocusItem::PresetQual];
        for (i, rect) in layout.preset_rects.iter().enumerate() {
            let preset = GraphicsPreset::SELECTABLE[i];
            let active = self.state.preset == preset;
            let is_foc = focused == preset_focus[i];
            let hov = self.hover_point.is_some_and(|p| rect.contains(p));
            let rr = RoundedRect::from_rect(*rect, tokens::RADIUS_SM);
            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                if active {
                    tokens::INK_0
                } else if hov {
                    tokens::PAPER_2
                } else {
                    tokens::PAPER_RAISED
                },
                None,
                &rr,
            );
            scene.stroke(
                &Stroke::new(if is_foc { tokens::FOCUS_OUTLINE_WIDTH } else { tokens::HAIRLINE }),
                Affine::IDENTITY,
                if is_foc { tokens::SIGN_YELLOW } else { tokens::PAPER_RULE_STRONG },
                None,
                &rr,
            );
            fonts.draw_text(
                scene,
                preset.label(),
                rect.x0 + 10.0,
                rect.y0 + 10.0,
                TextSpec::ui(tokens::TYPE_15, 700, if active { tokens::PAPER_0 } else { tokens::INK_0 }),
                None,
            );
            fonts.draw_text(
                scene,
                &preset_subtitle(self.state.preset_values[i]),
                rect.x0 + 10.0,
                rect.y0 + 32.0,
                TextSpec::ui(tokens::TYPE_11, 500, if active { tokens::CHALK_1 } else { tokens::INK_2 }),
                Some((rect.width() - 16.0) as f32),
            );
        }

        // Render scale label + resulting internal resolution
        let int_w = (width as f32 * self.state.render_scale).round() as u32;
        let int_h = (height as f32 * self.state.render_scale).round() as u32;
        let scale_label_y = layout.scale_rects[0].y0 - 18.0;
        fonts.draw_text(
            scene,
            "Render scale",
            layout.scale_rects[0].x0,
            scale_label_y,
            TextSpec::ui(tokens::TYPE_12, 600, tokens::INK_1),
            None,
        );
        fonts.draw_text_right(
            scene,
            &format!("{int_w} × {int_h} px"),
            layout.sharpen_rect.x1,
            scale_label_y,
            TextSpec::data(tokens::TYPE_12, 600, tokens::INK_2),
        );
        for (i, rect) in layout.scale_rects.iter().enumerate() {
            let s = RENDER_SCALES[i];
            let active = (s - self.state.render_scale).abs() < 0.02;
            draw_chip(
                scene,
                fonts,
                *rect,
                &format!("{:.0}%", s * 100.0),
                active,
                focused == FocusItem::RenderScale && active,
                self.hover_point.is_some_and(|p| rect.contains(p)),
                tokens::PAPER_RULE_STRONG,
            );
        }

        // Toggles: Sharpen & Reflections
        draw_toggle_row(
            scene,
            fonts,
            layout.sharpen_rect,
            "Upscale sharpen",
            self.state.sharpen,
            focused == FocusItem::Sharpen,
            self.hover_point.is_some_and(|p| layout.sharpen_rect.contains(p)),
        );
        draw_toggle_row(
            scene,
            fonts,
            layout.reflections_rect,
            "Screen-space reflections",
            self.state.reflections,
            focused == FocusItem::Reflections,
            self.hover_point.is_some_and(|p| layout.reflections_rect.contains(p)),
        );

        // Audio section
        let audio_hdr_y = layout.mute_rect.y0 - 20.0;
        let rule = KurboLine::new(
            (layout.mute_rect.x0, audio_hdr_y - 6.0),
            (layout.mute_rect.x1, audio_hdr_y - 6.0),
        );
        scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &rule);
        fonts.draw_text(
            scene,
            "Audio",
            layout.mute_rect.x0,
            audio_hdr_y,
            TextSpec::ui(tokens::TYPE_13, 700, tokens::INK_0),
            None,
        );
        draw_toggle_row(
            scene,
            fonts,
            layout.mute_rect,
            "Master mute",
            self.state.audio_muted,
            focused == FocusItem::AudioMute,
            self.hover_point.is_some_and(|p| layout.mute_rect.contains(p)),
        );
        fonts.draw_text(
            scene,
            "Volume: not yet adjustable",
            layout.mute_rect.x0 + 4.0,
            layout.mute_rect.y1 + 6.0,
            TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_2),
            None,
        );

        // Scenery cache section
        let cache_hdr_y = layout.clear_rect.y0 - 44.0;
        let rule2 = KurboLine::new(
            (layout.clear_rect.x0, cache_hdr_y - 6.0),
            (layout.sharpen_rect.x1, cache_hdr_y - 6.0),
        );
        scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &rule2);
        fonts.draw_text(
            scene,
            "Scenery cache",
            layout.clear_rect.x0,
            cache_hdr_y,
            TextSpec::ui(tokens::TYPE_13, 700, tokens::INK_0),
            None,
        );
        let size_str = self.state.cache_size_mb.map_or_else(|| "—".to_owned(), |mb| format!("{mb:.1} MB"));
        fonts.draw_text_right(
            scene,
            &size_str,
            layout.sharpen_rect.x1,
            cache_hdr_y,
            TextSpec::data(tokens::TYPE_12, 600, tokens::INK_1),
        );
        fonts.draw_text(
            scene,
            &self.state.cache_path_label,
            layout.clear_rect.x0,
            cache_hdr_y + 18.0,
            TextSpec::mono(tokens::TYPE_11, 500, tokens::INK_2),
            Some((layout.sharpen_rect.width()) as f32),
        );

        if self.state.in_flight {
            fonts.draw_text(
                scene,
                "Return to hangar to clear scenery cache",
                layout.clear_rect.x0,
                layout.clear_rect.y0 + 7.0,
                TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_2),
                None,
            );
        } else if self.state.cache_clear_scheduled {
            fonts.draw_text(
                scene,
                "Cleared when VectorFS next starts",
                layout.clear_rect.x0,
                layout.clear_rect.y0 + 7.0,
                TextSpec::ui(tokens::TYPE_12, 600, tokens::AVIONICS_GREEN),
                None,
            );
        } else {
            let label =
                if self.clear_confirming { "Confirm clear on next start" } else { "Clear scenery cache" };
            let border = if self.clear_confirming { tokens::AVIONICS_RED } else { tokens::PAPER_RULE_STRONG };
            draw_chip(
                scene,
                fonts,
                layout.clear_rect,
                label,
                false,
                focused == FocusItem::ClearCache,
                self.hover_point.is_some_and(|p| layout.clear_rect.contains(p)),
                border,
            );
            if self.clear_confirming {
                draw_chip(
                    scene,
                    fonts,
                    layout.clear_cancel_rect,
                    "Cancel",
                    false,
                    false,
                    self.hover_point.is_some_and(|p| layout.clear_cancel_rect.contains(p)),
                    tokens::PAPER_RULE,
                );
            }
        }

        // Single-source data & font attribution box
        let attr_r = RoundedRect::from_rect(layout.attribution_rect, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &attr_r);
        scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &attr_r);
        fonts.draw_text(
            scene,
            "Data & font attribution",
            layout.attribution_rect.x0 + 10.0,
            layout.attribution_rect.y0 + 7.0,
            TextSpec::ui(tokens::TYPE_12, 700, tokens::INK_0),
            None,
        );
        let text = if self.state.attribution_lines.is_empty() {
            "Barlow & B612 fonts (SIL OFL 1.1)".to_owned()
        } else {
            self.state.attribution_lines.join("\n")
        };
        fonts.draw_text(
            scene,
            &text,
            layout.attribution_rect.x0 + 10.0,
            layout.attribution_rect.y0 + 23.0,
            TextSpec::ui(9.5, 400, tokens::INK_2).with_line_height(1.15),
            Some((layout.attribution_rect.width() - 20.0) as f32),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_chip(
    scene: &mut Scene,
    fonts: &mut UiFonts,
    rect: KurboRect,
    label: &str,
    active: bool,
    focused: bool,
    hovered: bool,
    border: vello::peniko::Color,
) {
    let rr = RoundedRect::from_rect(rect, tokens::RADIUS_SM);
    let fill = if active {
        tokens::INK_0
    } else if hovered {
        tokens::PAPER_2
    } else {
        tokens::PAPER_RAISED
    };
    let ink = if active { tokens::PAPER_0 } else { tokens::INK_0 };
    scene.fill(Fill::NonZero, Affine::IDENTITY, fill, None, &rr);
    scene.stroke(
        &Stroke::new(if focused { tokens::FOCUS_OUTLINE_WIDTH } else { tokens::HAIRLINE }),
        Affine::IDENTITY,
        if focused { tokens::SIGN_YELLOW } else { border },
        None,
        &rr,
    );
    let layout = fonts.shape(label, TextSpec::ui(tokens::TYPE_12, 600, ink), None);
    let x = rect.x0 + ((rect.width() - f64::from(layout.width())) * 0.5).max(6.0);
    let y = rect.y0 + ((rect.height() - f64::from(layout.height())) * 0.5).max(2.0);
    crate::fonts::draw_layout(scene, &layout, x, y);
}

fn draw_toggle_row(
    scene: &mut Scene,
    fonts: &mut UiFonts,
    rect: KurboRect,
    label: &str,
    on: bool,
    focused: bool,
    hovered: bool,
) {
    let rr = RoundedRect::from_rect(rect, tokens::RADIUS_SM);
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        if hovered { tokens::PAPER_2 } else { tokens::PAPER_RAISED },
        None,
        &rr,
    );
    scene.stroke(
        &Stroke::new(if focused { tokens::FOCUS_OUTLINE_WIDTH } else { tokens::HAIRLINE }),
        Affine::IDENTITY,
        if focused { tokens::SIGN_YELLOW } else { tokens::PAPER_RULE },
        None,
        &rr,
    );
    let y = rect.y0 + (rect.height() - 15.0) * 0.5;
    fonts.draw_text(scene, label, rect.x0 + 10.0, y, TextSpec::ui(tokens::TYPE_13, 600, tokens::INK_0), None);
    fonts.draw_text_right(
        scene,
        if on { "On" } else { "Off" },
        rect.x1 - 10.0,
        y,
        TextSpec::data(tokens::TYPE_12, 700, if on { tokens::AVIONICS_GREEN } else { tokens::INK_2 }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_override_switches_to_custom_and_clear_requires_hangar_confirmation() {
        let mut sheet = GraphicsAudioSheet::new();
        assert_eq!(sheet.state().preset, GraphicsPreset::Balanced);

        let mut initial = sheet.state().clone();
        initial.preset_values = [(0.6, true, false), (1.0, true, true), (1.0, true, true)];
        sheet.set_state(initial);

        // Picking Performance updates values from plain preset_values slice.
        assert_eq!(
            sheet.select_preset(GraphicsPreset::Performance),
            GraphicsAction::SelectPreset(GraphicsPreset::Performance)
        );
        assert_eq!(sheet.state().render_scale, 0.6);
        assert!(!sheet.state().reflections);

        // Tweaking reflections switches preset badge to Custom.
        assert_eq!(sheet.toggle_reflections(), GraphicsAction::SetReflections(true));
        assert_eq!(sheet.state().preset, GraphicsPreset::Custom);

        // Clear scenery cache is blocked in flight.
        let mut in_flight = sheet.state().clone();
        in_flight.in_flight = true;
        sheet.set_state(in_flight);
        assert_eq!(sheet.trigger_clear(), None);
        assert!(!sheet.clear_confirming());

        // In Hangar, first click enters two-step confirmation; second click schedules clear on next start.
        let mut hangar = sheet.state().clone();
        hangar.in_flight = false;
        sheet.set_state(hangar);
        assert_eq!(sheet.trigger_clear(), None);
        assert!(sheet.clear_confirming());
        assert_eq!(sheet.trigger_clear(), Some(GraphicsAction::ScheduleCacheClear));
        assert!(sheet.state().cache_clear_scheduled);

        let mut scene = Scene::new();
        let mut fonts = UiFonts::new();
        sheet.build_scene(&mut scene, &mut fonts, 1280, 720);
        assert!(!scene.encoding().is_empty());
    }
}
