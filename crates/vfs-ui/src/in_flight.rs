//! In-Flight HUD-less pointer-reveal toolbar and printed POH Kneeboard checklist
//! matching `docs/design/mockups/01-in-flight.html` and `docs/design/ui.md` §5.1.
//!
//! - In steady flight (`pointer_idle_seconds >= POINTER_AUTO_HIDE_SECONDS` and kneeboard closed),
//!   zero 2D chrome is drawn: 100% of the window belongs to the 3D world and 3D cockpit panel.
//! - Moving the pointer immediately reveals the top centered `44 px` solid matte `SLATE_1` toolbar.
//! - Pressing `K` or clicking `Checklist` opens the top-right `356 px` printed POH kneeboard card
//!   with interactive check boxes and B612 target values.

use std::sync::Arc;

use taffy::prelude::*;
use vello::Scene;
use vello::kurbo::{Affine, BezPath, Line as KurboLine, Point, Rect as KurboRect, RoundedRect, Stroke};
use vello::peniko::Fill;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use crate::airport_finder::AirportSource;
use crate::direct_to::{Asked, DirectToPane};
use crate::fonts::{TextBrush, TextSpec, UiFonts};
use crate::tokens;
use crate::world_map::AirportChoice;

/// Idle timeout in seconds before the in-flight toolbar auto-hides when no popover/kneeboard is open.
pub const POINTER_AUTO_HIDE_SECONDS: f32 = 2.5;

/// Active camera view mode selectable from the in-flight toolbar or `F1`..`F4`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraMode {
    Cockpit,
    Exterior,
    FlyBy,
    Free,
}

impl CameraMode {
    pub const ALL: [Self; 4] = [Self::Cockpit, Self::Exterior, Self::FlyBy, Self::Free];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cockpit => "Cockpit",
            Self::Exterior => "Exterior",
            Self::FlyBy => "Fly-by",
            Self::Free => "Free",
        }
    }

    pub const fn shortcut_badge(self) -> &'static str {
        match self {
            Self::Cockpit => "F1",
            Self::Exterior => "F2",
            Self::FlyBy => "F3",
            Self::Free => "F4",
        }
    }
}

/// Interactive buttons in the top pointer-reveal toolbar (`9` buttons total across 3 groups).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InFlightToolbarItem {
    Camera(CameraMode),
    Checklist,
    SectionalMap,
    WeatherAndTime,
    Mute,
    Pause,
}

impl InFlightToolbarItem {
    pub const ALL: [Self; 9] = [
        Self::Camera(CameraMode::Cockpit),
        Self::Camera(CameraMode::Exterior),
        Self::Camera(CameraMode::FlyBy),
        Self::Camera(CameraMode::Free),
        Self::Checklist,
        Self::SectionalMap,
        Self::WeatherAndTime,
        Self::Mute,
        Self::Pause,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Camera(mode) => mode.label(),
            Self::Checklist => "Checklist",
            Self::SectionalMap => "Sectional map",
            Self::WeatherAndTime => "Weather & time",
            Self::Mute => "Mute",
            Self::Pause => "Pause",
        }
    }

    pub const fn shortcut_badge(self) -> &'static str {
        match self {
            Self::Camera(mode) => mode.shortcut_badge(),
            Self::Checklist => "K",
            Self::SectionalMap => "M",
            Self::WeatherAndTime => "Alt+W",
            Self::Mute => "V",
            Self::Pause => "Esc",
        }
    }
}

/// High-level actions emitted by the In-Flight overlay to the host simulator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InFlightAction {
    SelectCamera(CameraMode),
    ToggleKneeboard(bool),
    ToggleChecklistItem(usize, bool),
    OpenSectionalMap,
    OpenWeatherAndTime,
    ToggleMute(bool),
    PauseSimulation,
    /// A place was chosen for the GPS: [`InFlightHud::take_direct_to`] has it.
    DirectTo,
}

/// A single row on the printed POH kneeboard checklist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChecklistItem {
    pub label: String,
    pub target_value: String,
    pub checked: bool,
}

impl ChecklistItem {
    pub fn new(label: impl Into<String>, target_value: impl Into<String>, checked: bool) -> Self {
        Self { label: label.into(), target_value: target_value.into(), checked }
    }
}

/// Default Trainer 180 "Before landing" checklist matching `docs/design/mockups/01-in-flight.html`.
pub fn default_before_landing_checklist() -> [ChecklistItem; 6] {
    [
        ChecklistItem::new("Seats & seat belts", "Secure", true),
        ChecklistItem::new("Fuel selector valve", "Both", true),
        ChecklistItem::new("Mixture", "Rich", true),
        ChecklistItem::new("Landing & taxi lights", "On", false),
        ChecklistItem::new("Wing flaps (below 85 KIAS)", "20° – 30°", false),
        ChecklistItem::new("Final approach speed", "65 KIAS", false),
    ]
}

/// Taffy-computed logical-pixel bounding boxes for the In-Flight toolbar and POH kneeboard.
#[derive(Clone, Debug)]
pub struct InFlightLayout {
    pub viewport_rect: KurboRect,
    pub toolbar_rect: KurboRect,
    pub toolbar_button_rects: [KurboRect; 9],
    pub separator_xs: [f64; 2],
    pub kneeboard_rect: KurboRect,
    pub kneeboard_header_rect: KurboRect,
    pub kneeboard_item_rects: [KurboRect; 6],
    pub kneeboard_checkbox_rects: [KurboRect; 6],
}

impl InFlightLayout {
    /// Computes the logical-pixel layout for `(width, height)` via `taffy`.
    pub fn compute(width: u32, height: u32) -> Self {
        let vw = width.max(1) as f32;
        let vh = height.max(1) as f32;
        let compact = vw < 1100.0;

        // Button widths matching `01-in-flight.html` text + horizontal padding (`SP_3`)
        let btn_widths: [f32; 9] = if compact {
            [68.0, 68.0, 62.0, 52.0, 74.0, 102.0, 220.0, 54.0, 60.0]
        } else {
            [76.0, 76.0, 68.0, 56.0, 82.0, 114.0, 244.0, 60.0, 66.0]
        };

        let mut tree: TaffyTree<()> = TaffyTree::new();

        let mut btn_nodes = [NodeId::from(0usize); 9];
        for (i, slot) in btn_nodes.iter_mut().enumerate() {
            *slot = tree
                .new_leaf(Style {
                    size: Size { width: length(btn_widths[i]), height: length(32.0) },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .expect("taffy toolbar button");
        }

        let sep1_node = tree
            .new_leaf(Style {
                size: Size { width: length(1.0), height: length(24.0) },
                margin: Rect {
                    left: length(tokens::SP_1),
                    right: length(tokens::SP_1),
                    top: zero(),
                    bottom: zero(),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy sep1");

        let sep2_node = tree
            .new_leaf(Style {
                size: Size { width: length(1.0), height: length(24.0) },
                margin: Rect {
                    left: length(tokens::SP_1),
                    right: length(tokens::SP_1),
                    top: zero(),
                    bottom: zero(),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy sep2");

        let cam_group = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::CENTER,
                    gap: Size { width: length(tokens::SP_1), height: zero() },
                    ..Default::default()
                },
                &btn_nodes[0..4],
            )
            .expect("taffy cam group");

        let tools_group = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::CENTER,
                    gap: Size { width: length(tokens::SP_1), height: zero() },
                    ..Default::default()
                },
                &btn_nodes[4..8],
            )
            .expect("taffy tools group");

        let sys_group = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::CENTER,
                    gap: Size { width: length(tokens::SP_1), height: zero() },
                    ..Default::default()
                },
                &btn_nodes[8..9],
            )
            .expect("taffy sys group");

        let toolbar_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::CENTER,
                    size: Size { width: auto(), height: length(44.0) },
                    padding: Rect {
                        left: length(tokens::SP_2),
                        right: length(tokens::SP_2),
                        top: zero(),
                        bottom: zero(),
                    },
                    gap: Size { width: length(tokens::SP_2), height: zero() },
                    ..Default::default()
                },
                &[cam_group, sep1_node, tools_group, sep2_node, sys_group],
            )
            .expect("taffy toolbar");

        // Kneeboard card (`356 px` wide, anchored at `top: 76 px, right: 24 px`)
        let kb_head_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(46.0) },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy kb head");

        let mut kb_item_nodes = [NodeId::from(0usize); 6];
        for (i, slot) in kb_item_nodes.iter_mut().enumerate() {
            let row_h = if i == 5 { 24.0 } else { 32.0 };
            *slot = tree
                .new_leaf(Style {
                    size: Size { width: percent(1.0), height: length(row_h) },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .expect("taffy kb item");
        }

        let kb_list_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    padding: Rect {
                        left: length(tokens::SP_4),
                        right: length(tokens::SP_4),
                        top: length(tokens::SP_3),
                        bottom: length(tokens::SP_3),
                    },
                    gap: Size { width: zero(), height: length(tokens::SP_2) },
                    ..Default::default()
                },
                &kb_item_nodes,
            )
            .expect("taffy kb list");

        let kb_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    position: Position::Absolute,
                    inset: Rect {
                        left: auto(),
                        right: length(tokens::SP_6),
                        top: length(76.0),
                        bottom: auto(),
                    },
                    size: Size { width: length(356.0), height: auto() },
                    ..Default::default()
                },
                &[kb_head_node, kb_list_node],
            )
            .expect("taffy kneeboard");

        let root_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::CENTER,
                    padding: Rect { left: zero(), right: zero(), top: length(tokens::SP_4), bottom: zero() },
                    size: Size { width: length(vw), height: length(vh) },
                    ..Default::default()
                },
                &[toolbar_node, kb_node],
            )
            .expect("taffy in-flight root");

        tree.compute_layout(
            root_node,
            Size { width: AvailableSpace::Definite(vw), height: AvailableSpace::Definite(vh) },
        )
        .expect("taffy compute in-flight layout");

        let toolbar_rect = node_rect(&tree, toolbar_node, 0.0, 0.0);
        let cam_rect = node_rect(&tree, cam_group, toolbar_rect.x0, toolbar_rect.y0);
        let tools_rect = node_rect(&tree, tools_group, toolbar_rect.x0, toolbar_rect.y0);
        let sys_rect = node_rect(&tree, sys_group, toolbar_rect.x0, toolbar_rect.y0);
        let sep1_rect = node_rect(&tree, sep1_node, toolbar_rect.x0, toolbar_rect.y0);
        let sep2_rect = node_rect(&tree, sep2_node, toolbar_rect.x0, toolbar_rect.y0);

        let toolbar_button_rects = [
            node_rect(&tree, btn_nodes[0], cam_rect.x0, cam_rect.y0),
            node_rect(&tree, btn_nodes[1], cam_rect.x0, cam_rect.y0),
            node_rect(&tree, btn_nodes[2], cam_rect.x0, cam_rect.y0),
            node_rect(&tree, btn_nodes[3], cam_rect.x0, cam_rect.y0),
            node_rect(&tree, btn_nodes[4], tools_rect.x0, tools_rect.y0),
            node_rect(&tree, btn_nodes[5], tools_rect.x0, tools_rect.y0),
            node_rect(&tree, btn_nodes[6], tools_rect.x0, tools_rect.y0),
            node_rect(&tree, btn_nodes[7], tools_rect.x0, tools_rect.y0),
            node_rect(&tree, btn_nodes[8], sys_rect.x0, sys_rect.y0),
        ];

        let kneeboard_rect = node_rect(&tree, kb_node, 0.0, 0.0);
        let kneeboard_header_rect = node_rect(&tree, kb_head_node, kneeboard_rect.x0, kneeboard_rect.y0);
        let kb_list_rect = node_rect(&tree, kb_list_node, kneeboard_rect.x0, kneeboard_rect.y0);
        let kneeboard_item_rects =
            kb_item_nodes.map(|id| node_rect(&tree, id, kb_list_rect.x0, kb_list_rect.y0));
        let kneeboard_checkbox_rects = kneeboard_item_rects
            .map(|row| KurboRect::new(row.x0, row.y0 + 2.0, row.x0 + 15.0, row.y0 + 17.0));

        Self {
            viewport_rect: KurboRect::new(0.0, 0.0, f64::from(vw), f64::from(vh)),
            toolbar_rect,
            toolbar_button_rects,
            separator_xs: [sep1_rect.x0 + 0.5, sep2_rect.x0 + 0.5],
            kneeboard_rect,
            kneeboard_header_rect,
            kneeboard_item_rects,
            kneeboard_checkbox_rects,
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

/// How long a notice shows on its own, in seconds; after that it's there only with the toolbar.
pub const NOTICE_SECONDS: f32 = 20.0;

/// One in-flight notice.
struct Notice {
    text: String,
    /// Whether it shows for as long as it's set.
    stays: bool,
    /// For how long it has been set, in seconds.
    shown: f32,
}

impl Notice {
    /// Whether it shows with the toolbar hidden.
    fn is_up(&self) -> bool {
        self.stays || self.shown < NOTICE_SECONDS
    }

    /// Puts `text` in `notice`, or clears it, and returns whether that changed anything. The same
    /// text again goes on with its time.
    fn set(notice: &mut Option<Self>, text: Option<String>, stays: bool) -> bool {
        let same = match (&*notice, &text) {
            (Some(now), Some(text)) => now.text == *text && now.stays == stays,
            (None, None) => true,
            _ => false,
        };
        if !same {
            *notice = text.map(|text| Self { text, stays, shown: 0.0 });
        }
        !same
    }
}

/// A notice's space beside and over its text, and between two notices, in logical pixels.
const NOTICE_PAD: (f64, f64) = (12.0, 8.0);
const NOTICE_GAP: f64 = 8.0;
/// How far right and how high the credits at the bottom left can reach, in logical pixels, with some
/// room: where a notice could meet them, it stands over them. vfs-app's gate MN5 holds this to the
/// real credits.
const CREDITS_REACH: (f64, f64) = (490.0, 120.0);

/// Interactive In-Flight toolbar and POH kneeboard controller.
pub struct InFlightHud {
    pub active_camera: CameraMode,
    pub kneeboard_open: bool,
    pub audio_muted: bool,
    pub weather_summary: String,
    pub checklist_title: String,
    pub checklist_aircraft: String,
    pub checklist_items: [ChecklistItem; 6],
    /// Optional non-blocking notice shown in-flight (for example when generated pavement is absent).
    pavement_notice: Option<Notice>,
    /// What isn't loaded, or why the flight waits, drawn over the pavement's
    /// (docs/design/m8-missing-data-notice.md).
    data_notice: Option<Notice>,
    pointer_idle_seconds: f32,
    focused_toolbar_index: Option<usize>,
    hovered_toolbar_index: Option<usize>,
    hovered_checklist_index: Option<usize>,
    cursor_position: Option<(f64, f64)>,
    scale_factor: f64,
    modifiers: ModifiersState,
    cached_size: (u32, u32),
    cached_layout: InFlightLayout,
    /// The GPS's search, while it's open, and what was last chosen from it.
    direct_to: Option<DirectToPane>,
    chosen: Option<AirportChoice>,
}

impl Default for InFlightHud {
    fn default() -> Self {
        Self::new()
    }
}

impl InFlightHud {
    pub fn new() -> Self {
        let initial_size = (1920, 1080);
        Self {
            active_camera: CameraMode::Exterior,
            kneeboard_open: false,
            audio_muted: false,
            weather_summary: "16:42 · 190°/08 kt".to_owned(),
            checklist_title: "Before landing".to_owned(),
            checklist_aircraft: "Trainer 180".to_owned(),
            checklist_items: default_before_landing_checklist(),
            pavement_notice: None,
            data_notice: None,
            pointer_idle_seconds: 0.0,
            focused_toolbar_index: None,
            hovered_toolbar_index: None,
            hovered_checklist_index: None,
            cursor_position: None,
            scale_factor: 1.0,
            modifiers: ModifiersState::empty(),
            cached_size: initial_size,
            cached_layout: InFlightLayout::compute(initial_size.0, initial_size.1),
            direct_to: None,
            chosen: None,
        }
    }

    /// Returns whether the top pointer-reveal toolbar is currently visible.
    ///
    /// Per `docs/design/ui.md` §5.1, the toolbar stays visible while `pointer_idle_seconds < 2.5`
    /// or while the POH kneeboard is open.
    pub fn is_toolbar_visible(&self) -> bool {
        self.kneeboard_open
            || self.direct_to.is_some()
            || self.pointer_idle_seconds < POINTER_AUTO_HIDE_SECONDS
    }

    /// Opens the GPS's search over the flight, finding what `source` has. It takes every key
    /// until something's chosen or it's closed.
    pub fn open_direct_to(&mut self, source: Arc<dyn AirportSource>) {
        self.direct_to = Some(DirectToPane::new(source));
    }

    /// Types `text` into the GPS's search, as a key would. Returns whether it's open.
    pub fn type_direct_to(&mut self, text: &str) -> bool {
        self.direct_to.as_mut().is_some_and(|pane| pane.type_text(text))
    }

    /// Whether what's typed goes to the GPS's search and not to the flight.
    pub fn is_typing(&self) -> bool {
        self.direct_to.is_some()
    }

    /// What was chosen in the GPS's search, once.
    pub fn take_direct_to(&mut self) -> Option<AirportChoice> {
        self.chosen.take()
    }

    /// True while the pointer lies over an interactive HUD region (the visible toolbar or the open
    /// kneeboard), so 3D cockpit picking, chase drags, and cockpit tooltips stay suppressed there.
    pub fn wants_pointer(&self) -> bool {
        if !self.is_toolbar_visible() {
            return false;
        }
        let Some((x, y)) = self.cursor_position else {
            return false;
        };
        let contains = |r: &KurboRect| x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1;
        let width = f64::from(self.cached_size.0);
        self.direct_to.as_ref().is_some_and(|pane| pane.contains((x, y).into(), width))
            || contains(&self.cached_layout.toolbar_rect)
            || (self.kneeboard_open && contains(&self.cached_layout.kneeboard_rect))
    }

    pub fn pointer_idle_seconds(&self) -> f32 {
        self.pointer_idle_seconds
    }

    /// Advances the pointer-inactivity timer by `dt_seconds` and returns `true` if toolbar
    /// visibility transitioned (e.g. auto-hid after `2.5 s` of stillness).
    pub fn tick(&mut self, dt_seconds: f32) -> bool {
        let shows = |hud: &Self| (hud.is_toolbar_visible(), hud.shown_notices().count());
        let before = shows(self);
        if dt_seconds > 0.0 {
            self.pointer_idle_seconds = (self.pointer_idle_seconds + dt_seconds).min(3600.0);
            for notice in [&mut self.pavement_notice, &mut self.data_notice].into_iter().flatten() {
                notice.shown = (notice.shown + dt_seconds).min(3600.0);
            }
        }
        before != shows(self)
    }

    /// Sets or clears the notice of an airport without its taxiways. Returns whether it changed.
    pub fn set_pavement_notice(&mut self, notice: Option<String>) -> bool {
        Notice::set(&mut self.pavement_notice, notice, false)
    }

    /// Sets or clears the notice of what isn't loaded; `stays` for one that says why the flight
    /// waits, which shows for as long as it's set. Returns whether it changed.
    pub fn set_data_notice(&mut self, notice: Option<String>, stays: bool) -> bool {
        Notice::set(&mut self.data_notice, notice, stays)
    }

    /// The notices to draw now, the pavement's first.
    fn shown_notices(&self) -> impl Iterator<Item = &Notice> {
        let toolbar = self.is_toolbar_visible();
        [&self.pavement_notice, &self.data_notice].into_iter().flatten().filter(move |n| toolbar || n.is_up())
    }

    /// Whether anything of this screen is drawn: the toolbar or a notice.
    pub fn is_visible(&self) -> bool {
        self.is_toolbar_visible() || self.shown_notices().next().is_some()
    }

    /// Explicitly marks the pointer as idle (`>= 2.5 s`) so steady-flight captures render zero 2D chrome.
    pub fn set_pointer_idle(&mut self, idle: bool) {
        self.pointer_idle_seconds = if idle { POINTER_AUTO_HIDE_SECONDS + 1.0 } else { 0.0 };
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

    pub fn ensure_layout(&mut self, logical_width: u32, logical_height: u32) -> &InFlightLayout {
        let size = (logical_width.max(1), logical_height.max(1));
        if self.cached_size != size {
            self.cached_size = size;
            self.cached_layout = InFlightLayout::compute(size.0, size.1);
            if let Some((cx, cy)) = self.cursor_position {
                self.update_hover(cx, cy);
            }
        }
        &self.cached_layout
    }

    fn update_hover(&mut self, x: f64, y: f64) {
        self.hovered_toolbar_index = self
            .cached_layout
            .toolbar_button_rects
            .iter()
            .position(|r| x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1);
        self.hovered_checklist_index = if self.kneeboard_open {
            self.cached_layout
                .kneeboard_item_rects
                .iter()
                .position(|r| x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1)
        } else {
            None
        };
    }

    fn activate_toolbar_item(&mut self, idx: usize) -> InFlightAction {
        match InFlightToolbarItem::ALL[idx] {
            InFlightToolbarItem::Camera(mode) => {
                self.active_camera = mode;
                InFlightAction::SelectCamera(mode)
            }
            InFlightToolbarItem::Checklist => {
                self.kneeboard_open = !self.kneeboard_open;
                InFlightAction::ToggleKneeboard(self.kneeboard_open)
            }
            InFlightToolbarItem::SectionalMap => InFlightAction::OpenSectionalMap,
            InFlightToolbarItem::WeatherAndTime => InFlightAction::OpenWeatherAndTime,
            InFlightToolbarItem::Mute => {
                self.audio_muted = !self.audio_muted;
                InFlightAction::ToggleMute(self.audio_muted)
            }
            InFlightToolbarItem::Pause => InFlightAction::PauseSimulation,
        }
    }

    /// Processes a `winit::event::WindowEvent` and returns `(visual_state_changed, triggered_action)`.
    pub fn handle_window_event(&mut self, event: &WindowEvent) -> (bool, Option<InFlightAction>) {
        if let Some(pane) = &mut self.direct_to {
            let at = self.cursor_position.map(Into::into);
            match pane.handle(event, self.modifiers, at, f64::from(self.cached_size.0)) {
                Asked::Nothing => {}
                Asked::Taken => return (true, None),
                Asked::Closed => {
                    self.direct_to = None;
                    return (true, None);
                }
                Asked::Chosen(place) => {
                    (self.direct_to, self.chosen) = (None, Some(*place));
                    return (true, Some(InFlightAction::DirectTo));
                }
            }
        }
        match event {
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.set_scale_factor(*scale_factor);
                (true, None)
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
                (false, None)
            }
            WindowEvent::CursorMoved { position, .. } => {
                let was_visible = self.is_toolbar_visible();
                self.pointer_idle_seconds = 0.0;
                let (x, y) = (position.x / self.scale_factor, position.y / self.scale_factor);
                self.cursor_position = Some((x, y));
                let prev_tb = self.hovered_toolbar_index;
                let prev_kb = self.hovered_checklist_index;
                self.update_hover(x, y);
                let changed = !was_visible
                    || prev_tb != self.hovered_toolbar_index
                    || prev_kb != self.hovered_checklist_index;
                (changed, None)
            }
            WindowEvent::CursorLeft { .. } => {
                let changed = self.hovered_toolbar_index.is_some() || self.hovered_checklist_index.is_some();
                self.cursor_position = None;
                self.hovered_toolbar_index = None;
                self.hovered_checklist_index = None;
                (changed, None)
            }
            WindowEvent::MouseInput { button: MouseButton::Left, state: ElementState::Pressed, .. } => {
                self.pointer_idle_seconds = 0.0;
                if let Some(idx) = self.hovered_toolbar_index {
                    self.focused_toolbar_index = Some(idx);
                    let action = self.activate_toolbar_item(idx);
                    return (true, Some(action));
                }
                if self.kneeboard_open
                    && let Some(idx) = self.hovered_checklist_index
                {
                    self.checklist_items[idx].checked = !self.checklist_items[idx].checked;
                    let checked = self.checklist_items[idx].checked;
                    return (true, Some(InFlightAction::ToggleChecklistItem(idx, checked)));
                }
                (false, None)
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state: ElementState::Pressed, .. },
                ..
            } => self.handle_key_press(*code),
            _ => (false, None),
        }
    }

    pub fn handle_key_press(&mut self, code: KeyCode) -> (bool, Option<InFlightAction>) {
        match code {
            KeyCode::F1 => {
                self.active_camera = CameraMode::Cockpit;
                (true, Some(InFlightAction::SelectCamera(CameraMode::Cockpit)))
            }
            KeyCode::F2 => {
                self.active_camera = CameraMode::Exterior;
                (true, Some(InFlightAction::SelectCamera(CameraMode::Exterior)))
            }
            KeyCode::F3 => {
                self.active_camera = CameraMode::FlyBy;
                (true, Some(InFlightAction::SelectCamera(CameraMode::FlyBy)))
            }
            KeyCode::F4 => {
                self.active_camera = CameraMode::Free;
                (true, Some(InFlightAction::SelectCamera(CameraMode::Free)))
            }
            KeyCode::KeyK => {
                self.kneeboard_open = !self.kneeboard_open;
                (true, Some(InFlightAction::ToggleKneeboard(self.kneeboard_open)))
            }
            KeyCode::KeyM => (false, Some(InFlightAction::OpenSectionalMap)),
            KeyCode::KeyW if self.modifiers.alt_key() => (false, Some(InFlightAction::OpenWeatherAndTime)),
            KeyCode::KeyV => {
                self.audio_muted = !self.audio_muted;
                (true, Some(InFlightAction::ToggleMute(self.audio_muted)))
            }
            KeyCode::Escape => (false, Some(InFlightAction::PauseSimulation)),
            KeyCode::Tab => {
                self.pointer_idle_seconds = 0.0;
                let len = InFlightToolbarItem::ALL.len();
                self.focused_toolbar_index = Some(match self.focused_toolbar_index {
                    Some(i) if self.modifiers.shift_key() => (i + len - 1) % len,
                    Some(i) => (i + 1) % len,
                    None => 0,
                });
                (true, None)
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some(idx) = self.focused_toolbar_index {
                    let action = self.activate_toolbar_item(idx);
                    (true, Some(action))
                } else {
                    (false, None)
                }
            }
            _ => (false, None),
        }
    }

    /// Encodes the In-Flight toolbar and POH kneeboard into `scene` for `(phys_width, phys_height)`.
    pub fn build_scene(&mut self, scene: &mut Scene, fonts: &mut UiFonts, phys_width: u32, phys_height: u32) {
        scene.reset();
        if !self.is_visible() {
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

    fn encode_logical_scene(&self, scene: &mut Scene, fonts: &mut UiFonts, layout: &InFlightLayout) {
        self.encode_hud(scene, fonts, layout);
        if let Some(pane) = &self.direct_to {
            pane.draw(scene, fonts, f64::from(self.cached_size.0));
        }
    }

    fn encode_hud(&self, scene: &mut Scene, fonts: &mut UiFonts, layout: &InFlightLayout) {
        // 1. Top Mouse-Reveal Toolbar (`--night-surface` / `SLATE_1`, `1.5 px` `SLATE_RULE_STRONG` border)
        if self.is_toolbar_visible() {
            let tb_rrect = RoundedRect::from_rect(layout.toolbar_rect, tokens::RADIUS_SM);
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SLATE_1, None, &tb_rrect);
            scene.stroke(
                &Stroke::new(tokens::STROKE_STRONG),
                Affine::IDENTITY,
                tokens::SLATE_RULE_STRONG,
                None,
                &RoundedRect::from_rect(layout.toolbar_rect.inset(0.75), tokens::RADIUS_SM),
            );

            // Vertical group separators (`24 px` tall, `1 px` `SLATE_RULE_STRONG`)
            let sep_y0 = (layout.toolbar_rect.y0 + layout.toolbar_rect.y1) * 0.5 - 12.0;
            let sep_y1 = sep_y0 + 24.0;
            for &sep_x in &layout.separator_xs {
                scene.stroke(
                    &Stroke::new(tokens::HAIRLINE),
                    Affine::IDENTITY,
                    tokens::SLATE_RULE_STRONG,
                    None,
                    &KurboLine::new((sep_x, sep_y0), (sep_x, sep_y1)),
                );
            }

            // Toolbar buttons
            for (idx, item) in InFlightToolbarItem::ALL.iter().copied().enumerate() {
                let btn_rect = layout.toolbar_button_rects[idx];
                let is_pressed = match item {
                    InFlightToolbarItem::Camera(mode) => self.active_camera == mode,
                    InFlightToolbarItem::Checklist => self.kneeboard_open,
                    InFlightToolbarItem::Mute => self.audio_muted,
                    _ => false,
                };
                let is_hovered = self.hovered_toolbar_index == Some(idx);
                let is_focused = self.focused_toolbar_index == Some(idx);

                if is_focused {
                    let ring = RoundedRect::from_rect(btn_rect.inflate(2.5, 2.5), tokens::RADIUS_SM + 1.5);
                    scene.stroke(
                        &Stroke::new(tokens::FOCUS_OUTLINE_WIDTH),
                        Affine::IDENTITY,
                        tokens::SIGN_YELLOW,
                        None,
                        &ring,
                    );
                }

                if is_pressed {
                    let rrect = RoundedRect::from_rect(btn_rect, tokens::RADIUS_SM);
                    scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SIGN_YELLOW, None, &rrect);
                    scene.stroke(
                        &Stroke::new(tokens::HAIRLINE),
                        Affine::IDENTITY,
                        tokens::SIGN_YELLOW_INK,
                        None,
                        &RoundedRect::from_rect(btn_rect.inset(0.5), tokens::RADIUS_SM),
                    );
                } else if is_hovered || is_focused {
                    let rrect = RoundedRect::from_rect(btn_rect, tokens::RADIUS_SM);
                    scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SLATE_2, None, &rrect);
                    scene.stroke(
                        &Stroke::new(tokens::HAIRLINE),
                        Affine::IDENTITY,
                        tokens::SLATE_RULE_STRONG,
                        None,
                        &RoundedRect::from_rect(btn_rect.inset(0.5), tokens::RADIUS_SM),
                    );
                }

                let text_color = if is_pressed { tokens::SIGN_YELLOW_INK } else { tokens::CHALK_0 };
                let weight = if is_pressed { 600 } else { 500 };

                if matches!(item, InFlightToolbarItem::WeatherAndTime) {
                    let pad_l = f64::from(tokens::SP_3);
                    let (lbl_w, lbl_h) = fonts.draw_text(
                        scene,
                        item.label(),
                        btn_rect.x0 + pad_l,
                        btn_rect.y0 + (btn_rect.height() - 18.0) * 0.5,
                        TextSpec::ui(tokens::TYPE_15, weight, text_color).with_line_height(1.15),
                        None,
                    );
                    let wx_x = btn_rect.x0 + pad_l + f64::from(lbl_w) + f64::from(tokens::SP_2);
                    fonts.draw_text(
                        scene,
                        &self.weather_summary,
                        wx_x,
                        btn_rect.y0 + (btn_rect.height() - f64::from(lbl_h)) * 0.5 + 1.5,
                        TextSpec::data(tokens::TYPE_12, 400, tokens::CHALK_1).with_line_height(1.15),
                        None,
                    );
                } else {
                    let shaped = fonts.shape(
                        item.label(),
                        TextSpec::ui(tokens::TYPE_15, weight, text_color).with_line_height(1.15),
                        None,
                    );
                    let tx = btn_rect.x0 + (btn_rect.width() - f64::from(shaped.width())) * 0.5;
                    let ty = btn_rect.y0 + (btn_rect.height() - f64::from(shaped.height())) * 0.5;
                    crate::fonts::draw_layout(scene, &shaped, tx, ty);
                }
            }
        }

        // 2. Optional Printed POH Kneeboard Checklist (`356 px` wide, top-right)
        if self.kneeboard_open {
            let kb_rrect = RoundedRect::from_rect(layout.kneeboard_rect, tokens::RADIUS_SM);
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &kb_rrect);

            // Header background (`--sheet` / `PAPER_1`) and bottom border (`1.5 px` `INK_0`)
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &layout.kneeboard_header_rect);
            scene.stroke(
                &Stroke::new(tokens::STROKE_STRONG),
                Affine::IDENTITY,
                tokens::INK_0,
                None,
                &KurboLine::new(
                    (layout.kneeboard_header_rect.x0, layout.kneeboard_header_rect.y1 - 0.75),
                    (layout.kneeboard_header_rect.x1, layout.kneeboard_header_rect.y1 - 0.75),
                ),
            );

            let hdr_x0 = layout.kneeboard_header_rect.x0 + f64::from(tokens::SP_4);
            let hdr_x1 = layout.kneeboard_header_rect.x1 - f64::from(tokens::SP_4);
            let hdr_y = layout.kneeboard_header_rect.y0 + f64::from(tokens::SP_3);
            fonts.draw_text(
                scene,
                &self.checklist_title,
                hdr_x0,
                hdr_y,
                TextSpec::ui(tokens::TYPE_18, 600, tokens::INK_0).with_line_height(1.2),
                None,
            );
            fonts.draw_text_right(
                scene,
                &self.checklist_aircraft,
                hdr_x1,
                hdr_y + 4.0,
                TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_1).with_line_height(1.1),
            );

            // Checklist rows
            for (idx, item) in self.checklist_items.iter().enumerate() {
                let row_rect = layout.kneeboard_item_rects[idx];
                let box_rect = layout.kneeboard_checkbox_rects[idx];

                if self.hovered_checklist_index == Some(idx) {
                    let highlight = row_rect.inflate(4.0, 2.0);
                    scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &highlight);
                }

                // Check box (`15x15 px`, `1.5 px` `INK_0` border)
                let box_rrect = RoundedRect::from_rect(box_rect, tokens::RADIUS_SM);
                let box_fill = if item.checked { tokens::INK_0 } else { tokens::PAPER_RAISED };
                scene.fill(Fill::NonZero, Affine::IDENTITY, box_fill, None, &box_rrect);
                scene.stroke(
                    &Stroke::new(tokens::STROKE_STRONG),
                    Affine::IDENTITY,
                    tokens::INK_0,
                    None,
                    &RoundedRect::from_rect(box_rect.inset(0.5), tokens::RADIUS_SM),
                );

                if item.checked {
                    let mut check = BezPath::new();
                    check.move_to(Point::new(box_rect.x0 + 3.0, box_rect.y0 + 7.8));
                    check.line_to(Point::new(box_rect.x0 + 6.2, box_rect.y0 + 11.0));
                    check.line_to(Point::new(box_rect.x0 + 12.0, box_rect.y0 + 4.2));
                    scene.stroke(&Stroke::new(1.8), Affine::IDENTITY, tokens::PAPER_0, None, &check);
                }

                // Item prose + right-aligned B612 target value
                fonts.draw_text(
                    scene,
                    &item.label,
                    row_rect.x0 + 26.0,
                    row_rect.y0,
                    TextSpec::ui(tokens::TYPE_15, 400, tokens::INK_0).with_line_height(1.25),
                    None,
                );
                fonts.draw_text_right(
                    scene,
                    &item.target_value,
                    row_rect.x1,
                    row_rect.y0 + 1.5,
                    TextSpec::data(tokens::TYPE_13, 700, tokens::INK_0).with_line_height(1.2),
                );

                // Bottom hairline divider on all rows except the last
                if idx < 5 {
                    let rule_y = row_rect.y1 - 0.5;
                    scene.stroke(
                        &Stroke::new(tokens::HAIRLINE),
                        Affine::IDENTITY,
                        tokens::PAPER_RULE,
                        None,
                        &KurboLine::new((row_rect.x0, rule_y), (row_rect.x1, rule_y)),
                    );
                }
            }

            // Outer kneeboard border (`1.5 px` `INK_0`)
            scene.stroke(
                &Stroke::new(tokens::STROKE_STRONG),
                Affine::IDENTITY,
                tokens::INK_0,
                None,
                &RoundedRect::from_rect(layout.kneeboard_rect.inset(0.75), tokens::RADIUS_SM),
            );
        }

        // 3. Optional non-blocking in-flight notices (bottom-right, clear of bottom-left credits)
        for (pill, shaped) in self.notices(fonts, layout.viewport_rect) {
            let rrect = RoundedRect::from_rect(pill, tokens::RADIUS_SM);
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SLATE_1, None, &rrect);
            scene.stroke(
                &Stroke::new(tokens::HAIRLINE),
                Affine::IDENTITY,
                tokens::AVIONICS_AMBER,
                None,
                &rrect,
            );
            crate::fonts::draw_layout(scene, &shaped, pill.x0 + NOTICE_PAD.0, pill.y0 + NOTICE_PAD.1);
        }
    }

    /// Each shown notice's box and text, in logical pixels: the pavement's at the bottom right of
    /// `viewport`, over the credits in a narrow one, and the data's over it, or in its place without one.
    fn notices(
        &self,
        fonts: &mut UiFonts,
        viewport: KurboRect,
    ) -> Vec<(KurboRect, parley::Layout<TextBrush>)> {
        let max_w = (viewport.width() * 0.45).clamp(280.0, 560.0);
        let (pad_x, pad_y) = NOTICE_PAD;
        let x1 = viewport.x1 - 24.0;
        let (credits_right, credits_height) = CREDITS_REACH;
        let meets = x1 - max_w < credits_right;
        let mut y1 = viewport.y1 - if meets { credits_height } else { 20.0 };
        let mut boxes = Vec::new();
        for notice in self.shown_notices() {
            let shaped = fonts.shape(
                &notice.text,
                TextSpec::ui(tokens::TYPE_12, 500, tokens::CHALK_0).with_line_height(1.25),
                Some((max_w - pad_x * 2.0) as f32),
            );
            let box_w = (f64::from(shaped.width()) + pad_x * 2.0).min(max_w);
            let box_h = f64::from(shaped.height()) + pad_y * 2.0;
            boxes.push((KurboRect::new(x1 - box_w, y1 - box_h, x1, y1), shaped));
            y1 -= box_h + NOTICE_GAP;
        }
        boxes
    }

    /// Where the notices are on a window of `phys_width` by `phys_height`, in its pixels, the
    /// pavement's first.
    pub fn notice_rects(&self, fonts: &mut UiFonts, phys_width: u32, phys_height: u32) -> Vec<KurboRect> {
        let (w, h) = self.logical_size(phys_width, phys_height);
        let viewport = KurboRect::new(0.0, 0.0, f64::from(w), f64::from(h));
        let scaled = Affine::scale(self.scale_factor);
        self.notices(fonts, viewport).into_iter().map(|(rect, _)| scaled.transform_rect_bbox(rect)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;

    #[test]
    fn toolbar_auto_hides_after_idle_timeout_unless_kneeboard_is_open() {
        let mut hud = InFlightHud::new();
        assert!(hud.is_toolbar_visible());

        // Still visible at 2.4 s
        assert!(!hud.tick(2.4));
        assert!(hud.is_toolbar_visible());

        // Auto-hides once crossing 2.5 s
        assert!(hud.tick(0.2));
        assert!(!hud.is_toolbar_visible());

        // Moving pointer reveals immediately
        let (changed, _) = hud.handle_window_event(&WindowEvent::CursorMoved {
            device_id: winit::event::DeviceId::dummy(),
            position: PhysicalPosition::new(500.0, 24.0),
        });
        assert!(changed);
        assert!(hud.is_toolbar_visible());

        // When kneeboard is open, toolbar remains visible even after 10 s idle
        hud.kneeboard_open = true;
        hud.tick(10.0);
        assert!(hud.is_toolbar_visible());
    }

    #[test]
    fn toolbar_buttons_and_kneeboard_checklist_items_hit_test_and_toggle() {
        let mut hud = InFlightHud::new();
        hud.kneeboard_open = true;
        let layout = hud.ensure_layout(1920, 1080).clone();

        // Click "Cockpit" button (index 0)
        let b0 = layout.toolbar_button_rects[0];
        let _ = hud.handle_window_event(&WindowEvent::CursorMoved {
            device_id: winit::event::DeviceId::dummy(),
            position: PhysicalPosition::new((b0.x0 + b0.x1) * 0.5, (b0.y0 + b0.y1) * 0.5),
        });
        let (_, action) = hud.handle_window_event(&WindowEvent::MouseInput {
            device_id: winit::event::DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        });
        assert_eq!(action, Some(InFlightAction::SelectCamera(CameraMode::Cockpit)));
        assert_eq!(hud.active_camera, CameraMode::Cockpit);

        // Click checklist row 3 ("Landing & taxi lights", initially unchecked)
        let row3 = layout.kneeboard_item_rects[3];
        assert!(!hud.checklist_items[3].checked);
        let _ = hud.handle_window_event(&WindowEvent::CursorMoved {
            device_id: winit::event::DeviceId::dummy(),
            position: PhysicalPosition::new((row3.x0 + row3.x1) * 0.5, (row3.y0 + row3.y1) * 0.5),
        });
        let (_, action) = hud.handle_window_event(&WindowEvent::MouseInput {
            device_id: winit::event::DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        });
        assert_eq!(action, Some(InFlightAction::ToggleChecklistItem(3, true)));
        assert!(hud.checklist_items[3].checked);
    }

    #[test]
    fn flight_control_keys_are_never_stolen_and_weather_requires_alt_w() {
        let mut hud = InFlightHud::new();
        // vfs-app's flight_key table, copied by hand until M8 step 1 makes the real table walkable
        // (Gate 8.3). The arrows are elevator and aileron. KeyM is left out on purpose: vfs-app maps
        // it to Key::Panel, but under --ui M opens the sectional map and is the UI's key alone (the
        // lead's answer to M8 step 1's Q2, bus 33eefc43); Gate 8.3's invariant checks that M then
        // never also reaches flight_key. Without --ui the HUD isn't built, so M stays the panel's.
        // F1/F2 mean the same in both (cockpit, exterior), and vfs-app uses neither K nor V.
        for flight_key in [
            KeyCode::KeyW,
            KeyCode::KeyS,
            KeyCode::KeyA,
            KeyCode::KeyD,
            KeyCode::KeyQ,
            KeyCode::KeyE,
            KeyCode::KeyB,
            KeyCode::KeyF,
            KeyCode::KeyC,
            KeyCode::Space,
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
        ] {
            assert_eq!(
                hud.handle_key_press(flight_key),
                (false, None),
                "in-flight HUD must not steal {flight_key:?}"
            );
        }
        assert_eq!(hud.handle_key_press(KeyCode::KeyM), (false, Some(InFlightAction::OpenSectionalMap)));
        assert_eq!(InFlightToolbarItem::WeatherAndTime.shortcut_badge(), "Alt+W");
        hud.modifiers = ModifiersState::ALT;
        assert_eq!(hud.handle_key_press(KeyCode::KeyW), (false, Some(InFlightAction::OpenWeatherAndTime)));
    }
}
