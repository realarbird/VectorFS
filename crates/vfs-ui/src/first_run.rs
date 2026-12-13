//! First-Run Welcome & Readiness sheet (`docs/design/m8-ui-step2.md` §3.5, mockup `07-first-run.html`).
//!
//! Single-page `620 px` POH welcome card centered over the live hangar/KJAC daylight scene:
//! 1. `VectorFS` wordmark + plain-language welcome.
//! 2. Streamed scenery & offline notice showing `<cache_path>`.
//! 3. Controls readiness check (`"Detected: <device>"` or keyboard/mouse ready) + `Calibrate controls`.
//! 4. Single-source data & font attribution passed from `vfs-app`'s shared `credits()`.
//! 5. Optional calm dismissible quarantined-settings notice banner.
//! 6. Primary actions: `Enter hangar` (secondary) and `Start at Jackson Hole (KJAC)` (primary CTA).

use vello::Scene;
use vello::kurbo::{Affine, Line as KurboLine, Point, Rect as KurboRect, RoundedRect, Stroke};
use vello::peniko::Fill;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use crate::fonts::{TextSpec, UiFonts};
use crate::tokens;

/// Actions emitted by [`FirstRunSheet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstRunAction {
    EnterHangar,
    StartDefaultFlight,
    OpenControls,
    DismissNotice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusItem {
    StartFlight,
    EnterHangar,
    OpenControls,
    DismissNotice,
}

/// Computed logical-pixel layout for [`FirstRunSheet`].
#[derive(Clone, Debug)]
pub struct FirstRunLayout {
    pub viewport_rect: KurboRect,
    pub card_rect: KurboRect,
    pub notice_rect: Option<KurboRect>,
    pub notice_dismiss_rect: Option<KurboRect>,
    pub controls_rect: KurboRect,
    pub calibrate_rect: KurboRect,
    pub attribution_rect: KurboRect,
    pub hangar_rect: KurboRect,
    pub start_rect: KurboRect,
}

impl FirstRunLayout {
    pub fn compute(width: u32, height: u32, has_notice: bool) -> Self {
        let vw = f64::from(width.max(1));
        let vh = f64::from(height.max(1));
        let card_w = 620.0_f64.min(vw - 32.0).max(420.0);
        let card_h = (if has_notice { 564.0_f64 } else { 516.0_f64 }).min(vh - 32.0);
        let x0 = ((vw - card_w) * 0.5).max(16.0);
        let y0 = ((vh - card_h) * 0.5).max(16.0);
        let card_rect = KurboRect::new(x0, y0, x0 + card_w, y0 + card_h);

        let pad = 28.0;
        let inner_l = card_rect.x0 + pad;
        let inner_r = card_rect.x1 - pad;
        let inner_w = (inner_r - inner_l).max(260.0);
        let mut y = card_rect.y0 + 22.0;

        // Wordmark + welcome copy
        y += 66.0;

        let (notice_rect, notice_dismiss_rect) = if has_notice {
            let nr = KurboRect::new(inner_l, y, inner_r, y + 40.0);
            let dr = KurboRect::new(inner_r - 78.0, y + 6.0, inner_r - 8.0, y + 34.0);
            y += 50.0;
            (Some(nr), Some(dr))
        } else {
            (None, None)
        };

        // Streamed scenery notice block
        y += 76.0;

        // Controls readiness row
        let controls_rect = KurboRect::new(inner_l, y, inner_r, y + 48.0);
        let calibrate_rect = KurboRect::new(inner_r - 148.0, y + 9.0, inner_r - 10.0, y + 39.0);
        y += 60.0;

        // Primary CTA row anchored near bottom
        let cta_h = 40.0;
        let cta_y0 = card_rect.y1 - 24.0 - cta_h;
        let hangar_w = 160.0;
        let hangar_rect = KurboRect::new(inner_l, cta_y0, inner_l + hangar_w, cta_y0 + cta_h);
        let start_rect = KurboRect::new(hangar_rect.x1 + 12.0, cta_y0, inner_r, cta_y0 + cta_h);

        // Attribution box fills between controls and CTAs
        let attr_y1 = (cta_y0 - 14.0).max(y + 84.0);
        let attribution_rect = KurboRect::new(inner_l, y, inner_l + inner_w, attr_y1);

        Self {
            viewport_rect: KurboRect::new(0.0, 0.0, vw, vh),
            card_rect,
            notice_rect,
            notice_dismiss_rect,
            controls_rect,
            calibrate_rect,
            attribution_rect,
            hangar_rect,
            start_rect,
        }
    }
}

/// Interactive First-Run Welcome POH card.
pub struct FirstRunSheet {
    cache_path_label: String,
    detected_device: Option<String>,
    attribution_lines: Vec<String>,
    quarantine_notice: Option<String>,
    focus_index: usize,
    hover_point: Option<Point>,
    modifiers: ModifiersState,
    layout: Option<FirstRunLayout>,
    viewport: (u32, u32),
}

impl Default for FirstRunSheet {
    fn default() -> Self {
        Self::new()
    }
}

impl FirstRunSheet {
    pub fn new() -> Self {
        Self {
            cache_path_label: "Local cache disabled (checkout default)".to_owned(),
            detected_device: None,
            attribution_lines: Vec::new(),
            quarantine_notice: None,
            focus_index: 0,
            hover_point: None,
            modifiers: ModifiersState::empty(),
            layout: None,
            viewport: (1280, 720),
        }
    }

    pub fn set_cache_path(&mut self, label: impl Into<String>) {
        self.cache_path_label = label.into();
    }

    pub fn set_detected_device(&mut self, device: Option<String>) {
        self.detected_device = device;
    }

    pub fn set_attribution_lines(&mut self, lines: Vec<String>) {
        self.attribution_lines = lines;
    }

    pub fn attribution_lines(&self) -> &[String] {
        &self.attribution_lines
    }

    pub fn set_quarantine_notice(&mut self, notice: Option<String>) {
        if self.quarantine_notice != notice {
            self.quarantine_notice = notice;
            self.layout = None;
        }
    }

    pub fn quarantine_notice(&self) -> Option<&str> {
        self.quarantine_notice.as_deref()
    }

    fn focus_items(&self) -> Vec<FocusItem> {
        let mut items = vec![FocusItem::StartFlight, FocusItem::EnterHangar, FocusItem::OpenControls];
        if self.quarantine_notice.is_some() {
            items.push(FocusItem::DismissNotice);
        }
        items
    }

    fn focused(&self) -> FocusItem {
        let items = self.focus_items();
        items[self.focus_index % items.len()]
    }

    pub fn ensure_layout(&mut self, width: u32, height: u32) -> &FirstRunLayout {
        let has_notice = self.quarantine_notice.is_some();
        if self.viewport != (width, height)
            || self.layout.as_ref().is_none_or(|l| l.notice_rect.is_some() != has_notice)
        {
            self.viewport = (width, height);
            self.layout = Some(FirstRunLayout::compute(width, height, has_notice));
        }
        self.layout.as_ref().expect("first-run layout computed")
    }

    pub fn handle_event(&mut self, event: &WindowEvent, scale_factor: f64) -> Option<FirstRunAction> {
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
                if layout.start_rect.contains(pt) {
                    return Some(FirstRunAction::StartDefaultFlight);
                }
                if layout.hangar_rect.contains(pt) {
                    return Some(FirstRunAction::EnterHangar);
                }
                if layout.calibrate_rect.contains(pt) {
                    return Some(FirstRunAction::OpenControls);
                }
                if layout.notice_dismiss_rect.is_some_and(|r| r.contains(pt)) {
                    self.quarantine_notice = None;
                    self.layout = None;
                    return Some(FirstRunAction::DismissNotice);
                }
                None
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { state: ElementState::Pressed, physical_key: PhysicalKey::Code(code), .. },
                ..
            } => {
                let len = self.focus_items().len();
                match code {
                    KeyCode::Escape => Some(FirstRunAction::EnterHangar),
                    KeyCode::ArrowDown | KeyCode::ArrowRight => {
                        self.focus_index = (self.focus_index + 1) % len;
                        None
                    }
                    KeyCode::ArrowUp | KeyCode::ArrowLeft => {
                        self.focus_index = (self.focus_index + len - 1) % len;
                        None
                    }
                    KeyCode::Tab => {
                        if self.modifiers.shift_key() {
                            self.focus_index = (self.focus_index + len - 1) % len;
                        } else {
                            self.focus_index = (self.focus_index + 1) % len;
                        }
                        None
                    }
                    KeyCode::Enter | KeyCode::Space => match self.focused() {
                        FocusItem::StartFlight => Some(FirstRunAction::StartDefaultFlight),
                        FocusItem::EnterHangar => Some(FirstRunAction::EnterHangar),
                        FocusItem::OpenControls => Some(FirstRunAction::OpenControls),
                        FocusItem::DismissNotice => {
                            self.quarantine_notice = None;
                            self.layout = None;
                            Some(FirstRunAction::DismissNotice)
                        }
                    },
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub fn build_scene(&mut self, scene: &mut Scene, fonts: &mut UiFonts, width: u32, height: u32) {
        let layout = self.ensure_layout(width, height).clone();
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SCRIM, None, &layout.viewport_rect);

        let card_r = RoundedRect::from_rect(layout.card_rect, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &card_r);
        scene.stroke(&Stroke::new(tokens::STROKE_STRONG), Affine::IDENTITY, tokens::INK_0, None, &card_r);

        let pad = 28.0;
        let inner_l = layout.card_rect.x0 + pad;
        let inner_r = layout.card_rect.x1 - pad;
        let mut y = layout.card_rect.y0 + 22.0;

        // Wordmark + welcome
        fonts.draw_text(
            scene,
            "VectorFS",
            inner_l,
            y,
            TextSpec::ui(tokens::TYPE_32, 700, tokens::INK_0),
            None,
        );
        fonts.draw_text(
            scene,
            "Flight simulation with real-world elevation, streamed imagery, and physical aerodynamics.",
            inner_l,
            y + 38.0,
            TextSpec::ui(tokens::TYPE_13, 500, tokens::INK_1),
            Some((inner_r - inner_l) as f32),
        );
        y += 66.0;

        let focused = self.focused();

        // Optional calm quarantined-settings notice banner
        if let (Some(nr), Some(dr), Some(notice)) =
            (layout.notice_rect, layout.notice_dismiss_rect, &self.quarantine_notice)
        {
            let rr = RoundedRect::from_rect(nr, tokens::RADIUS_SM);
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &rr);
            scene.stroke(
                &Stroke::new(tokens::STROKE_STRONG),
                Affine::IDENTITY,
                tokens::AVIONICS_AMBER,
                None,
                &rr,
            );
            fonts.draw_text(
                scene,
                notice,
                nr.x0 + 10.0,
                nr.y0 + 11.0,
                TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_0),
                Some((dr.x0 - nr.x0 - 16.0) as f32),
            );
            draw_button(
                scene,
                fonts,
                dr,
                "Dismiss",
                ButtonKind::Secondary,
                focused == FocusItem::DismissNotice,
                self.hover_point.is_some_and(|p| dr.contains(p)),
            );
            y += 50.0;
        }

        // Streamed scenery & offline notice
        let rule = KurboLine::new((inner_l, y), (inner_r, y));
        scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &rule);
        fonts.draw_text(
            scene,
            "Streamed scenery & offline cache",
            inner_l,
            y + 8.0,
            TextSpec::ui(tokens::TYPE_13, 700, tokens::INK_0),
            None,
        );
        fonts.draw_text(
            scene,
            "Terrain, buildings, imagery, and live METAR stream over HTTPS and cache locally. VectorFS continues offline using any cached tiles.",
            inner_l,
            y + 26.0,
            TextSpec::ui(tokens::TYPE_12, 400, tokens::INK_1).with_line_height(1.25),
            Some((inner_r - inner_l) as f32),
        );
        fonts.draw_text(
            scene,
            &format!("Cache: {}", self.cache_path_label),
            inner_l,
            y + 56.0,
            TextSpec::mono(tokens::TYPE_11, 500, tokens::INK_2),
            Some((inner_r - inner_l) as f32),
        );

        // Controls readiness row
        let ctrl_r = RoundedRect::from_rect(layout.controls_rect, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_RAISED, None, &ctrl_r);
        scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &ctrl_r);
        let (ctrl_line, ctrl_color) = match &self.detected_device {
            Some(dev) => (format!("Detected: {dev}"), tokens::AVIONICS_GREEN),
            None => ("Keyboard & mouse ready — connect a flight stick anytime".to_owned(), tokens::INK_2),
        };
        fonts.draw_text(
            scene,
            "Flight controls",
            layout.controls_rect.x0 + 12.0,
            layout.controls_rect.y0 + 8.0,
            TextSpec::ui(tokens::TYPE_12, 700, tokens::INK_0),
            None,
        );
        fonts.draw_text(
            scene,
            &ctrl_line,
            layout.controls_rect.x0 + 12.0,
            layout.controls_rect.y0 + 25.0,
            TextSpec::ui(tokens::TYPE_12, 500, ctrl_color),
            Some((layout.calibrate_rect.x0 - layout.controls_rect.x0 - 18.0) as f32),
        );
        draw_button(
            scene,
            fonts,
            layout.calibrate_rect,
            "Calibrate controls",
            ButtonKind::Secondary,
            focused == FocusItem::OpenControls,
            self.hover_point.is_some_and(|p| layout.calibrate_rect.contains(p)),
        );

        // Single-source attribution box
        let attr_r = RoundedRect::from_rect(layout.attribution_rect, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &attr_r);
        scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &attr_r);
        fonts.draw_text(
            scene,
            "Data & font attribution",
            layout.attribution_rect.x0 + 12.0,
            layout.attribution_rect.y0 + 8.0,
            TextSpec::ui(tokens::TYPE_12, 700, tokens::INK_0),
            None,
        );
        let attr_text = if self.attribution_lines.is_empty() {
            "Barlow & B612 fonts (SIL OFL 1.1)".to_owned()
        } else {
            self.attribution_lines.join("\n")
        };
        fonts.draw_text(
            scene,
            &attr_text,
            layout.attribution_rect.x0 + 12.0,
            layout.attribution_rect.y0 + 26.0,
            TextSpec::ui(tokens::TYPE_11, 400, tokens::INK_2).with_line_height(1.25),
            Some((layout.attribution_rect.width() - 24.0) as f32),
        );

        // Primary actions
        draw_button(
            scene,
            fonts,
            layout.hangar_rect,
            "Enter hangar",
            ButtonKind::Secondary,
            focused == FocusItem::EnterHangar,
            self.hover_point.is_some_and(|p| layout.hangar_rect.contains(p)),
        );
        draw_button(
            scene,
            fonts,
            layout.start_rect,
            "Start at Jackson Hole (KJAC)",
            ButtonKind::Primary,
            focused == FocusItem::StartFlight,
            self.hover_point.is_some_and(|p| layout.start_rect.contains(p)),
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Primary,
    Secondary,
}

fn draw_button(
    scene: &mut Scene,
    fonts: &mut UiFonts,
    rect: KurboRect,
    label: &str,
    kind: ButtonKind,
    focused: bool,
    hovered: bool,
) {
    let rr = RoundedRect::from_rect(rect, tokens::RADIUS_SM);
    let (fill, ink, border) = match kind {
        ButtonKind::Primary => (
            tokens::SIGN_YELLOW,
            tokens::SIGN_YELLOW_INK,
            if focused { tokens::INK_0 } else { tokens::SIGN_YELLOW_INK },
        ),
        ButtonKind::Secondary => (
            if hovered { tokens::PAPER_2 } else { tokens::PAPER_RAISED },
            tokens::INK_0,
            if focused { tokens::SIGN_YELLOW } else { tokens::PAPER_RULE_STRONG },
        ),
    };
    scene.fill(Fill::NonZero, Affine::IDENTITY, fill, None, &rr);
    scene.stroke(
        &Stroke::new(if focused { tokens::FOCUS_OUTLINE_WIDTH } else { tokens::HAIRLINE }),
        Affine::IDENTITY,
        border,
        None,
        &rr,
    );
    let size = if kind == ButtonKind::Primary { tokens::TYPE_15 } else { tokens::TYPE_13 };
    let weight = if kind == ButtonKind::Primary { 700 } else { 600 };
    let layout = fonts.shape(label, TextSpec::ui(size, weight, ink), None);
    let x = rect.x0 + ((rect.width() - f64::from(layout.width())) * 0.5).max(8.0);
    let y = rect.y0 + ((rect.height() - f64::from(layout.height())) * 0.5).max(2.0);
    crate::fonts::draw_layout(scene, &layout, x, y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_renders_attribution_and_dismisses_quarantine_notice() {
        let mut sheet = FirstRunSheet::new();
        sheet.set_cache_path("/Users/pilot/Library/Caches/VectorFS");
        sheet.set_detected_device(Some("VKB Gladiator NXT EVO".to_owned()));
        sheet.set_attribution_lines(vec![
            "Imagery © Esri".to_owned(),
            "Map data © OpenStreetMap contributors".to_owned(),
            "Fonts: Barlow & B612 (SIL OFL 1.1)".to_owned(),
        ]);
        sheet.set_quarantine_notice(Some(
            "Previous settings file was unreadable and saved as settings.toml.bad-20261213".to_owned(),
        ));
        assert!(sheet.quarantine_notice().is_some());

        let mut scene = Scene::new();
        let mut fonts = UiFonts::new();
        sheet.build_scene(&mut scene, &mut fonts, 1280, 720);
        assert!(!scene.encoding().is_empty());

        // Clicking Dismiss clears notice verbatim.
        let dismiss_center = sheet.ensure_layout(1280, 720).notice_dismiss_rect.unwrap().center();
        sheet.hover_point = Some(dismiss_center);
        let act = sheet.handle_event(
            &WindowEvent::MouseInput {
                device_id: winit::event::DeviceId::dummy(),
                state: ElementState::Pressed,
                button: MouseButton::Left,
            },
            1.0,
        );
        assert_eq!(act, Some(FirstRunAction::DismissNotice));
        assert!(sheet.quarantine_notice().is_none());
    }
}
