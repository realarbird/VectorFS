//! Read-only Weight, Fuel & Preflight State sheet (`docs/design/m8-ui-step2.md` §3.3).
//!
//! Displays the active aircraft's handbook mass, fuel capacity, start fuel quantity, and V-speeds
//! passed directly from `AircraftDefinition` and the flight's start-state helper (no hardcoded
//! aircraft or MTOW literals), plus the synchronized start-state selector (`Cold & dark`,
//! `Runway ready`, `3 nm final`).

use vello::Scene;
use vello::kurbo::{Affine, Line as KurboLine, Point, Rect as KurboRect, RoundedRect, Stroke};
use vello::peniko::Fill;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use crate::fonts::{TextSpec, UiFonts, format_thin_grouped_int};
use crate::tokens;
use crate::world_map::InitialAircraftState;

/// Read-only aircraft handbook parameters supplied from `AircraftDefinition` and the start state.
#[derive(Clone, Debug, PartialEq)]
pub struct AircraftHandbookSpecs {
    pub name: String,
    pub registration: String,
    pub empty_mass_kg: f64,
    pub payload_mass_kg: f64,
    pub fuel_capacity_kg: f64,
    pub start_fuel_kg: f64,
    /// Fuel density (`kg / US gal`, passed from `vfs_avionics::KG_PER_US_GAL_100LL`).
    pub kg_per_us_gal: f64,
    pub v_stall_clean_kt: f64,
    pub v_stall_flaps_kt: f64,
    pub v_y_kt: f64,
    pub v_approach_kt: f64,
    pub v_flaps_max_kt: f64,
    pub v_ne_kt: f64,
}

impl AircraftHandbookSpecs {
    pub fn total_ramp_mass_kg(&self) -> f64 {
        self.empty_mass_kg + self.payload_mass_kg + self.start_fuel_kg
    }

    pub fn fuel_capacity_us_gal(&self) -> f64 {
        if self.kg_per_us_gal > 0.0 { self.fuel_capacity_kg / self.kg_per_us_gal } else { 0.0 }
    }

    pub fn start_fuel_us_gal(&self) -> f64 {
        if self.kg_per_us_gal > 0.0 { self.start_fuel_kg / self.kg_per_us_gal } else { 0.0 }
    }
}

/// Actions emitted by [`PreflightSheet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreflightAction {
    SelectStartState(InitialAircraftState),
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusItem {
    Back,
    StartRamp,
    StartRunway,
    StartFinal,
}

impl FocusItem {
    const ALL: [Self; 4] = [Self::Back, Self::StartRamp, Self::StartRunway, Self::StartFinal];
}

/// Computed logical-pixel layout for [`PreflightSheet`].
#[derive(Clone, Debug)]
pub struct PreflightLayout {
    pub viewport_rect: KurboRect,
    pub sheet_rect: KurboRect,
    pub back_rect: KurboRect,
    pub mass_card_rect: KurboRect,
    pub vspeed_card_rect: KurboRect,
    pub start_state_rects: [KurboRect; 3],
}

impl PreflightLayout {
    pub fn compute(width: u32, height: u32) -> Self {
        let vw = f64::from(width.max(1));
        let vh = f64::from(height.max(1));
        let sheet_w = 540.0_f64.min(vw - 24.0).max(380.0);
        let sheet_rect = KurboRect::new(0.0, 0.0, sheet_w, vh);

        let pad_x = 24.0;
        let inner_l = sheet_rect.x0 + pad_x;
        let inner_r = sheet_rect.x1 - pad_x;
        let inner_w = (inner_r - inner_l).max(240.0);
        let mut y = 20.0;

        let back_rect = KurboRect::new(inner_l, y, inner_l + 116.0, y + 28.0);
        y += 36.0;
        // Title + subtitle
        y += 52.0;

        let mass_card_rect = KurboRect::new(inner_l, y, inner_r, y + 184.0);
        y += 198.0;

        let vspeed_card_rect = KurboRect::new(inner_l, y, inner_r, y + 196.0);
        y += 216.0;

        // Start state selector (3 across)
        y += 22.0;
        let gap = 8.0;
        let seg_w = (inner_w - 2.0 * gap) / 3.0;
        let seg_h = 44.0;
        let mut start_state_rects = [KurboRect::ZERO; 3];
        for (i, slot) in start_state_rects.iter_mut().enumerate() {
            let x0 = inner_l + (i as f64) * (seg_w + gap);
            *slot = KurboRect::new(x0, y, x0 + seg_w, y + seg_h);
        }

        Self {
            viewport_rect: KurboRect::new(0.0, 0.0, vw, vh),
            sheet_rect,
            back_rect,
            mass_card_rect,
            vspeed_card_rect,
            start_state_rects,
        }
    }
}

/// Interactive read-only Weight, Fuel & Preflight State POH sheet.
pub struct PreflightSheet {
    back_label: String,
    specs: Option<AircraftHandbookSpecs>,
    start_state: InitialAircraftState,
    focus_index: usize,
    hover_point: Option<Point>,
    modifiers: ModifiersState,
    layout: Option<PreflightLayout>,
    viewport: (u32, u32),
}

impl Default for PreflightSheet {
    fn default() -> Self {
        Self::new()
    }
}

impl PreflightSheet {
    pub fn new() -> Self {
        Self {
            back_label: "← Hangar".to_owned(),
            specs: None,
            start_state: InitialAircraftState::RunwayReady,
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

    pub fn set_specs(&mut self, specs: AircraftHandbookSpecs) {
        self.specs = Some(specs);
    }

    pub fn specs(&self) -> Option<&AircraftHandbookSpecs> {
        self.specs.as_ref()
    }

    pub fn set_start_state(&mut self, state: InitialAircraftState) {
        self.start_state = state;
    }

    pub fn start_state(&self) -> InitialAircraftState {
        self.start_state
    }

    pub fn ensure_layout(&mut self, width: u32, height: u32) -> &PreflightLayout {
        if self.viewport != (width, height) || self.layout.is_none() {
            self.viewport = (width, height);
            self.layout = Some(PreflightLayout::compute(width, height));
        }
        self.layout.as_ref().expect("preflight layout computed")
    }

    fn focused(&self) -> FocusItem {
        FocusItem::ALL[self.focus_index.min(FocusItem::ALL.len() - 1)]
    }

    pub fn handle_event(&mut self, event: &WindowEvent, scale_factor: f64) -> Option<PreflightAction> {
        let scale = scale_factor.max(0.5);
        let states = [
            InitialAircraftState::RampColdAndDark,
            InitialAircraftState::RunwayReady,
            InitialAircraftState::FinalApproach,
        ];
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
                if layout.back_rect.contains(pt) || !layout.sheet_rect.contains(pt) {
                    return Some(PreflightAction::Back);
                }
                for (i, rect) in layout.start_state_rects.iter().enumerate() {
                    if rect.contains(pt) {
                        self.start_state = states[i];
                        return Some(PreflightAction::SelectStartState(states[i]));
                    }
                }
                None
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { state: ElementState::Pressed, physical_key: PhysicalKey::Code(code), .. },
                ..
            } => match code {
                KeyCode::Escape => Some(PreflightAction::Back),
                KeyCode::ArrowDown | KeyCode::ArrowRight => {
                    self.focus_index = (self.focus_index + 1) % FocusItem::ALL.len();
                    None
                }
                KeyCode::ArrowUp | KeyCode::ArrowLeft => {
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
                KeyCode::Enter | KeyCode::Space => match self.focused() {
                    FocusItem::Back => Some(PreflightAction::Back),
                    FocusItem::StartRamp => {
                        self.start_state = InitialAircraftState::RampColdAndDark;
                        Some(PreflightAction::SelectStartState(self.start_state))
                    }
                    FocusItem::StartRunway => {
                        self.start_state = InitialAircraftState::RunwayReady;
                        Some(PreflightAction::SelectStartState(self.start_state))
                    }
                    FocusItem::StartFinal => {
                        self.start_state = InitialAircraftState::FinalApproach;
                        Some(PreflightAction::SelectStartState(self.start_state))
                    }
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
        draw_button(
            scene,
            fonts,
            layout.back_rect,
            &self.back_label,
            false,
            focused == FocusItem::Back,
            self.hover_point.is_some_and(|p| layout.back_rect.contains(p)),
        );

        let title_x = layout.back_rect.x0;
        let title_y = layout.back_rect.y1 + 8.0;
        fonts.draw_text(
            scene,
            "Weight, fuel & preflight",
            title_x,
            title_y,
            TextSpec::ui(tokens::TYPE_24, 700, tokens::INK_0),
            None,
        );
        let subtitle = match &self.specs {
            Some(s) => format!("{} · {} · Read-only aircraft handbook", s.name, s.registration),
            None => "Read-only aircraft handbook".to_owned(),
        };
        fonts.draw_text(
            scene,
            &subtitle,
            title_x,
            title_y + 28.0,
            TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_2),
            None,
        );

        // Card 1: Mass & Fuel (read-only)
        draw_card(scene, layout.mass_card_rect);
        fonts.draw_text(
            scene,
            "Mass & fuel (read-only)",
            layout.mass_card_rect.x0 + 14.0,
            layout.mass_card_rect.y0 + 10.0,
            TextSpec::ui(tokens::TYPE_13, 700, tokens::INK_0),
            None,
        );
        if let Some(s) = &self.specs {
            let rows = [
                (
                    "Basic empty mass",
                    format!("{} kg", format_thin_grouped_int(s.empty_mass_kg.round() as i64)),
                ),
                (
                    "Fixed payload",
                    format!("{} kg", format_thin_grouped_int(s.payload_mass_kg.round() as i64)),
                ),
                (
                    "Fuel capacity (100LL)",
                    format!("{:.1} US gal · {:.0} kg", s.fuel_capacity_us_gal(), s.fuel_capacity_kg),
                ),
                (
                    "Start fuel quantity",
                    format!("{:.1} US gal · {:.0} kg", s.start_fuel_us_gal(), s.start_fuel_kg),
                ),
                (
                    "Current ramp mass",
                    format!("{} kg", format_thin_grouped_int(s.total_ramp_mass_kg().round() as i64)),
                ),
            ];
            draw_kv_rows(scene, fonts, layout.mass_card_rect, &rows);
        }

        // Card 2: Handbook V-speeds
        draw_card(scene, layout.vspeed_card_rect);
        fonts.draw_text(
            scene,
            "Handbook airspeeds (KIAS)",
            layout.vspeed_card_rect.x0 + 14.0,
            layout.vspeed_card_rect.y0 + 10.0,
            TextSpec::ui(tokens::TYPE_13, 700, tokens::INK_0),
            None,
        );
        if let Some(s) = &self.specs {
            let rows = [
                ("Vs1 (clean stall)", format!("{:.0} kt", s.v_stall_clean_kt)),
                ("Vs0 (flaps stall)", format!("{:.0} kt", s.v_stall_flaps_kt)),
                ("Vy (best rate of climb)", format!("{:.0} kt", s.v_y_kt)),
                ("Approach reference", format!("{:.0} kt", s.v_approach_kt)),
                ("Vfe (max flaps extended)", format!("{:.0} kt", s.v_flaps_max_kt)),
                ("Vne (never exceed)", format!("{:.0} kt", s.v_ne_kt)),
            ];
            draw_kv_rows(scene, fonts, layout.vspeed_card_rect, &rows);
        }

        // Synchronized start-state selector
        fonts.draw_text(
            scene,
            "Initial aircraft state (synced with World Map)",
            layout.start_state_rects[0].x0,
            layout.start_state_rects[0].y0 - 20.0,
            TextSpec::ui(tokens::TYPE_13, 700, tokens::INK_0),
            None,
        );
        let items = [
            (InitialAircraftState::RampColdAndDark, "Cold & dark", FocusItem::StartRamp),
            (InitialAircraftState::RunwayReady, "Runway ready", FocusItem::StartRunway),
            (InitialAircraftState::FinalApproach, "3 nm final", FocusItem::StartFinal),
        ];
        for (i, (st, label, foc)) in items.into_iter().enumerate() {
            let rect = layout.start_state_rects[i];
            draw_button(
                scene,
                fonts,
                rect,
                label,
                self.start_state == st,
                focused == foc,
                self.hover_point.is_some_and(|p| rect.contains(p)),
            );
        }
    }
}

fn draw_card(scene: &mut Scene, rect: KurboRect) {
    let rr = RoundedRect::from_rect(rect, tokens::RADIUS_SM);
    scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_RAISED, None, &rr);
    scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &rr);
}

fn draw_kv_rows(scene: &mut Scene, fonts: &mut UiFonts, card: KurboRect, rows: &[(&str, String)]) {
    let mut y = card.y0 + 34.0;
    for (idx, (label, value)) in rows.iter().enumerate() {
        let rule = KurboLine::new((card.x0 + 14.0, y - 4.0), (card.x1 - 14.0, y - 4.0));
        scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &rule);
        let weight = if idx + 1 == rows.len() && rows.len() == 5 { 700 } else { 500 };
        fonts.draw_text(
            scene,
            label,
            card.x0 + 14.0,
            y + 2.0,
            TextSpec::ui(tokens::TYPE_12, weight, tokens::INK_1),
            None,
        );
        fonts.draw_text_right(
            scene,
            value,
            card.x1 - 14.0,
            y + 2.0,
            TextSpec::data(tokens::TYPE_12, 700, tokens::INK_0),
        );
        y += 28.0;
    }
}

fn draw_button(
    scene: &mut Scene,
    fonts: &mut UiFonts,
    rect: KurboRect,
    label: &str,
    active: bool,
    focused: bool,
    hovered: bool,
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
        if focused { tokens::SIGN_YELLOW } else { tokens::PAPER_RULE_STRONG },
        None,
        &rr,
    );
    let layout = fonts.shape(label, TextSpec::ui(tokens::TYPE_12, 600, ink), None);
    let x = rect.x0 + ((rect.width() - f64::from(layout.width())) * 0.5).max(6.0);
    let y = rect.y0 + ((rect.height() - f64::from(layout.height())) * 0.5).max(2.0);
    crate::fonts::draw_layout(scene, &layout, x, y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preflight_computes_from_supplied_specs_and_syncs_start_state() {
        let mut sheet = PreflightSheet::new();
        let specs = AircraftHandbookSpecs {
            name: "Synthetic Test Aircraft".to_owned(),
            registration: "N999VT".to_owned(),
            empty_mass_kg: 700.0,
            payload_mass_kg: 150.0,
            fuel_capacity_kg: 144.0,
            start_fuel_kg: 108.0,
            kg_per_us_gal: 2.721_554_22,
            v_stall_clean_kt: 48.0,
            v_stall_flaps_kt: 42.0,
            v_y_kt: 76.0,
            v_approach_kt: 65.0,
            v_flaps_max_kt: 85.0,
            v_ne_kt: 158.0,
        };
        assert!((specs.total_ramp_mass_kg() - 958.0).abs() < 1e-6);
        assert!((specs.fuel_capacity_us_gal() - (144.0 / 2.721_554_22)).abs() < 1e-6);
        assert!((specs.start_fuel_us_gal() - (108.0 / 2.721_554_22)).abs() < 1e-6);

        sheet.set_specs(specs);
        sheet.set_start_state(InitialAircraftState::FinalApproach);
        assert_eq!(sheet.start_state(), InitialAircraftState::FinalApproach);

        let mut scene = Scene::new();
        let mut fonts = UiFonts::new();
        sheet.build_scene(&mut scene, &mut fonts, 1280, 720);
        assert!(!scene.encoding().is_empty());
    }
}
