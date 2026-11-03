//! Pause Menu screen matching `docs/design/mockups/02-pause-menu.html`.
//!
//! Layout is computed via `taffy` (`TaffyTree` Flexbox + CSS Grid), text is shaped with `parley`
//! using vendored `Barlow` and `B612` / `B612 Mono` fonts, and 2D vector primitives are drawn into
//! a `vello::Scene`.

use taffy::prelude::*;
use vello::Scene;
use vello::kurbo::{Affine, Line as KurboLine, Rect as KurboRect, RoundedRect, Stroke};
use vello::peniko::Fill;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use crate::fonts::{TextSpec, UiFonts, format_thin_grouped_int};
use crate::tokens;

/// Frozen flight state and destination airport summary displayed on the Pause Menu.
pub trait FlightSummary {
    fn altitude_ft(&self) -> f64;
    fn altitude_agl_ft(&self) -> f64;
    fn airspeed_kt(&self) -> f64;
    fn airspeed_regime(&self) -> &str {
        "IAS · Cruise"
    }
    fn heading_mag_deg(&self) -> f64;
    fn track_true_deg(&self) -> f64;
    fn fuel_remaining_gal(&self) -> f64;
    fn endurance_hm(&self) -> (u32, u32);
    fn wind_dir_deg(&self) -> u32;
    fn wind_speed_kt(&self) -> u32;
    fn wind_crosswind_note(&self) -> &str {
        "3 kt R-Xwind Rwy 19"
    }
    fn altimeter_inhg(&self) -> f64;
    fn altimeter_hpa(&self) -> u32 {
        (self.altimeter_inhg() * 33.863_89).round() as u32
    }
    fn scenario_title(&self) -> &str {
        "Jackson Hole — Teton approach"
    }
    fn scenario_subtitle(&self) -> &str {
        "Trainer 180 · N180VF · Visual approach Rwy 19"
    }
    fn pause_clock_text(&self) -> &str {
        "16:42 LCL · 23:42Z"
    }
    fn coordinates_text(&self) -> &str {
        "43°39.2'N  110°43.8'W"
    }
    fn destination_icao_and_name(&self) -> &str {
        "KJAC · Jackson Hole"
    }
    fn destination_elev_ft(&self) -> i64 {
        6_451
    }
    fn destination_runway_label(&self) -> &str {
        "Runway 01 / 19"
    }
    fn destination_runway_length_ft(&self) -> i64 {
        6_300
    }
    fn destination_runway_width_ft(&self) -> i64 {
        150
    }
    fn destination_runway_surface(&self) -> &str {
        "Asphalt"
    }
    fn destination_tower_mhz(&self) -> &str {
        "118.075"
    }
    fn destination_atis_mhz(&self) -> &str {
        "125.100"
    }
    fn build_footer_version(&self) -> &str {
        "VectorFS 0.4.0 · Metal 3"
    }
}

/// Default KJAC Teton approach flight state matching `docs/design/mockups/02-pause-menu.html`.
#[derive(Clone, Debug)]
pub struct SampleFlightSummary {
    pub altitude_msl_ft: f64,
    pub altitude_agl_ft: f64,
    pub ias_kt: f64,
    pub heading_mag_deg: f64,
    pub track_true_deg: f64,
    pub fuel_gal: f64,
    pub endurance_hours: u32,
    pub endurance_minutes: u32,
    pub wind_dir_deg: u32,
    pub wind_speed_kt: u32,
    pub altimeter_inhg: f64,
}

impl Default for SampleFlightSummary {
    fn default() -> Self {
        Self {
            altitude_msl_ft: 7_340.0,
            altitude_agl_ft: 889.0,
            ias_kt: 108.0,
            heading_mag_deg: 194.0,
            track_true_deg: 196.0,
            fuel_gal: 36.4,
            endurance_hours: 3,
            endurance_minutes: 45,
            wind_dir_deg: 210,
            wind_speed_kt: 9,
            altimeter_inhg: 30.12,
        }
    }
}

impl FlightSummary for SampleFlightSummary {
    fn altitude_ft(&self) -> f64 {
        self.altitude_msl_ft
    }

    fn altitude_agl_ft(&self) -> f64 {
        self.altitude_agl_ft
    }

    fn airspeed_kt(&self) -> f64 {
        self.ias_kt
    }

    fn heading_mag_deg(&self) -> f64 {
        self.heading_mag_deg
    }

    fn track_true_deg(&self) -> f64 {
        self.track_true_deg
    }

    fn fuel_remaining_gal(&self) -> f64 {
        self.fuel_gal
    }

    fn endurance_hm(&self) -> (u32, u32) {
        (self.endurance_hours, self.endurance_minutes)
    }

    fn wind_dir_deg(&self) -> u32 {
        self.wind_dir_deg
    }

    fn wind_speed_kt(&self) -> u32 {
        self.wind_speed_kt
    }

    fn altimeter_inhg(&self) -> f64 {
        self.altimeter_inhg
    }
}

/// Actions emitted by the Pause Menu when a button is clicked or activated via keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseAction {
    ResumeFlight,
    RestartApproach,
    WeatherAndTime,
    SectionalMap,
    ControlsAndCalibration,
    EndFlightToHangar,
    QuitToDesktop,
}

impl PauseAction {
    pub const ALL: [Self; 7] = [
        Self::ResumeFlight,
        Self::RestartApproach,
        Self::WeatherAndTime,
        Self::SectionalMap,
        Self::ControlsAndCalibration,
        Self::EndFlightToHangar,
        Self::QuitToDesktop,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ResumeFlight => "Resume flight",
            Self::RestartApproach => "Restart from 5 nm final",
            Self::WeatherAndTime => "Weather & time",
            Self::SectionalMap => "Sectional map & navlog",
            Self::ControlsAndCalibration => "Controls & calibration",
            Self::EndFlightToHangar => "End flight — return to hangar",
            Self::QuitToDesktop => "Quit to desktop",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::ResumeFlight => "Return immediately to active cockpit control",
            Self::RestartApproach => "Reset on stabilized Rwy 19 glideslope at 7\u{202F}900 ft",
            Self::WeatherAndTime => "Adjust live METAR, wind layers, visibility, or local solar time",
            Self::SectionalMap => "Inspect KJAC airspace, frequencies, and terrain profile",
            Self::ControlsAndCalibration => "Response curves, axis deadzones, and peripheral bindings",
            Self::EndFlightToHangar => "Close current session and open free-flight setup",
            Self::QuitToDesktop => "Exit VectorFS",
        }
    }

    pub const fn shortcut_badge(self) -> &'static str {
        match self {
            Self::ResumeFlight => "Esc",
            Self::RestartApproach => "R",
            Self::WeatherAndTime => "W",
            Self::SectionalMap => "M",
            Self::ControlsAndCalibration => "C",
            Self::EndFlightToHangar => "O",
            Self::QuitToDesktop => "Q",
        }
    }

    pub const fn is_primary(self) -> bool {
        matches!(self, Self::ResumeFlight)
    }

    pub const fn is_danger(self) -> bool {
        matches!(self, Self::QuitToDesktop)
    }
}

/// Taffy-computed bounding boxes for the Pause Menu.
#[derive(Clone, Debug)]
pub struct PauseMenuLayout {
    pub viewport_rect: KurboRect,
    pub sheet_rect: KurboRect,
    pub header_rect: KurboRect,
    pub state_block_rect: KurboRect,
    pub state_cells: [KurboRect; 6],
    pub menu_list_rect: KurboRect,
    pub button_rects: [KurboRect; 7],
    pub divider_y: f64,
    pub footer_rect: KurboRect,
    pub airport_strip_rect: KurboRect,
    pub airport_cells: [KurboRect; 5],
}

impl PauseMenuLayout {
    /// Computes the Pause Menu layout for `(width, height)` using `taffy`.
    pub fn compute(width: u32, height: u32) -> Self {
        let vw = width.max(1) as f32;
        let vh = height.max(1) as f32;

        let mut tree: TaffyTree<()> = TaffyTree::new();

        // 1. Sheet Header (padding: 32px 32px 24px, content height ~64px -> total ~120px)
        let header_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(122.0) },
                padding: Rect {
                    left: length(tokens::SP_8),
                    right: length(tokens::SP_8),
                    top: length(tokens::SP_8),
                    bottom: length(tokens::SP_6),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy header node");

        // 2. Frozen Flight State Block (padding: 16px 32px, header + 3x2 grid)
        let mut state_cell_nodes = [NodeId::from(0usize); 6];
        for slot in &mut state_cell_nodes {
            *slot = tree
                .new_leaf(Style { size: Size { width: auto(), height: length(56.0) }, ..Default::default() })
                .expect("taffy state cell");
        }

        let state_grid_node = tree
            .new_with_children(
                Style {
                    display: Display::Grid,
                    size: Size { width: percent(1.0), height: auto() },
                    grid_template_columns: vec![fr(1.0), fr(1.0), fr(1.0)],
                    grid_template_rows: vec![auto(), auto()],
                    gap: Size { width: length(tokens::SP_4), height: length(tokens::SP_3) },
                    margin: Rect { left: zero(), right: zero(), top: length(31.0), bottom: zero() },
                    ..Default::default()
                },
                &state_cell_nodes,
            )
            .expect("taffy state grid");

        let state_block_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    padding: Rect {
                        left: length(tokens::SP_8),
                        right: length(tokens::SP_8),
                        top: length(tokens::SP_4),
                        bottom: length(tokens::SP_4),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                &[state_grid_node],
            )
            .expect("taffy state block");

        // 3. Menu Action List (padding: 24px 32px, flex_grow: 1.0, gap: 8px)
        let menu_section_hdr = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(23.0) },
                margin: Rect { left: zero(), right: zero(), top: zero(), bottom: length(tokens::SP_1) },
                ..Default::default()
            })
            .expect("taffy menu section header");

        let mut button_nodes = [NodeId::from(0usize); 7];
        for slot in &mut button_nodes {
            *slot = tree
                .new_leaf(Style {
                    size: Size { width: percent(1.0), height: length(60.0) },
                    padding: Rect {
                        left: length(tokens::SP_4),
                        right: length(tokens::SP_4),
                        top: length(tokens::SP_3),
                        bottom: length(tokens::SP_3),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .expect("taffy button node");
        }

        let divider_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(1.0) },
                margin: Rect {
                    left: zero(),
                    right: zero(),
                    top: length(tokens::SP_2),
                    bottom: length(tokens::SP_1),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy divider node");

        let menu_children = [
            menu_section_hdr,
            button_nodes[0],
            button_nodes[1],
            button_nodes[2],
            button_nodes[3],
            button_nodes[4],
            divider_node,
            button_nodes[5],
            button_nodes[6],
        ];
        let menu_list_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    gap: Size { width: zero(), height: length(tokens::SP_2) },
                    padding: Rect {
                        left: length(tokens::SP_8),
                        right: length(tokens::SP_8),
                        top: length(tokens::SP_6),
                        bottom: length(tokens::SP_6),
                    },
                    ..Default::default()
                },
                &menu_children,
            )
            .expect("taffy menu list");

        // 4. Sheet Footer (padding: 16px 32px)
        let footer_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(49.0) },
                padding: Rect {
                    left: length(tokens::SP_8),
                    right: length(tokens::SP_8),
                    top: length(tokens::SP_4),
                    bottom: length(tokens::SP_4),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy footer node");

        let sheet_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: length(tokens::PAUSE_SHEET_WIDTH), height: percent(1.0) },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                &[header_node, state_block_node, menu_list_node, footer_node],
            )
            .expect("taffy sheet node");

        // 5. Bottom-right Destination Airport Briefing Strip (5 cells)
        let cell_widths = [182.0_f32, 128.0, 198.0, 132.0, 132.0];
        let mut airport_cell_nodes = [NodeId::from(0usize); 5];
        for (i, slot) in airport_cell_nodes.iter_mut().enumerate() {
            *slot = tree
                .new_leaf(Style {
                    size: Size { width: length(cell_widths[i]), height: length(58.0) },
                    padding: Rect {
                        left: length(tokens::SP_4),
                        right: length(tokens::SP_4),
                        top: length(tokens::SP_3),
                        bottom: length(tokens::SP_3),
                    },
                    ..Default::default()
                })
                .expect("taffy airport cell");
        }

        let airport_strip_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    position: Position::Absolute,
                    inset: Rect {
                        left: auto(),
                        right: length(tokens::SP_8),
                        top: auto(),
                        bottom: length(tokens::SP_8),
                    },
                    ..Default::default()
                },
                &airport_cell_nodes,
            )
            .expect("taffy airport strip");

        let root_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    size: Size { width: length(vw), height: length(vh) },
                    ..Default::default()
                },
                &[sheet_node, airport_strip_node],
            )
            .expect("taffy root node");

        tree.compute_layout(
            root_node,
            Size { width: AvailableSpace::Definite(vw), height: AvailableSpace::Definite(vh) },
        )
        .expect("taffy compute_layout");

        let sheet_rect = node_rect(&tree, sheet_node, 0.0, 0.0);
        let header_rect = node_rect(&tree, header_node, sheet_rect.x0, sheet_rect.y0);
        let state_block_rect = node_rect(&tree, state_block_node, sheet_rect.x0, sheet_rect.y0);
        let state_grid_rect = node_rect(&tree, state_grid_node, state_block_rect.x0, state_block_rect.y0);
        let state_cells =
            state_cell_nodes.map(|id| node_rect(&tree, id, state_grid_rect.x0, state_grid_rect.y0));

        let menu_list_rect = node_rect(&tree, menu_list_node, sheet_rect.x0, sheet_rect.y0);
        let button_rects = button_nodes.map(|id| node_rect(&tree, id, menu_list_rect.x0, menu_list_rect.y0));
        let divider_rect = node_rect(&tree, divider_node, menu_list_rect.x0, menu_list_rect.y0);
        let footer_rect = node_rect(&tree, footer_node, sheet_rect.x0, sheet_rect.y0);

        let airport_strip_rect = node_rect(&tree, airport_strip_node, 0.0, 0.0);
        let airport_cells =
            airport_cell_nodes.map(|id| node_rect(&tree, id, airport_strip_rect.x0, airport_strip_rect.y0));

        Self {
            viewport_rect: KurboRect::new(0.0, 0.0, f64::from(vw), f64::from(vh)),
            sheet_rect,
            header_rect,
            state_block_rect,
            state_cells,
            menu_list_rect,
            button_rects,
            divider_y: divider_rect.y0,
            footer_rect,
            airport_strip_rect,
            airport_cells,
        }
    }
}

fn node_rect(tree: &TaffyTree<()>, node: NodeId, parent_x: f64, parent_y: f64) -> KurboRect {
    let layout = tree.layout(node).expect("valid taffy node");
    let x0 = parent_x + f64::from(layout.location.x);
    let y0 = parent_y + f64::from(layout.location.y);
    let x1 = x0 + f64::from(layout.size.width);
    let y1 = y0 + f64::from(layout.size.height);
    KurboRect::new(x0, y0, x1, y1)
}

/// Interactive Pause Menu controller and renderer.
pub struct PauseMenu {
    pub visible: bool,
    focused_index: usize,
    hovered_index: Option<usize>,
    cursor_position: Option<(f64, f64)>,
    modifiers: ModifiersState,
    cached_size: (u32, u32),
    cached_layout: PauseMenuLayout,
}

impl Default for PauseMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl PauseMenu {
    pub fn new() -> Self {
        let initial_size = (1920, 1080);
        Self {
            visible: true,
            focused_index: 0,
            hovered_index: None,
            cursor_position: None,
            modifiers: ModifiersState::empty(),
            cached_size: initial_size,
            cached_layout: PauseMenuLayout::compute(initial_size.0, initial_size.1),
        }
    }

    pub fn focused_index(&self) -> usize {
        self.focused_index
    }

    pub fn focused_action(&self) -> PauseAction {
        PauseAction::ALL[self.focused_index]
    }

    pub fn hovered_index(&self) -> Option<usize> {
        self.hovered_index
    }

    pub fn set_focused_index(&mut self, index: usize) {
        self.focused_index = index.min(PauseAction::ALL.len() - 1);
    }

    /// Ensures the cached Taffy layout matches `(width, height)` and returns it.
    pub fn ensure_layout(&mut self, width: u32, height: u32) -> &PauseMenuLayout {
        let size = (width.max(1), height.max(1));
        if self.cached_size != size {
            self.cached_size = size;
            self.cached_layout = PauseMenuLayout::compute(size.0, size.1);
            if let Some((cx, cy)) = self.cursor_position {
                self.hovered_index = Self::hit_test_rects(&self.cached_layout.button_rects, cx, cy);
            }
        }
        &self.cached_layout
    }

    /// Hit-tests `(x, y)` in logical/physical viewport pixels against the 7 menu buttons.
    pub fn hit_test(&self, x: f64, y: f64) -> Option<PauseAction> {
        Self::hit_test_rects(&self.cached_layout.button_rects, x, y).map(|idx| PauseAction::ALL[idx])
    }

    fn hit_test_rects(rects: &[KurboRect; 7], x: f64, y: f64) -> Option<usize> {
        rects.iter().position(|r| x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1)
    }

    /// Cycles keyboard focus forward (`Tab` / `ArrowDown`).
    pub fn focus_next(&mut self) {
        self.focused_index = (self.focused_index + 1) % PauseAction::ALL.len();
    }

    /// Cycles keyboard focus backward (`Shift+Tab` / `ArrowUp`).
    pub fn focus_prev(&mut self) {
        self.focused_index = (self.focused_index + PauseAction::ALL.len() - 1) % PauseAction::ALL.len();
    }

    /// Processes a `winit::event::WindowEvent`, updating hover/focus state and returning both
    /// `(visual_state_changed, triggered_action)`.
    pub fn handle_window_event(&mut self, event: &WindowEvent) -> (bool, Option<PauseAction>) {
        if !self.visible {
            if let WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(KeyCode::Escape),
                        state: ElementState::Pressed,
                        repeat: false,
                        ..
                    },
                ..
            } = event
            {
                self.visible = true;
                self.focused_index = 0;
                return (true, None);
            }
            return (false, None);
        }

        match event {
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
                (false, None)
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x, position.y);
                self.cursor_position = Some((x, y));
                let next_hover = Self::hit_test_rects(&self.cached_layout.button_rects, x, y);
                let changed = next_hover != self.hovered_index;
                self.hovered_index = next_hover;
                (changed, None)
            }
            WindowEvent::CursorLeft { .. } => {
                let changed = self.hovered_index.is_some();
                self.cursor_position = None;
                self.hovered_index = None;
                (changed, None)
            }
            WindowEvent::MouseInput { button: MouseButton::Left, state: ElementState::Pressed, .. } => {
                if let Some(idx) = self.hovered_index {
                    self.focused_index = idx;
                    let action = PauseAction::ALL[idx];
                    (true, Some(action))
                } else {
                    (false, None)
                }
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state: ElementState::Pressed, .. },
                ..
            } => match code {
                KeyCode::Tab => {
                    if self.modifiers.shift_key() {
                        self.focus_prev();
                    } else {
                        self.focus_next();
                    }
                    (true, None)
                }
                KeyCode::ArrowDown => {
                    self.focus_next();
                    (true, None)
                }
                KeyCode::ArrowUp => {
                    self.focus_prev();
                    (true, None)
                }
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                    (false, Some(self.focused_action()))
                }
                KeyCode::Escape => {
                    self.focused_index = 0;
                    (true, Some(PauseAction::ResumeFlight))
                }
                KeyCode::KeyR => {
                    self.focused_index = 1;
                    (true, Some(PauseAction::RestartApproach))
                }
                KeyCode::KeyW => {
                    self.focused_index = 2;
                    (true, Some(PauseAction::WeatherAndTime))
                }
                KeyCode::KeyM => {
                    self.focused_index = 3;
                    (true, Some(PauseAction::SectionalMap))
                }
                KeyCode::KeyC => {
                    self.focused_index = 4;
                    (true, Some(PauseAction::ControlsAndCalibration))
                }
                KeyCode::KeyO => {
                    self.focused_index = 5;
                    (true, Some(PauseAction::EndFlightToHangar))
                }
                KeyCode::KeyQ => {
                    self.focused_index = 6;
                    (true, Some(PauseAction::QuitToDesktop))
                }
                _ => (false, None),
            },
            _ => (false, None),
        }
    }

    /// Encodes the entire Pause Menu into `scene` for `(width, height)` and `summary`.
    pub fn build_scene(
        &mut self,
        scene: &mut Scene,
        fonts: &mut UiFonts,
        summary: &dyn FlightSummary,
        width: u32,
        height: u32,
    ) {
        scene.reset();
        if !self.visible {
            return;
        }

        let focused_index = self.focused_index;
        let hovered_index = self.hovered_index;
        let layout = self.ensure_layout(width, height).clone();

        // 1. Flat matte scrim over live paused viewport (no blur, no glassmorphism)
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SCRIM, None, &layout.viewport_rect);

        // 2. Left-docked printed flight-manual sheet (`--paper-0`) + right border (`--paper-rule-strong`)
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &layout.sheet_rect);
        draw_hline(
            scene,
            layout.header_rect.x0,
            layout.header_rect.x1,
            layout.header_rect.y1 - 0.75,
            tokens::STROKE_STRONG,
            tokens::INK_0,
        );

        // 2a. Sheet Header content
        let hdr_pad_x = f64::from(tokens::SP_8);
        let hdr_top_y = layout.header_rect.y0 + f64::from(tokens::SP_8);
        fonts.draw_text(
            scene,
            "Flight paused",
            layout.header_rect.x0 + hdr_pad_x,
            hdr_top_y,
            TextSpec::ui(tokens::TYPE_13, 600, tokens::INK_1),
            None,
        );
        fonts.draw_text_right(
            scene,
            summary.pause_clock_text(),
            layout.header_rect.x1 - hdr_pad_x,
            hdr_top_y + 1.0,
            TextSpec::data(tokens::TYPE_12, 400, tokens::INK_1),
        );
        fonts.draw_text(
            scene,
            summary.scenario_title(),
            layout.header_rect.x0 + hdr_pad_x,
            hdr_top_y + 24.0,
            TextSpec::ui(tokens::TYPE_24, 600, tokens::INK_0)
                .with_line_height(1.15)
                .with_letter_spacing(-0.24),
            Some(tokens::PAUSE_SHEET_WIDTH - 2.0 * tokens::SP_8),
        );
        fonts.draw_text(
            scene,
            summary.scenario_subtitle(),
            layout.header_rect.x0 + hdr_pad_x,
            hdr_top_y + 56.0,
            TextSpec::ui(tokens::TYPE_13, 400, tokens::INK_1),
            Some(tokens::PAUSE_SHEET_WIDTH - 2.0 * tokens::SP_8),
        );

        // 2b. Frozen Flight State Block (`--paper-1`)
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &layout.state_block_rect);
        draw_hline(
            scene,
            layout.state_block_rect.x0,
            layout.state_block_rect.x1,
            layout.state_block_rect.y1 - 0.5,
            tokens::HAIRLINE,
            tokens::PAPER_RULE,
        );

        let sb_left = layout.state_block_rect.x0 + f64::from(tokens::SP_8);
        let sb_right = layout.state_block_rect.x1 - f64::from(tokens::SP_8);
        let sb_top = layout.state_block_rect.y0 + f64::from(tokens::SP_4);
        fonts.draw_text(
            scene,
            "Aircraft state at pause",
            sb_left,
            sb_top,
            TextSpec::ui(tokens::TYPE_12, 600, tokens::INK_1),
            None,
        );
        fonts.draw_text_right(
            scene,
            summary.coordinates_text(),
            sb_right,
            sb_top + 1.0,
            TextSpec::data(tokens::TYPE_11, 400, tokens::INK_2),
        );
        draw_hline(scene, sb_left, sb_right, sb_top + 19.5, tokens::HAIRLINE, tokens::PAPER_RULE);

        let alt_msl = format_thin_grouped_int(summary.altitude_ft().round() as i64);
        let alt_agl = format!("{} ft AGL", format_thin_grouped_int(summary.altitude_agl_ft().round() as i64));
        let ias_str = format!("{}", summary.airspeed_kt().round() as i64);
        let hdg_str = format!("{:03.0}°", summary.heading_mag_deg());
        let trk_str = format!("TRK {:03.0}°T", summary.track_true_deg());
        let fuel_str = format!("{:.1}", summary.fuel_remaining_gal());
        let (end_h, end_m) = summary.endurance_hm();
        let endur_str = format!("{end_h:02} h {end_m:02} m endur.");
        let wind_dir_str = format!("{:03}°", summary.wind_dir_deg());
        let wind_spd_unit = format!("/ {:02} kt", summary.wind_speed_kt());
        let altim_inhg = format!("{:.2}", summary.altimeter_inhg());
        let altim_hpa = format!("{} hPa", format_thin_grouped_int(i64::from(summary.altimeter_hpa())));

        let cells_data: [(&str, &str, &str, &str); 6] = [
            ("Altitude", &alt_msl, "ft", &alt_agl),
            ("Airspeed", &ias_str, "kt", summary.airspeed_regime()),
            ("Heading / Track", &hdg_str, "M", &trk_str),
            ("Fuel remaining", &fuel_str, "gal", &endur_str),
            ("Surface wind", &wind_dir_str, &wind_spd_unit, summary.wind_crosswind_note()),
            ("Altimeter", &altim_inhg, "inHg", &altim_hpa),
        ];

        for (cell_rect, (label, val, unit, sub)) in layout.state_cells.iter().zip(cells_data.iter()) {
            fonts.draw_text(
                scene,
                label,
                cell_rect.x0,
                cell_rect.y0,
                TextSpec::ui(tokens::TYPE_11, 500, tokens::INK_2),
                None,
            );
            fonts.draw_value_with_unit(
                scene,
                (val, TextSpec::data(tokens::TYPE_18, 700, tokens::INK_0).with_line_height(1.1)),
                (unit, TextSpec::ui(tokens::TYPE_11, 400, tokens::INK_2)),
                (cell_rect.x0, cell_rect.y0 + 16.0),
                3.0,
            );
            fonts.draw_text(
                scene,
                sub,
                cell_rect.x0,
                cell_rect.y0 + 39.0,
                TextSpec::data(tokens::TYPE_11, 400, tokens::INK_2),
                None,
            );
        }

        // 2c. Menu Action List
        let ml_left = layout.menu_list_rect.x0 + f64::from(tokens::SP_8);
        let ml_right = layout.menu_list_rect.x1 - f64::from(tokens::SP_8);
        let ml_top = layout.menu_list_rect.y0 + f64::from(tokens::SP_6);
        fonts.draw_text(
            scene,
            "Flight actions",
            ml_left,
            ml_top,
            TextSpec::ui(tokens::TYPE_12, 600, tokens::INK_1),
            None,
        );
        fonts.draw_text_right(
            scene,
            "6 items",
            ml_right,
            ml_top + 1.0,
            TextSpec::ui(tokens::TYPE_11, 400, tokens::INK_2),
        );
        draw_hline(scene, ml_left, ml_right, ml_top + 19.5, tokens::HAIRLINE, tokens::PAPER_RULE);

        for (idx, action) in PauseAction::ALL.iter().copied().enumerate() {
            let btn_rect = layout.button_rects[idx];
            let is_focused = focused_index == idx;
            let is_hovered = hovered_index == Some(idx);
            let is_active = is_focused || is_hovered;

            let (fill_color, border_color, label_color, sub_color) = if action.is_primary() {
                (tokens::SIGN_YELLOW, tokens::INK_0, tokens::SIGN_YELLOW_INK, tokens::INK_0)
            } else if action.is_danger() {
                let bg = if is_active { tokens::PAPER_2 } else { tokens::PAPER_0 };
                let bdr = if is_active { tokens::AVIONICS_RED } else { tokens::PAPER_RULE };
                (bg, bdr, tokens::AVIONICS_RED, tokens::INK_2)
            } else if is_active {
                (tokens::PAPER_2, tokens::INK_0, tokens::INK_0, tokens::INK_2)
            } else {
                (tokens::PAPER_0, tokens::PAPER_RULE, tokens::INK_0, tokens::INK_2)
            };

            // High-contrast 3 px `--sign-yellow` focus outline (`outline-offset: 2px`)
            if is_focused {
                let ring_rect = btn_rect.inflate(3.5, 3.5);
                let ring_rrect = RoundedRect::from_rect(ring_rect, tokens::RADIUS_SM + 2.0);
                scene.stroke(
                    &Stroke::new(tokens::FOCUS_OUTLINE_WIDTH),
                    Affine::IDENTITY,
                    tokens::SIGN_YELLOW,
                    None,
                    &ring_rrect,
                );
            }

            let btn_rrect = RoundedRect::from_rect(btn_rect, tokens::RADIUS_SM);
            scene.fill(Fill::NonZero, Affine::IDENTITY, fill_color, None, &btn_rrect);
            let inset_rrect = RoundedRect::from_rect(btn_rect.inset(0.5), tokens::RADIUS_SM);
            scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, border_color, None, &inset_rrect);

            let text_x = btn_rect.x0 + f64::from(tokens::SP_4);
            let text_y = btn_rect.y0 + f64::from(tokens::SP_3);
            fonts.draw_text(
                scene,
                action.label(),
                text_x,
                text_y,
                TextSpec::ui(tokens::TYPE_15, 600, label_color).with_line_height(1.2),
                None,
            );
            fonts.draw_text(
                scene,
                action.subtitle(),
                text_x,
                text_y + 20.0,
                TextSpec::ui(tokens::TYPE_12, 400, sub_color).with_line_height(1.2),
                None,
            );

            // UI v2 Rule #4: `.kbd` hints on menu rows are hidden at rest and revealed only on
            // `:hover` or `:focus-visible`.
            if is_active {
                draw_kbd_badge(
                    scene,
                    fonts,
                    action.shortcut_badge(),
                    btn_rect.x1 - f64::from(tokens::SP_4),
                    (btn_rect.y0 + btn_rect.y1) * 0.5,
                    action.is_primary(),
                );
            }
        }

        draw_hline(scene, ml_left, ml_right, layout.divider_y + 0.5, tokens::HAIRLINE, tokens::PAPER_RULE);

        // 2d. Sheet Footer (`--paper-1`)
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &layout.footer_rect);
        draw_hline(
            scene,
            layout.footer_rect.x0,
            layout.footer_rect.x1,
            layout.footer_rect.y0 + 0.5,
            tokens::HAIRLINE,
            tokens::PAPER_RULE,
        );
        let ftr_y = layout.footer_rect.y0 + f64::from(tokens::SP_4);
        fonts.draw_text(
            scene,
            "Esc Resume  ·  ↑↓ Select  ·  Enter Activate",
            layout.footer_rect.x0 + f64::from(tokens::SP_8),
            ftr_y,
            TextSpec::ui(tokens::TYPE_12, 400, tokens::INK_2),
            None,
        );
        fonts.draw_text_right(
            scene,
            summary.build_footer_version(),
            layout.footer_rect.x1 - f64::from(tokens::SP_8),
            ftr_y + 1.0,
            TextSpec::data(tokens::TYPE_11, 400, tokens::INK_2),
        );

        // Outer sheet right edge hairline (`--paper-rule-strong`)
        draw_vline(
            scene,
            layout.sheet_rect.x1 - 0.5,
            layout.sheet_rect.y0,
            layout.sheet_rect.y1,
            tokens::HAIRLINE,
            tokens::PAPER_RULE_STRONG,
        );

        // 3. Bottom-Right Destination Airport Briefing Strip (`--slate-0`)
        let strip_rrect = RoundedRect::from_rect(layout.airport_strip_rect, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SLATE_0, None, &strip_rrect);

        let elev_str = format!("{} ft MSL", format_thin_grouped_int(summary.destination_elev_ft()));
        let rwy_str = format!(
            "{} × {} ft · {}",
            format_thin_grouped_int(summary.destination_runway_length_ft()),
            format_thin_grouped_int(summary.destination_runway_width_ft()),
            summary.destination_runway_surface()
        );

        for (idx, cell) in layout.airport_cells.iter().enumerate() {
            if idx > 0 {
                draw_vline(
                    scene,
                    cell.x0 + 0.5,
                    layout.airport_strip_rect.y0,
                    layout.airport_strip_rect.y1,
                    tokens::HAIRLINE,
                    tokens::SLATE_RULE,
                );
            }
            let cx = cell.x0 + f64::from(tokens::SP_4);
            let cy = cell.y0 + f64::from(tokens::SP_3);
            let lbl_spec = TextSpec::ui(tokens::TYPE_11, 500, tokens::CHALK_2);
            let val_spec = TextSpec::data(tokens::TYPE_13, 700, tokens::CHALK_0);

            match idx {
                0 => {
                    fonts.draw_text(scene, "Destination", cx, cy, lbl_spec, None);
                    fonts.draw_text(
                        scene,
                        summary.destination_icao_and_name(),
                        cx,
                        cy + 18.0,
                        val_spec,
                        None,
                    );
                }
                1 => {
                    fonts.draw_text(scene, "Field elev", cx, cy, lbl_spec, None);
                    fonts.draw_text(scene, &elev_str, cx, cy + 18.0, val_spec, None);
                }
                2 => {
                    fonts.draw_text(scene, summary.destination_runway_label(), cx, cy, lbl_spec, None);
                    fonts.draw_text(scene, &rwy_str, cx, cy + 18.0, val_spec, None);
                }
                3 => {
                    fonts.draw_text(scene, "Tower", cx, cy, lbl_spec, None);
                    fonts.draw_value_with_unit(
                        scene,
                        (summary.destination_tower_mhz(), val_spec),
                        ("MHz", TextSpec::ui(tokens::TYPE_11, 400, tokens::CHALK_2)),
                        (cx, cy + 18.0),
                        4.0,
                    );
                }
                _ => {
                    fonts.draw_text(scene, "ATIS", cx, cy, lbl_spec, None);
                    fonts.draw_value_with_unit(
                        scene,
                        (summary.destination_atis_mhz(), val_spec),
                        ("MHz", TextSpec::ui(tokens::TYPE_11, 400, tokens::CHALK_2)),
                        (cx, cy + 18.0),
                        4.0,
                    );
                }
            }
        }

        let strip_inset = RoundedRect::from_rect(layout.airport_strip_rect.inset(0.5), tokens::RADIUS_SM);
        scene.stroke(
            &Stroke::new(tokens::HAIRLINE),
            Affine::IDENTITY,
            tokens::SLATE_RULE_STRONG,
            None,
            &strip_inset,
        );
    }
}

fn draw_kbd_badge(
    scene: &mut Scene,
    fonts: &mut UiFonts,
    text: &str,
    right_x: f64,
    center_y: f64,
    dark: bool,
) {
    let (bg, border, fg) = if dark {
        (tokens::KBD_DARK_BG, tokens::INK_0, tokens::CHALK_0)
    } else {
        (tokens::PAPER_1, tokens::PAPER_RULE, tokens::INK_1)
    };
    let spec = TextSpec::mono(tokens::TYPE_11, 400, fg);
    let layout = fonts.shape(text, spec, None);
    let text_w = f64::from(layout.width());
    let text_h = f64::from(layout.height());

    let pad_x = 6.0;
    let badge_w = (text_w + 2.0 * pad_x).max(22.0);
    let badge_h = 20.0;
    let rect = KurboRect::new(right_x - badge_w, center_y - badge_h * 0.5, right_x, center_y + badge_h * 0.5);
    let rrect = RoundedRect::from_rect(rect, tokens::RADIUS_SM);
    scene.fill(Fill::NonZero, Affine::IDENTITY, bg, None, &rrect);
    scene.stroke(
        &Stroke::new(tokens::HAIRLINE),
        Affine::IDENTITY,
        border,
        None,
        &RoundedRect::from_rect(rect.inset(0.5), tokens::RADIUS_SM),
    );
    crate::fonts::draw_layout(
        scene,
        &layout,
        rect.x0 + (badge_w - text_w) * 0.5,
        rect.y0 + (badge_h - text_h) * 0.5,
    );
}

fn draw_hline(scene: &mut Scene, x0: f64, x1: f64, y: f64, width: f64, color: vello::peniko::Color) {
    scene.stroke(&Stroke::new(width), Affine::IDENTITY, color, None, &KurboLine::new((x0, y), (x1, y)));
}

fn draw_vline(scene: &mut Scene, x: f64, y0: f64, y1: f64, width: f64, color: vello::peniko::Color) {
    scene.stroke(&Stroke::new(width), Affine::IDENTITY, color, None, &KurboLine::new((x, y0), (x, y1)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;

    #[test]
    fn taffy_layout_positions_sheet_and_seven_buttons() {
        let layout = PauseMenuLayout::compute(1920, 1080);
        assert_eq!(layout.sheet_rect.width(), f64::from(tokens::PAUSE_SHEET_WIDTH));
        assert_eq!(layout.sheet_rect.height(), 1080.0);

        for i in 0..7 {
            let r = layout.button_rects[i];
            assert!(r.width() > 400.0 && r.height() >= 58.0);
            if i > 0 {
                assert!(r.y0 > layout.button_rects[i - 1].y1);
            }
        }
        // Divider lies between button 4 ("Controls & calibration") and button 5 ("End flight")
        assert!(layout.divider_y > layout.button_rects[4].y1);
        assert!(layout.divider_y < layout.button_rects[5].y0);
    }

    #[test]
    fn hit_testing_and_keyboard_navigation_work() {
        let mut menu = PauseMenu::new();
        let layout = menu.ensure_layout(1920, 1080).clone();

        // Initially focused on ResumeFlight (index 0)
        assert_eq!(menu.focused_action(), PauseAction::ResumeFlight);

        // Tab cycles through all 7 items and wraps around
        for expected in PauseAction::ALL.iter().skip(1) {
            menu.focus_next();
            assert_eq!(menu.focused_action(), *expected);
        }
        menu.focus_next();
        assert_eq!(menu.focused_action(), PauseAction::ResumeFlight);

        // Shift+Tab / focus_prev wraps to QuitToDesktop
        menu.focus_prev();
        assert_eq!(menu.focused_action(), PauseAction::QuitToDesktop);

        // Hit-test center of each button rect
        for (idx, rect) in layout.button_rects.iter().enumerate() {
            let cx = (rect.x0 + rect.x1) * 0.5;
            let cy = (rect.y0 + rect.y1) * 0.5;
            assert_eq!(menu.hit_test(cx, cy), Some(PauseAction::ALL[idx]));

            let (changed, action) = menu.handle_window_event(&WindowEvent::CursorMoved {
                device_id: winit::event::DeviceId::dummy(),
                position: PhysicalPosition::new(cx, cy),
            });
            assert!(changed);
            assert!(action.is_none());
            assert_eq!(menu.hovered_index(), Some(idx));
        }

        // Clicking hovered button triggers its action
        let (_, triggered) = menu.handle_window_event(&WindowEvent::MouseInput {
            device_id: winit::event::DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        });
        assert_eq!(triggered, Some(PauseAction::QuitToDesktop));
    }
}
