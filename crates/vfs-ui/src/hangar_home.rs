//! Hangar & Home screen matching `docs/design/mockups/04-hangar-home.html` and `docs/design/ui.md` §5.4.
//!
//! Renders over the live 3D hangar viewport with:
//! - Left POH binder navigation sheet (`472 px` wide, `32 px` inset, `2 px` `INK_0` frame).
//! - Quick flight-release card (`Ready to fly` -> `Fly now`).
//! - Primary and secondary simulator navigation stacks (`7` total actions including `Fly now` and `Quit`).
//! - Bottom-right POH operating specification plaque (`820 px` wide, 5 genuine handbook columns).

use taffy::prelude::*;
use vello::Scene;
use vello::kurbo::{Affine, Line as KurboLine, Rect as KurboRect, RoundedRect, Stroke};
use vello::peniko::Fill;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use crate::fonts::{TextSpec, UiFonts};
use crate::tokens;

/// Actions emitted by the Hangar & Home screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HangarAction {
    FlyNow,
    PlanFlightOnMap,
    WeightFuelAndPreflight,
    TrafficPatternsAndApproaches,
    ControlsAxesAndCalibration,
    GraphicsAudioAndScenery,
    QuitToDesktop,
    DismissNotice,
}

impl HangarAction {
    pub const ALL: [Self; 7] = [
        Self::FlyNow,
        Self::PlanFlightOnMap,
        Self::WeightFuelAndPreflight,
        Self::TrafficPatternsAndApproaches,
        Self::ControlsAxesAndCalibration,
        Self::GraphicsAudioAndScenery,
        Self::QuitToDesktop,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::FlyNow => "Fly now",
            Self::PlanFlightOnMap => "Plan flight on sectional map",
            Self::WeightFuelAndPreflight => "Weight, fuel & preflight state",
            Self::TrafficPatternsAndApproaches => "Traffic patterns & approaches",
            Self::ControlsAxesAndCalibration => "Controls, axes & calibration",
            Self::GraphicsAudioAndScenery => "Graphics, audio & scenery cache",
            Self::QuitToDesktop => "Quit to desktop",
            Self::DismissNotice => "Dismiss",
        }
    }

    pub const fn shortcut_badge(self) -> &'static str {
        match self {
            Self::FlyNow => "Enter",
            Self::PlanFlightOnMap => "M",
            Self::WeightFuelAndPreflight => "W",
            Self::TrafficPatternsAndApproaches => "T",
            Self::ControlsAxesAndCalibration => "C",
            Self::GraphicsAudioAndScenery => "O",
            Self::QuitToDesktop => {
                if cfg!(target_os = "macos") {
                    "⌘Q"
                } else {
                    "Ctrl+Q"
                }
            }
            Self::DismissNotice => "",
        }
    }
}

/// Taffy-computed logical-pixel bounding boxes for the Hangar & Home screen.
#[derive(Clone, Debug)]
pub struct HangarHomeLayout {
    pub viewport_rect: KurboRect,
    pub compact_vertical: bool,
    pub sheet_rect: KurboRect,
    pub brand_head_rect: KurboRect,
    pub release_card_rect: KurboRect,
    pub button_rects: [KurboRect; 7],
    pub footer_rect: KurboRect,
    pub plaque_visible: bool,
    pub plaque_rect: KurboRect,
    pub plaque_head_rect: KurboRect,
    pub plaque_livery_rect: KurboRect,
    pub plaque_spec_rects: [KurboRect; 5],
}

impl HangarHomeLayout {
    /// Computes the Hangar & Home layout for `(width, height)` in logical pixels via `taffy`.
    pub fn compute(width: u32, height: u32) -> Self {
        let vw = width.max(1) as f32;
        let vh = height.max(1) as f32;
        let compact_vertical = vh < 900.0;

        let margin = if compact_vertical { tokens::SP_4 } else { tokens::SP_8 };
        let sheet_w = if vw < 1200.0 { 420.0_f32 } else { 472.0_f32 };
        let pad_x = if vw < 1200.0 { tokens::SP_6 } else { tokens::SP_8 };
        let pad_top = if compact_vertical { tokens::SP_4 } else { tokens::SP_8 };
        let pad_bot = if compact_vertical { tokens::SP_4 } else { tokens::SP_6 };
        let btn_h = if compact_vertical { 38.0_f32 } else { 44.0_f32 };
        let btn_gap = if compact_vertical { tokens::SP_2 } else { tokens::SP_3 };
        let section_gap = if compact_vertical { tokens::SP_3 } else { tokens::SP_6 };

        let mut tree: TaffyTree<()> = TaffyTree::new();

        let brand_head_node = tree
            .new_leaf(Style {
                size: Size {
                    width: percent(1.0),
                    height: length(if compact_vertical { 40.0 } else { 52.0 }),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy brand head");

        let fly_now_btn_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(btn_h) },
                margin: Rect {
                    left: zero(),
                    right: zero(),
                    top: length(if compact_vertical { 52.0 } else { 74.0 }),
                    bottom: zero(),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy fly now button");

        let release_card_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    padding: Rect {
                        left: length(tokens::SP_4),
                        right: length(tokens::SP_4),
                        top: length(if compact_vertical { tokens::SP_3 } else { tokens::SP_4 }),
                        bottom: length(if compact_vertical { tokens::SP_3 } else { tokens::SP_4 }),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                &[fly_now_btn_node],
            )
            .expect("taffy release card");

        let mut nav_btn_nodes = [NodeId::from(0usize); 5];
        for slot in &mut nav_btn_nodes {
            *slot = tree
                .new_leaf(Style {
                    size: Size { width: percent(1.0), height: length(btn_h) },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .expect("taffy nav button");
        }

        let nav_stack_1 = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    gap: Size { width: zero(), height: length(btn_gap) },
                    ..Default::default()
                },
                &nav_btn_nodes[0..3],
            )
            .expect("taffy nav stack 1");

        let nav_stack_2 = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    gap: Size { width: zero(), height: length(btn_gap) },
                    ..Default::default()
                },
                &nav_btn_nodes[3..5],
            )
            .expect("taffy nav stack 2");

        let nav_groups_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    gap: Size { width: zero(), height: length(section_gap) },
                    ..Default::default()
                },
                &[nav_stack_1, nav_stack_2],
            )
            .expect("taffy nav groups");

        let home_top_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    gap: Size { width: zero(), height: length(section_gap) },
                    ..Default::default()
                },
                &[brand_head_node, release_card_node, nav_groups_node],
            )
            .expect("taffy home top");

        let quit_btn_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(btn_h) },
                margin: Rect {
                    left: zero(),
                    right: zero(),
                    top: length(if compact_vertical { 36.0 } else { 46.0 }),
                    bottom: zero(),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy quit button");

        let footer_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    padding: Rect {
                        left: zero(),
                        right: zero(),
                        top: length(if compact_vertical { tokens::SP_2 } else { tokens::SP_4 }),
                        bottom: zero(),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                &[quit_btn_node],
            )
            .expect("taffy home footer");

        let sheet_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SPACE_BETWEEN,
                    position: Position::Absolute,
                    inset: Rect {
                        left: length(margin),
                        right: auto(),
                        top: length(margin),
                        bottom: length(margin),
                    },
                    size: Size { width: length(sheet_w), height: auto() },
                    padding: Rect {
                        left: length(pad_x),
                        right: length(pad_x),
                        top: length(pad_top),
                        bottom: length(pad_bot),
                    },
                    ..Default::default()
                },
                &[home_top_node, footer_node],
            )
            .expect("taffy home sheet");

        // Bottom-right POH operating plaque (`820 px` max width, responsive down to `520 px`)
        let avail_plaque_w = vw - (margin + sheet_w + tokens::SP_6 + margin);
        let plaque_visible = avail_plaque_w >= 500.0;
        let plaque_w = avail_plaque_w.clamp(500.0, 820.0);

        let plaque_head_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(48.0) },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy plaque head");

        let mut spec_nodes = [NodeId::from(0usize); 5];
        for slot in &mut spec_nodes {
            *slot = tree
                .new_leaf(Style { size: Size { width: auto(), height: length(58.0) }, ..Default::default() })
                .expect("taffy plaque spec");
        }

        let specs_grid_node = tree
            .new_with_children(
                Style {
                    display: Display::Grid,
                    size: Size { width: percent(1.0), height: auto() },
                    grid_template_columns: vec![fr(1.0), fr(1.0), fr(1.0), fr(1.0), fr(1.0)],
                    grid_template_rows: vec![auto()],
                    ..Default::default()
                },
                &spec_nodes,
            )
            .expect("taffy plaque specs grid");

        let plaque_node = tree
            .new_with_children(
                Style {
                    display: if plaque_visible { Display::Flex } else { Display::None },
                    flex_direction: FlexDirection::Column,
                    position: Position::Absolute,
                    inset: Rect { left: auto(), right: length(margin), top: auto(), bottom: length(margin) },
                    size: Size { width: length(plaque_w), height: auto() },
                    ..Default::default()
                },
                &[plaque_head_node, specs_grid_node],
            )
            .expect("taffy plaque node");

        let root_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    size: Size { width: length(vw), height: length(vh) },
                    ..Default::default()
                },
                &[sheet_node, plaque_node],
            )
            .expect("taffy hangar root");

        tree.compute_layout(
            root_node,
            Size { width: AvailableSpace::Definite(vw), height: AvailableSpace::Definite(vh) },
        )
        .expect("taffy compute hangar layout");

        let sheet_rect = node_rect(&tree, sheet_node, 0.0, 0.0);
        let top_rect = node_rect(&tree, home_top_node, sheet_rect.x0, sheet_rect.y0);
        let brand_head_rect = node_rect(&tree, brand_head_node, top_rect.x0, top_rect.y0);
        let release_card_rect = node_rect(&tree, release_card_node, top_rect.x0, top_rect.y0);
        let fly_now_rect = node_rect(&tree, fly_now_btn_node, release_card_rect.x0, release_card_rect.y0);

        let nav_groups_rect = node_rect(&tree, nav_groups_node, top_rect.x0, top_rect.y0);
        let s1_rect = node_rect(&tree, nav_stack_1, nav_groups_rect.x0, nav_groups_rect.y0);
        let s2_rect = node_rect(&tree, nav_stack_2, nav_groups_rect.x0, nav_groups_rect.y0);

        let footer_rect = node_rect(&tree, footer_node, sheet_rect.x0, sheet_rect.y0);
        let quit_rect = node_rect(&tree, quit_btn_node, footer_rect.x0, footer_rect.y0);

        let button_rects = [
            fly_now_rect,
            node_rect(&tree, nav_btn_nodes[0], s1_rect.x0, s1_rect.y0),
            node_rect(&tree, nav_btn_nodes[1], s1_rect.x0, s1_rect.y0),
            node_rect(&tree, nav_btn_nodes[2], s1_rect.x0, s1_rect.y0),
            node_rect(&tree, nav_btn_nodes[3], s2_rect.x0, s2_rect.y0),
            node_rect(&tree, nav_btn_nodes[4], s2_rect.x0, s2_rect.y0),
            quit_rect,
        ];

        let (plaque_rect, plaque_head_rect, plaque_livery_rect, plaque_spec_rects) = if plaque_visible {
            let pr = node_rect(&tree, plaque_node, 0.0, 0.0);
            let phr = node_rect(&tree, plaque_head_node, pr.x0, pr.y0);
            let sgr = node_rect(&tree, specs_grid_node, pr.x0, pr.y0);
            let livery_w = 248.0;
            let livery_h = 26.0;
            let lr = KurboRect::new(
                phr.x1 - f64::from(tokens::SP_4) - livery_w,
                phr.y0 + (phr.height() - livery_h) * 0.5,
                phr.x1 - f64::from(tokens::SP_4),
                phr.y0 + (phr.height() + livery_h) * 0.5,
            );
            let specs = spec_nodes.map(|id| node_rect(&tree, id, sgr.x0, sgr.y0));
            (pr, phr, lr, specs)
        } else {
            (KurboRect::ZERO, KurboRect::ZERO, KurboRect::ZERO, [KurboRect::ZERO; 5])
        };

        Self {
            viewport_rect: KurboRect::new(0.0, 0.0, f64::from(vw), f64::from(vh)),
            compact_vertical,
            sheet_rect,
            brand_head_rect,
            release_card_rect,
            button_rects,
            footer_rect,
            plaque_visible,
            plaque_rect,
            plaque_head_rect,
            plaque_livery_rect,
            plaque_spec_rects,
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

/// Interactive Hangar & Home controller and renderer.
pub struct HangarHome {
    pub visible: bool,
    pub release_airport_code: String,
    pub release_route_title: String,
    pub release_meta: String,
    pub hardware_label: String,
    pub hardware_status: String,
    pub aircraft_name: String,
    pub aircraft_subtitle: String,
    pub livery_label: String,
    focused_index: usize,
    hovered_index: Option<usize>,
    cursor_position: Option<(f64, f64)>,
    scale_factor: f64,
    modifiers: ModifiersState,
    cached_size: (u32, u32),
    cached_layout: HangarHomeLayout,
    quarantine_notice: Option<String>,
}

impl Default for HangarHome {
    fn default() -> Self {
        Self::new()
    }
}

impl HangarHome {
    pub fn new() -> Self {
        let initial_size = (1920, 1080);
        Self {
            visible: true,
            release_airport_code: "KJAC · RWY 19".to_owned(),
            release_route_title: "Jackson Hole, Wyoming".to_owned(),
            release_meta: "3 nm final · 16:42 local · Scattered cloud at 6\u{202F}500 ft".to_owned(),
            hardware_label: "Flight stick, throttle & pedals".to_owned(),
            hardware_status: "Calibrated".to_owned(),
            aircraft_name: "Trainer 180".to_owned(),
            aircraft_subtitle: "Four-seat high-wing piston trainer · Fixed gear".to_owned(),
            livery_label: "Livery: Navy & rust stripe (N180VF)".to_owned(),
            focused_index: 0,
            hovered_index: None,
            cursor_position: None,
            scale_factor: 1.0,
            modifiers: ModifiersState::empty(),
            cached_size: initial_size,
            cached_layout: HangarHomeLayout::compute(initial_size.0, initial_size.1),
            quarantine_notice: None,
        }
    }

    pub fn set_quarantine_notice(&mut self, notice: Option<String>) {
        self.quarantine_notice = notice;
    }

    pub fn quarantine_notice(&self) -> Option<&str> {
        self.quarantine_notice.as_deref()
    }

    fn notice_rects(layout: &HangarHomeLayout) -> (KurboRect, KurboRect) {
        let margin = f64::from(tokens::SP_4);
        let x0 = (layout.sheet_rect.x1 + margin).min(layout.viewport_rect.x1 - 280.0);
        let x1 = (layout.viewport_rect.x1 - margin).max(x0 + 260.0);
        let y0 = layout.sheet_rect.y0;
        let banner = KurboRect::new(x0, y0, x1, y0 + 44.0);
        let dismiss = KurboRect::new(x1 - 82.0, y0 + 8.0, x1 - 10.0, y0 + 36.0);
        (banner, dismiss)
    }

    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }

    pub fn set_scale_factor(&mut self, scale_factor: f64) {
        self.scale_factor = scale_factor.clamp(0.5, 4.0);
    }

    pub fn logical_size(&self, phys_width: u32, phys_height: u32) -> (u32, u32) {
        let lw = ((f64::from(phys_width.max(1)) / self.scale_factor).round() as u32).max(1);
        let lh = ((f64::from(phys_height.max(1)) / self.scale_factor).round() as u32).max(1);
        (lw, lh)
    }

    pub fn focused_action(&self) -> HangarAction {
        HangarAction::ALL[self.focused_index]
    }

    pub fn hovered_index(&self) -> Option<usize> {
        self.hovered_index
    }

    pub fn ensure_layout(&mut self, logical_width: u32, logical_height: u32) -> &HangarHomeLayout {
        let size = (logical_width.max(1), logical_height.max(1));
        if self.cached_size != size {
            self.cached_size = size;
            self.cached_layout = HangarHomeLayout::compute(size.0, size.1);
            if let Some((cx, cy)) = self.cursor_position {
                self.hovered_index = Self::hit_test_rects(&self.cached_layout.button_rects, cx, cy);
            }
        }
        &self.cached_layout
    }

    pub fn hit_test(&self, logical_x: f64, logical_y: f64) -> Option<HangarAction> {
        Self::hit_test_rects(&self.cached_layout.button_rects, logical_x, logical_y)
            .map(|idx| HangarAction::ALL[idx])
    }

    fn hit_test_rects(rects: &[KurboRect; 7], x: f64, y: f64) -> Option<usize> {
        rects.iter().position(|r| x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1)
    }

    pub fn focus_next(&mut self) {
        self.focused_index = (self.focused_index + 1) % HangarAction::ALL.len();
    }

    pub fn focus_prev(&mut self) {
        self.focused_index = (self.focused_index + HangarAction::ALL.len() - 1) % HangarAction::ALL.len();
    }

    /// Processes a `winit::event::WindowEvent`, updating hover/focus/scale state and returning
    /// `(visual_state_changed, triggered_action)`.
    pub fn handle_window_event(&mut self, event: &WindowEvent) -> (bool, Option<HangarAction>) {
        if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
            self.set_scale_factor(*scale_factor);
            return (true, None);
        }
        if !self.visible {
            return (false, None);
        }

        match event {
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
                (false, None)
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x / self.scale_factor, position.y / self.scale_factor);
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
                if self.quarantine_notice.is_some()
                    && let Some((cx, cy)) = self.cursor_position
                {
                    let (_, dismiss) = Self::notice_rects(&self.cached_layout);
                    if cx >= dismiss.x0 && cx <= dismiss.x1 && cy >= dismiss.y0 && cy <= dismiss.y1 {
                        self.quarantine_notice = None;
                        return (true, Some(HangarAction::DismissNotice));
                    }
                }
                if let Some(idx) = self.hovered_index {
                    self.focused_index = idx;
                    (true, Some(HangarAction::ALL[idx]))
                } else {
                    (false, None)
                }
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state: ElementState::Pressed, .. },
                ..
            } => self.handle_key_press(*code),
            _ => (false, None),
        }
    }

    pub(crate) fn handle_key_press(&mut self, code: KeyCode) -> (bool, Option<HangarAction>) {
        match code {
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
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => (false, Some(self.focused_action())),
            KeyCode::KeyM => {
                self.focused_index = 1;
                (true, Some(HangarAction::PlanFlightOnMap))
            }
            KeyCode::KeyW => {
                self.focused_index = 2;
                (true, Some(HangarAction::WeightFuelAndPreflight))
            }
            KeyCode::KeyT => {
                self.focused_index = 3;
                (true, Some(HangarAction::TrafficPatternsAndApproaches))
            }
            KeyCode::KeyC => {
                self.focused_index = 4;
                (true, Some(HangarAction::ControlsAxesAndCalibration))
            }
            KeyCode::KeyO => {
                self.focused_index = 5;
                (true, Some(HangarAction::GraphicsAudioAndScenery))
            }
            KeyCode::KeyQ if self.modifiers.super_key() || self.modifiers.control_key() => {
                self.focused_index = 6;
                (true, Some(HangarAction::QuitToDesktop))
            }
            _ => (false, None),
        }
    }

    /// Encodes the Hangar & Home overlay into `scene` for `(phys_width, phys_height)`.
    pub fn build_scene(&mut self, scene: &mut Scene, fonts: &mut UiFonts, phys_width: u32, phys_height: u32) {
        scene.reset();
        if !self.visible {
            return;
        }

        let (logical_w, logical_h) = self.logical_size(phys_width, phys_height);
        let scale = self.scale_factor;
        let layout = self.ensure_layout(logical_w, logical_h).clone();

        if (scale - 1.0).abs() > 1e-4 {
            let mut logical_scene = Scene::new();
            self.encode_logical_scene(&mut logical_scene, fonts, &layout);
            scene.append(&logical_scene, Some(Affine::scale(scale)));
        } else {
            self.encode_logical_scene(scene, fonts, &layout);
        }
    }

    fn encode_logical_scene(&self, scene: &mut Scene, fonts: &mut UiFonts, layout: &HangarHomeLayout) {
        let compact = layout.compact_vertical;

        // Optional calm dismissible quarantined-settings banner
        if let Some(notice) = &self.quarantine_notice {
            let (banner, dismiss) = Self::notice_rects(layout);
            let br = RoundedRect::from_rect(banner, tokens::RADIUS_SM);
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &br);
            scene.stroke(
                &Stroke::new(tokens::STROKE_STRONG),
                Affine::IDENTITY,
                tokens::AVIONICS_AMBER,
                None,
                &br,
            );
            fonts.draw_text(
                scene,
                notice,
                banner.x0 + 12.0,
                banner.y0 + 14.0,
                TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_0),
                Some((dismiss.x0 - banner.x0 - 20.0).max(80.0) as f32),
            );
            let dr = RoundedRect::from_rect(dismiss, tokens::RADIUS_SM);
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_RAISED, None, &dr);
            scene.stroke(
                &Stroke::new(tokens::HAIRLINE),
                Affine::IDENTITY,
                tokens::PAPER_RULE_STRONG,
                None,
                &dr,
            );
            fonts.draw_text(
                scene,
                "Dismiss",
                dismiss.x0 + 14.0,
                dismiss.y0 + 7.0,
                TextSpec::ui(tokens::TYPE_12, 600, tokens::INK_0),
                None,
            );
        }

        // 1. Left POH Binder Sheet (`--paper-0`, `2 px` `INK_0` border)
        let sheet_rrect = RoundedRect::from_rect(layout.sheet_rect, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &sheet_rrect);
        scene.stroke(
            &Stroke::new(2.0),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &RoundedRect::from_rect(layout.sheet_rect.inset(1.0), tokens::RADIUS_SM),
        );

        // 1a. Brand Header (`VectorFS` + `Desktop flight simulator`, `2 px` bottom rule)
        let bh = layout.brand_head_rect;
        fonts.draw_text(
            scene,
            "VectorFS",
            bh.x0,
            bh.y0,
            TextSpec::ui(if compact { tokens::TYPE_24 } else { tokens::TYPE_32 }, 700, tokens::INK_0)
                .with_line_height(1.0),
            None,
        );
        fonts.draw_text_right(
            scene,
            "Desktop flight simulator",
            bh.x1,
            bh.y0 + if compact { 8.0 } else { 15.0 },
            TextSpec::ui(tokens::TYPE_13, 400, tokens::INK_1).with_line_height(1.0),
        );
        scene.stroke(
            &Stroke::new(2.0),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &KurboLine::new((bh.x0, bh.y1 - 1.0), (bh.x1, bh.y1 - 1.0)),
        );

        // 1b. Quick Flight-Release Card (`PAPER_RAISED`, `1.5 px` `INK_0` border)
        let rc = layout.release_card_rect;
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &RoundedRect::from_rect(rc, tokens::RADIUS_SM),
        );
        scene.stroke(
            &Stroke::new(tokens::STROKE_STRONG),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &RoundedRect::from_rect(rc.inset(0.75), tokens::RADIUS_SM),
        );

        let rc_x0 = rc.x0 + f64::from(tokens::SP_4);
        let rc_x1 = rc.x1 - f64::from(tokens::SP_4);
        let rc_y0 = rc.y0 + f64::from(if compact { tokens::SP_2 } else { tokens::SP_3 });
        fonts.draw_text(
            scene,
            "Ready to fly",
            rc_x0,
            rc_y0,
            TextSpec::ui(tokens::TYPE_13, 600, tokens::INK_0),
            None,
        );
        fonts.draw_text_right(
            scene,
            &self.release_airport_code,
            rc_x1,
            rc_y0 + 1.0,
            TextSpec::data(tokens::TYPE_12, 400, tokens::INK_2),
        );
        fonts.draw_text(
            scene,
            &self.release_route_title,
            rc_x0,
            rc_y0 + if compact { 18.0 } else { 24.0 },
            TextSpec::ui(if compact { tokens::TYPE_15 } else { tokens::TYPE_18 }, 600, tokens::INK_0)
                .with_line_height(1.2),
            None,
        );
        fonts.draw_text(
            scene,
            &self.release_meta,
            rc_x0,
            rc_y0 + if compact { 35.0 } else { 46.0 },
            TextSpec::ui(tokens::TYPE_12, 400, tokens::INK_1).with_line_height(1.25),
            Some((rc_x1 - rc_x0) as f32),
        );

        // 1c. Render all 7 buttons (`FlyNow`, 5 nav rows, `QuitToDesktop`)
        for (idx, action) in HangarAction::ALL.iter().copied().enumerate() {
            let btn_rect = layout.button_rects[idx];
            let is_focused = self.focused_index == idx;
            let is_hovered = self.hovered_index == Some(idx);
            let is_active = is_focused || is_hovered;
            let is_primary = matches!(action, HangarAction::FlyNow);

            if is_focused {
                let ring = RoundedRect::from_rect(btn_rect.inflate(3.5, 3.5), tokens::RADIUS_SM + 2.0);
                scene.stroke(
                    &Stroke::new(tokens::FOCUS_OUTLINE_WIDTH),
                    Affine::IDENTITY,
                    tokens::SIGN_YELLOW,
                    None,
                    &ring,
                );
            }

            let (bg, fg, weight) = if is_primary {
                (if is_hovered { tokens::INK_HOVER } else { tokens::INK_0 }, tokens::PAPER_0, 600)
            } else {
                (if is_active { tokens::PAPER_1 } else { tokens::PAPER_RAISED }, tokens::INK_0, 500)
            };

            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                bg,
                None,
                &RoundedRect::from_rect(btn_rect, tokens::RADIUS_SM),
            );
            scene.stroke(
                &Stroke::new(tokens::STROKE_STRONG),
                Affine::IDENTITY,
                tokens::INK_0,
                None,
                &RoundedRect::from_rect(btn_rect.inset(0.75), tokens::RADIUS_SM),
            );

            let pad_h = f64::from(tokens::SP_4);
            let label_spec = TextSpec::ui(tokens::TYPE_15, weight, fg).with_line_height(1.15);
            let shaped = fonts.shape(action.label(), label_spec, None);
            let ty = btn_rect.y0 + (btn_rect.height() - f64::from(shaped.height())) * 0.5;
            crate::fonts::draw_layout(scene, &shaped, btn_rect.x0 + pad_h, ty);

            // UI v2 Rule: Shortcut hint hidden at rest, revealed quietly on hover or focus
            if is_active {
                let kbd_color = if is_primary { tokens::CHALK_1 } else { tokens::INK_2 };
                let kbd_spec = TextSpec::mono(tokens::TYPE_12, 400, kbd_color);
                let kbd_layout = fonts.shape(action.shortcut_badge(), kbd_spec, None);
                let kx = btn_rect.x1 - pad_h - f64::from(kbd_layout.width());
                let ky = btn_rect.y0 + (btn_rect.height() - f64::from(kbd_layout.height())) * 0.5;
                crate::fonts::draw_layout(scene, &kbd_layout, kx, ky);
            }
        }

        // 1d. Footer (`hardware-status` + `shortcut-legend` above `Quit to desktop`)
        let ftr = layout.footer_rect;
        scene.stroke(
            &Stroke::new(tokens::HAIRLINE),
            Affine::IDENTITY,
            tokens::PAPER_RULE,
            None,
            &KurboLine::new((ftr.x0, ftr.y0 + 0.5), (ftr.x1, ftr.y0 + 0.5)),
        );
        let hw_y = ftr.y0 + f64::from(if compact { tokens::SP_2 } else { tokens::SP_3 });
        fonts.draw_text(
            scene,
            &self.hardware_label,
            ftr.x0,
            hw_y,
            TextSpec::ui(tokens::TYPE_12, 400, tokens::INK_1),
            None,
        );
        fonts.draw_text_right(
            scene,
            &self.hardware_status,
            ftr.x1,
            hw_y,
            TextSpec::ui(tokens::TYPE_12, 600, tokens::AVIONICS_GREEN),
        );
        fonts.draw_text(
            scene,
            "Enter Fly now  ·  M Map planner  ·  Hover or focus any row for shortcut",
            ftr.x0,
            hw_y + if compact { 16.0 } else { 20.0 },
            TextSpec::ui(tokens::TYPE_11, 400, tokens::INK_2),
            Some(ftr.width() as f32),
        );

        // 2. Bottom-Right POH Operating Specification Plaque (`820 px` max width)
        if layout.plaque_visible {
            let pr = layout.plaque_rect;
            let phr = layout.plaque_head_rect;

            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                tokens::PAPER_0,
                None,
                &RoundedRect::from_rect(pr, tokens::RADIUS_SM),
            );
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &phr);
            scene.stroke(
                &Stroke::new(tokens::STROKE_STRONG),
                Affine::IDENTITY,
                tokens::INK_0,
                None,
                &KurboLine::new((phr.x0, phr.y1 - 0.75), (phr.x1, phr.y1 - 0.75)),
            );

            let title_x = phr.x0 + f64::from(tokens::SP_4);
            let title_y = phr.y0 + (phr.height() - 22.0) * 0.5;
            let (name_w, _) = fonts.draw_text(
                scene,
                &self.aircraft_name,
                title_x,
                title_y,
                TextSpec::ui(tokens::TYPE_18, 600, tokens::INK_0).with_line_height(1.15),
                None,
            );

            if pr.width() >= 720.0 {
                fonts.draw_text(
                    scene,
                    &self.aircraft_subtitle,
                    title_x + f64::from(name_w) + f64::from(tokens::SP_3),
                    title_y + 5.0,
                    TextSpec::ui(tokens::TYPE_12, 400, tokens::INK_1).with_line_height(1.1),
                    None,
                );
            }

            // Livery picker pill
            let lr = layout.plaque_livery_rect;
            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                tokens::PAPER_RAISED,
                None,
                &RoundedRect::from_rect(lr, tokens::RADIUS_SM),
            );
            scene.stroke(
                &Stroke::new(tokens::HAIRLINE),
                Affine::IDENTITY,
                tokens::PAPER_RULE_STRONG,
                None,
                &RoundedRect::from_rect(lr.inset(0.5), tokens::RADIUS_SM),
            );
            let liv_shaped = fonts.shape(
                &self.livery_label,
                TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_0).with_line_height(1.1),
                None,
            );
            let liv_tx = lr.x0 + f64::from(tokens::SP_3);
            crate::fonts::draw_layout(
                scene,
                &liv_shaped,
                liv_tx,
                lr.y0 + (lr.height() - f64::from(liv_shaped.height())) * 0.5,
            );
            // Vector dropdown chevron on the right side of the livery picker
            let chev_cx = lr.x1 - 12.0;
            let chev_cy = (lr.y0 + lr.y1) * 0.5 + 1.0;
            let mut chev = vello::kurbo::BezPath::new();
            chev.move_to((chev_cx - 3.5, chev_cy - 2.0));
            chev.line_to((chev_cx + 3.5, chev_cy - 2.0));
            chev.line_to((chev_cx, chev_cy + 2.5));
            chev.close_path();
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::INK_1, None, &chev);

            // 5 Handbook Specification Cells
            let specs_data: [(&str, &str, &str); 5] = [
                ("Powerplant", "180", "hp · 1.93 m prop"),
                ("Empty / max mass", "762 / 1\u{202F}157", "kg"),
                ("Stall (dirty / clean)", "48 / 53", "KIAS"),
                ("Best climb (Vy)", "74", "KIAS"),
                ("Final approach", "65", "KIAS"),
            ];

            for (idx, (cell, (k, v, u))) in layout.plaque_spec_rects.iter().zip(specs_data.iter()).enumerate()
            {
                if idx > 0 {
                    scene.stroke(
                        &Stroke::new(tokens::HAIRLINE),
                        Affine::IDENTITY,
                        tokens::PAPER_RULE,
                        None,
                        &KurboLine::new((cell.x0 + 0.5, cell.y0), (cell.x0 + 0.5, cell.y1)),
                    );
                }
                let cx = cell.x0 + f64::from(tokens::SP_3);
                let cy = cell.y0 + f64::from(tokens::SP_3);
                fonts.draw_text(
                    scene,
                    k,
                    cx,
                    cy,
                    TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_1).with_line_height(1.15),
                    None,
                );
                fonts.draw_value_with_unit(
                    scene,
                    (v, TextSpec::data(tokens::TYPE_15, 700, tokens::INK_0).with_line_height(1.15)),
                    (u, TextSpec::ui(tokens::TYPE_12, 400, tokens::INK_2)),
                    (cx, cy + 18.0),
                    4.0,
                );
            }

            // Outer 2 px `INK_0` plaque border
            scene.stroke(
                &Stroke::new(2.0),
                Affine::IDENTITY,
                tokens::INK_0,
                None,
                &RoundedRect::from_rect(pr.inset(1.0), tokens::RADIUS_SM),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;

    #[test]
    fn hangar_home_layout_and_navigation_work_across_viewports() {
        for (w, h) in [(1920, 1080), (1280, 720), (1024, 768)] {
            let layout = HangarHomeLayout::compute(w, h);
            assert!(layout.sheet_rect.y0 >= 0.0 && layout.sheet_rect.y1 <= f64::from(h));
            for i in 0..7 {
                let r = layout.button_rects[i];
                assert!(r.width() >= 300.0, "button {i} width {} on {w}x{h}", r.width());
                assert!(r.height() >= 36.0, "button {i} height {} on {w}x{h}", r.height());
                if i > 0 {
                    assert!(r.y0 > layout.button_rects[i - 1].y1, "button {i} overlaps on {w}x{h}");
                }
            }
            if layout.plaque_visible {
                assert!(layout.plaque_rect.x0 > layout.sheet_rect.x1);
                assert!(layout.plaque_rect.x1 <= f64::from(w));
            }
        }

        let mut home = HangarHome::new();
        let layout = home.ensure_layout(1920, 1080).clone();
        assert_eq!(home.focused_action(), HangarAction::FlyNow);

        // Hit-test "Plan flight on sectional map" (index 1)
        let b1 = layout.button_rects[1];
        let _ = home.handle_window_event(&WindowEvent::CursorMoved {
            device_id: winit::event::DeviceId::dummy(),
            position: PhysicalPosition::new((b1.x0 + b1.x1) * 0.5, (b1.y0 + b1.y1) * 0.5),
        });
        assert_eq!(home.hovered_index(), Some(1));
        let (_, action) = home.handle_window_event(&WindowEvent::MouseInput {
            device_id: winit::event::DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        });
        assert_eq!(action, Some(HangarAction::PlanFlightOnMap));
    }

    #[test]
    fn hangar_quit_requires_super_or_ctrl_modifier() {
        let mut home = HangarHome::new();
        assert_eq!(home.handle_key_press(KeyCode::KeyQ), (false, None));
        home.modifiers = ModifiersState::SUPER;
        assert_eq!(home.handle_key_press(KeyCode::KeyQ), (true, Some(HangarAction::QuitToDesktop)));
        home.modifiers = ModifiersState::CONTROL;
        assert_eq!(home.handle_key_press(KeyCode::KeyQ), (true, Some(HangarAction::QuitToDesktop)));
    }
}
