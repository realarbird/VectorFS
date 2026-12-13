//! Controls, Axes & Response Curves screen matching `docs/design/ui.md` §6.
//!
//! Renders a two-pane printed flight-manual calibration sheet in `vello` + `parley` + `taffy`:
//! - Left `468 px` hardware device & axis selector sheet (`PAPER_0`, `2 px` `INK_0` right border)
//!   with connected peripheral status, 5 primary flight axes (`Pitch`, `Roll`, `Yaw`, `Throttle`,
//!   `Toe brakes`), deadzone/exponent parameters, and discrete cockpit switch bindings.
//! - Right live physical-vs-response curve canvas (`vello` cubic/sampled curve with deadzone band,
//!   linear reference diagonal, live input crosshair, and axis travel bars).

use taffy::prelude::*;
use vello::Scene;
use vello::kurbo::{
    Affine, BezPath, Circle, Line as KurboLine, Point, Rect as KurboRect, RoundedRect, Stroke,
};
use vello::peniko::Fill;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use crate::fonts::{TextSpec, UiFonts};
use crate::tokens;

/// Primary flight control axis selectable for response-curve inspection and tuning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightAxis {
    Pitch,
    Roll,
    Yaw,
    Throttle,
    ToeBrakes,
}

impl FlightAxis {
    pub const ALL: [Self; 5] = [Self::Pitch, Self::Roll, Self::Yaw, Self::Throttle, Self::ToeBrakes];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Pitch => "Pitch (Elevator)",
            Self::Roll => "Roll (Aileron)",
            Self::Yaw => "Yaw (Rudder)",
            Self::Throttle => "Throttle (Vernier)",
            Self::ToeBrakes => "Left / Right Toe Brakes",
        }
    }

    pub const fn hardware_binding(self) -> &'static str {
        match self {
            Self::Pitch => "Stick Y · ±28° / -15°",
            Self::Roll => "Stick X · ±20° / -15°",
            Self::Yaw => "Pedals Rz · ±16°",
            Self::Throttle => "Quadrant Z · 0 – 100%",
            Self::ToeBrakes => "Pedals Rx/Ry · Linear",
        }
    }
}

/// Calibration parameters for a single flight axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisCalibration {
    pub deadzone: f32,
    pub exponent: f32,
    pub live_raw_input: f32,
}

impl AxisCalibration {
    /// Evaluates the shaped control output in `[-1.0, 1.0]` for `raw_input` in `[-1.0, 1.0]`.
    pub fn evaluate(self, raw_input: f32) -> f32 {
        let x = raw_input.clamp(-1.0, 1.0);
        let dz = self.deadzone.clamp(0.0, 0.45);
        let mag = x.abs();
        if mag <= dz {
            return 0.0;
        }
        let norm = (mag - dz) / (1.0 - dz).max(1e-5);
        x.signum() * norm.powf(self.exponent.clamp(0.5, 3.5))
    }
}

/// Actions emitted by the Controls & Calibration screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlsAction {
    Back,
    SelectAxis(FlightAxis),
    UpdateAxis(FlightAxis),
    ResetDefaults,
}

/// Taffy-computed logical-pixel bounding boxes for the Controls & Calibration screen.
#[derive(Clone, Debug)]
pub struct ControlsCalibrationLayout {
    pub viewport_rect: KurboRect,
    pub sheet_rect: KurboRect,
    pub back_button_rect: KurboRect,
    pub axis_row_rects: [KurboRect; 5],
    pub reset_button_rect: KurboRect,
    pub right_pane_rect: KurboRect,
    pub curve_plot_rect: KurboRect,
    pub param_card_rects: [KurboRect; 3],
}

impl ControlsCalibrationLayout {
    pub fn compute(width: u32, height: u32) -> Self {
        let vw = width.max(1) as f32;
        let vh = height.max(1) as f32;
        let compact = vh < 900.0;
        let sheet_w = if vw < 1200.0 { 412.0_f32 } else { 468.0_f32 };
        let pad_x = if vw < 1200.0 { tokens::SP_4 } else { tokens::SP_8 };
        let pad_v = if compact { tokens::SP_4 } else { tokens::SP_8 };

        let mut tree: TaffyTree<()> = TaffyTree::new();

        let nav_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(36.0) },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy nav");

        let title_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(if compact { 44.0 } else { 56.0 }) },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy title");

        let row_h = if compact { 44.0_f32 } else { 52.0_f32 };
        let mut axis_nodes = [NodeId::from(0usize); 5];
        for slot in &mut axis_nodes {
            *slot = tree
                .new_leaf(Style {
                    size: Size { width: percent(1.0), height: length(row_h) },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .expect("taffy axis row");
        }

        let axis_list_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    gap: Size { width: zero(), height: length(tokens::SP_2) },
                    ..Default::default()
                },
                &axis_nodes,
            )
            .expect("taffy axis list");

        let top_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    gap: Size {
                        width: zero(),
                        height: length(if compact { tokens::SP_3 } else { tokens::SP_6 }),
                    },
                    ..Default::default()
                },
                &[nav_node, title_node, axis_list_node],
            )
            .expect("taffy controls top");

        let reset_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(44.0) },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy reset");

        let sheet_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SPACE_BETWEEN,
                    size: Size { width: length(sheet_w), height: percent(1.0) },
                    padding: Rect {
                        left: length(pad_x),
                        right: length(pad_x),
                        top: length(pad_v),
                        bottom: length(pad_v),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                &[top_node, reset_node],
            )
            .expect("taffy sheet");

        let right_node = tree
            .new_leaf(Style {
                flex_grow: 1.0,
                size: Size { width: auto(), height: percent(1.0) },
                ..Default::default()
            })
            .expect("taffy right pane");

        let root_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    size: Size { width: length(vw), height: length(vh) },
                    ..Default::default()
                },
                &[sheet_node, right_node],
            )
            .expect("taffy controls root");

        tree.compute_layout(
            root_node,
            Size { width: AvailableSpace::Definite(vw), height: AvailableSpace::Definite(vh) },
        )
        .expect("taffy compute controls layout");

        let sheet_rect = node_rect(&tree, sheet_node, 0.0, 0.0);
        let top_rect = node_rect(&tree, top_node, sheet_rect.x0, sheet_rect.y0);
        let nav_rect = node_rect(&tree, nav_node, top_rect.x0, top_rect.y0);
        let back_button_rect =
            KurboRect::new(nav_rect.x0, nav_rect.y0, nav_rect.x0 + 96.0, nav_rect.y0 + 28.0);
        let list_rect = node_rect(&tree, axis_list_node, top_rect.x0, top_rect.y0);
        let axis_row_rects = axis_nodes.map(|id| node_rect(&tree, id, list_rect.x0, list_rect.y0));
        let reset_button_rect = node_rect(&tree, reset_node, sheet_rect.x0, sheet_rect.y0);
        let right_pane_rect = node_rect(&tree, right_node, 0.0, 0.0);

        let r_pad = f64::from(if compact { tokens::SP_6 } else { tokens::SP_12 });
        let plot_side = (right_pane_rect.width() - 2.0 * r_pad)
            .min(right_pane_rect.height() - 2.0 * r_pad - 130.0)
            .clamp(240.0, 560.0);
        let curve_plot_rect = KurboRect::new(
            right_pane_rect.x0 + r_pad,
            right_pane_rect.y0 + r_pad + 44.0,
            right_pane_rect.x0 + r_pad + plot_side,
            right_pane_rect.y0 + r_pad + 44.0 + plot_side,
        );

        let card_y0 = curve_plot_rect.y1 + f64::from(tokens::SP_6);
        let card_w = (plot_side - 2.0 * f64::from(tokens::SP_4)) / 3.0;
        let mut param_card_rects = [KurboRect::ZERO; 3];
        for (i, slot) in param_card_rects.iter_mut().enumerate() {
            let cx0 = curve_plot_rect.x0 + (i as f64) * (card_w + f64::from(tokens::SP_4));
            *slot = KurboRect::new(cx0, card_y0, cx0 + card_w, card_y0 + 64.0);
        }

        Self {
            viewport_rect: KurboRect::new(0.0, 0.0, f64::from(vw), f64::from(vh)),
            sheet_rect,
            back_button_rect,
            axis_row_rects,
            reset_button_rect,
            right_pane_rect,
            curve_plot_rect,
            param_card_rects,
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

/// Interactive Controls, Axes & Response Curves controller and renderer.
pub struct ControlsCalibration {
    pub visible: bool,
    pub selected_axis: FlightAxis,
    pub axes: [AxisCalibration; 5],
    /// When `true`, throttle is absolute (not shaped by deadzone/curve in `vfs-input`).
    pub absolute_throttle: bool,
    hovered_axis: Option<usize>,
    hovered_back: bool,
    hovered_reset: bool,
    cursor_position: Option<(f64, f64)>,
    modifiers: ModifiersState,
    scale_factor: f64,
    cached_size: (u32, u32),
    cached_layout: ControlsCalibrationLayout,
}

impl Default for ControlsCalibration {
    fn default() -> Self {
        Self::new()
    }
}

impl ControlsCalibration {
    pub fn new() -> Self {
        let initial_size = (1920, 1080);
        Self {
            visible: true,
            selected_axis: FlightAxis::Pitch,
            axes: Self::default_axes(),
            absolute_throttle: false,
            hovered_axis: None,
            hovered_back: false,
            hovered_reset: false,
            cursor_position: None,
            modifiers: ModifiersState::empty(),
            scale_factor: 1.0,
            cached_size: initial_size,
            cached_layout: ControlsCalibrationLayout::compute(initial_size.0, initial_size.1),
        }
    }

    pub const fn default_axes() -> [AxisCalibration; 5] {
        [
            AxisCalibration { deadzone: 0.03, exponent: 1.45, live_raw_input: 0.28 },
            AxisCalibration { deadzone: 0.03, exponent: 1.35, live_raw_input: -0.15 },
            AxisCalibration { deadzone: 0.05, exponent: 1.50, live_raw_input: 0.08 },
            AxisCalibration { deadzone: 0.03, exponent: 1.35, live_raw_input: 0.62 },
            AxisCalibration { deadzone: 0.00, exponent: 1.00, live_raw_input: 0.00 },
        ]
    }

    /// True when `vfs-input`'s `AxisMapping::shape` applies to `axis`.
    ///
    /// Toe brakes are pad buttons 6/7 (never shaped); throttle is shaped only in rate mode
    /// (`absolute_throttle == false`).
    pub const fn is_axis_shaped(&self, axis: FlightAxis) -> bool {
        match axis {
            FlightAxis::Pitch | FlightAxis::Roll | FlightAxis::Yaw => true,
            FlightAxis::Throttle => !self.absolute_throttle,
            FlightAxis::ToeBrakes => false,
        }
    }

    pub fn active_calibration(&self) -> AxisCalibration {
        let idx = FlightAxis::ALL.iter().position(|&a| a == self.selected_axis).unwrap_or(0);
        let cal = self.axes[idx];
        if self.is_axis_shaped(self.selected_axis) {
            cal
        } else {
            AxisCalibration { deadzone: 0.0, exponent: 1.0, live_raw_input: cal.live_raw_input }
        }
    }

    pub fn set_scale_factor(&mut self, scale_factor: f64) {
        self.scale_factor = scale_factor.clamp(0.5, 4.0);
    }

    pub fn logical_size(&self, phys_width: u32, phys_height: u32) -> (u32, u32) {
        let lw = ((f64::from(phys_width.max(1)) / self.scale_factor).round() as u32).max(1);
        let lh = ((f64::from(phys_height.max(1)) / self.scale_factor).round() as u32).max(1);
        (lw, lh)
    }

    pub fn ensure_layout(&mut self, logical_width: u32, logical_height: u32) -> &ControlsCalibrationLayout {
        let size = (logical_width.max(1), logical_height.max(1));
        if self.cached_size != size {
            self.cached_size = size;
            self.cached_layout = ControlsCalibrationLayout::compute(size.0, size.1);
            if let Some((cx, cy)) = self.cursor_position {
                self.update_hover(cx, cy);
            }
        }
        &self.cached_layout
    }

    fn update_hover(&mut self, x: f64, y: f64) {
        let contains = |r: &KurboRect| x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1;
        self.hovered_back = contains(&self.cached_layout.back_button_rect);
        self.hovered_reset = contains(&self.cached_layout.reset_button_rect);
        self.hovered_axis = self.cached_layout.axis_row_rects.iter().position(contains);
    }

    pub fn handle_window_event(&mut self, event: &WindowEvent) -> (bool, Option<ControlsAction>) {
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
                let prev = (self.hovered_back, self.hovered_reset, self.hovered_axis);
                self.update_hover(x, y);
                let next = (self.hovered_back, self.hovered_reset, self.hovered_axis);
                (prev != next, None)
            }
            WindowEvent::CursorLeft { .. } => {
                let changed = self.hovered_back || self.hovered_reset || self.hovered_axis.is_some();
                self.cursor_position = None;
                self.hovered_back = false;
                self.hovered_reset = false;
                self.hovered_axis = None;
                (changed, None)
            }
            WindowEvent::MouseInput { button: MouseButton::Left, state: ElementState::Pressed, .. } => {
                if self.hovered_back {
                    return (true, Some(ControlsAction::Back));
                }
                if self.hovered_reset {
                    self.axes = Self::default_axes();
                    return (true, Some(ControlsAction::ResetDefaults));
                }
                if let Some(idx) = self.hovered_axis {
                    let axis = FlightAxis::ALL[idx];
                    self.selected_axis = axis;
                    return (true, Some(ControlsAction::SelectAxis(axis)));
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

    pub(crate) fn handle_key_press(&mut self, code: KeyCode) -> (bool, Option<ControlsAction>) {
        match code {
            KeyCode::Escape => (true, Some(ControlsAction::Back)),
            KeyCode::ArrowDown => {
                let idx = FlightAxis::ALL.iter().position(|&a| a == self.selected_axis).unwrap_or(0);
                let next = FlightAxis::ALL[(idx + 1) % FlightAxis::ALL.len()];
                self.selected_axis = next;
                (true, Some(ControlsAction::SelectAxis(next)))
            }
            KeyCode::ArrowUp => {
                let idx = FlightAxis::ALL.iter().position(|&a| a == self.selected_axis).unwrap_or(0);
                let prev = FlightAxis::ALL[(idx + FlightAxis::ALL.len() - 1) % FlightAxis::ALL.len()];
                self.selected_axis = prev;
                (true, Some(ControlsAction::SelectAxis(prev)))
            }
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                if !self.is_axis_shaped(self.selected_axis) {
                    return (false, None);
                }
                let idx = FlightAxis::ALL.iter().position(|&a| a == self.selected_axis).unwrap_or(0);
                let dir = if code == KeyCode::ArrowRight { 1.0_f32 } else { -1.0_f32 };
                let axis = &mut self.axes[idx];
                let changed = if self.modifiers.shift_key() {
                    let next = (axis.exponent + dir * 0.05).clamp(0.5, 3.5);
                    let diff = (next - axis.exponent).abs() > 1e-6;
                    axis.exponent = next;
                    diff
                } else {
                    let next = (axis.deadzone + dir * 0.01).clamp(0.0, 0.45);
                    let diff = (next - axis.deadzone).abs() > 1e-6;
                    axis.deadzone = next;
                    diff
                };
                if changed {
                    (true, Some(ControlsAction::UpdateAxis(self.selected_axis)))
                } else {
                    (false, None)
                }
            }
            _ => (false, None),
        }
    }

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

    fn encode_logical_scene(
        &self,
        scene: &mut Scene,
        fonts: &mut UiFonts,
        layout: &ControlsCalibrationLayout,
    ) {
        // Right pane background (`PAPER_1`) and left sheet (`PAPER_0`)
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &layout.right_pane_rect);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &layout.sheet_rect);
        scene.stroke(
            &Stroke::new(2.0),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &KurboLine::new(
                (layout.sheet_rect.x1 - 1.0, layout.sheet_rect.y0),
                (layout.sheet_rect.x1 - 1.0, layout.sheet_rect.y1),
            ),
        );

        let content_x0 = layout.axis_row_rects[0].x0;
        let content_x1 = layout.axis_row_rects[0].x1;

        // Back button & peripheral status
        let back_r = layout.back_button_rect;
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            if self.hovered_back { tokens::PAPER_1 } else { tokens::PAPER_RAISED },
            None,
            &RoundedRect::from_rect(back_r, tokens::RADIUS_SM),
        );
        scene.stroke(
            &Stroke::new(tokens::HAIRLINE),
            Affine::IDENTITY,
            tokens::PAPER_RULE_STRONG,
            None,
            &RoundedRect::from_rect(back_r.inset(0.5), tokens::RADIUS_SM),
        );
        fonts.draw_text(
            scene,
            "← Back",
            back_r.x0 + 14.0,
            back_r.y0 + 6.0,
            TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_0),
            None,
        );
        fonts.draw_text_right(
            scene,
            "HID · Calibrated",
            content_x1,
            back_r.y0 + 7.0,
            TextSpec::ui(tokens::TYPE_12, 600, tokens::AVIONICS_GREEN),
        );

        let title_y = back_r.y1 + 16.0;
        fonts.draw_text(
            scene,
            "Controls & calibration",
            content_x0,
            title_y,
            TextSpec::ui(tokens::TYPE_24, 600, tokens::INK_0).with_line_height(1.15),
            None,
        );
        fonts.draw_text(
            scene,
            "Select an axis to inspect physical travel. Deadzone and curve apply to shaped axes.",
            content_x0,
            title_y + 28.0,
            TextSpec::ui(tokens::TYPE_12, 400, tokens::INK_1),
            Some((content_x1 - content_x0) as f32),
        );

        // 5 Axis selector rows
        for (idx, axis) in FlightAxis::ALL.iter().copied().enumerate() {
            let row = layout.axis_row_rects[idx];
            let selected = self.selected_axis == axis;
            let hovered = self.hovered_axis == Some(idx);

            let (bg, fg, sub_fg) = if selected {
                (tokens::SIGN_YELLOW, tokens::SIGN_YELLOW_INK, tokens::INK_0)
            } else if hovered {
                (tokens::PAPER_1, tokens::INK_0, tokens::INK_1)
            } else {
                (tokens::PAPER_RAISED, tokens::INK_0, tokens::INK_2)
            };

            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                bg,
                None,
                &RoundedRect::from_rect(row, tokens::RADIUS_SM),
            );
            scene.stroke(
                &Stroke::new(if selected { tokens::STROKE_STRONG } else { tokens::HAIRLINE }),
                Affine::IDENTITY,
                if selected { tokens::INK_0 } else { tokens::PAPER_RULE_STRONG },
                None,
                &RoundedRect::from_rect(row.inset(0.5), tokens::RADIUS_SM),
            );

            let rx0 = row.x0 + f64::from(tokens::SP_3);
            let rx1 = row.x1 - f64::from(tokens::SP_3);
            let ry0 = row.y0 + 7.0;
            fonts.draw_text(
                scene,
                axis.label(),
                rx0,
                ry0,
                TextSpec::ui(tokens::TYPE_13, if selected { 600 } else { 500 }, fg),
                None,
            );
            fonts.draw_text(
                scene,
                axis.hardware_binding(),
                rx0,
                ry0 + 18.0,
                TextSpec::ui(tokens::TYPE_11, 400, sub_fg),
                None,
            );
            let cal = self.axes[idx];
            let shaped = self.is_axis_shaped(axis);
            let summary_str = if shaped {
                format!("DZ {:.0}% · Exp {:.2}", cal.deadzone * 100.0, cal.exponent)
            } else {
                "Linear · not shaped".to_owned()
            };
            fonts.draw_text_right(
                scene,
                &summary_str,
                rx1,
                ry0 + 8.0,
                TextSpec::data(
                    tokens::TYPE_12,
                    if shaped { 700 } else { 500 },
                    if shaped { fg } else { sub_fg },
                ),
            );
        }

        // Reset button
        let rst = layout.reset_button_rect;
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            if self.hovered_reset { tokens::PAPER_1 } else { tokens::PAPER_RAISED },
            None,
            &RoundedRect::from_rect(rst, tokens::RADIUS_SM),
        );
        scene.stroke(
            &Stroke::new(tokens::STROKE_STRONG),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &RoundedRect::from_rect(rst.inset(0.75), tokens::RADIUS_SM),
        );
        fonts.draw_text(
            scene,
            "Reset axis defaults",
            rst.x0 + f64::from(tokens::SP_4),
            rst.y0 + 12.0,
            TextSpec::ui(tokens::TYPE_15, 500, tokens::INK_0),
            None,
        );

        // Right Pane: Response Curve Canvas (`curve_plot_rect`)
        let plot = layout.curve_plot_rect;
        let cal = self.active_calibration();
        let active_shaped = self.is_axis_shaped(self.selected_axis);
        fonts.draw_text(
            scene,
            self.selected_axis.label(),
            plot.x0,
            plot.y0 - 34.0,
            TextSpec::ui(tokens::TYPE_18, 600, tokens::INK_0),
            None,
        );

        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_RAISED, None, &plot);

        // Map `[-1, 1] x [-1, 1]` into `plot`
        let map_pt = |x: f32, y: f32| -> Point {
            let px = plot.x0 + f64::from((x + 1.0) * 0.5) * plot.width();
            let py = plot.y1 - f64::from((y + 1.0) * 0.5) * plot.height();
            Point::new(px, py)
        };

        // Deadzone vertical band around `x = 0`
        if cal.deadzone > 0.0 {
            let dz_l = map_pt(-cal.deadzone, 1.0).x;
            let dz_r = map_pt(cal.deadzone, -1.0).x;
            let dz_rect = KurboRect::new(dz_l, plot.y0, dz_r, plot.y1);
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &dz_rect);
        }

        // Quarter gridlines & center axes
        for &g in &[-0.5_f32, 0.0, 0.5] {
            let stroke_w = if g == 0.0 { 1.2 } else { 0.8 };
            let color = if g == 0.0 { tokens::PAPER_RULE_STRONG } else { tokens::PAPER_RULE };
            scene.stroke(
                &Stroke::new(stroke_w),
                Affine::IDENTITY,
                color,
                None,
                &KurboLine::new(map_pt(g, -1.0), map_pt(g, 1.0)),
            );
            scene.stroke(
                &Stroke::new(stroke_w),
                Affine::IDENTITY,
                color,
                None,
                &KurboLine::new(map_pt(-1.0, g), map_pt(1.0, g)),
            );
        }

        // Dashed 1:1 linear reference diagonal
        let dash = Stroke::new(1.0).with_dashes(0.0, [5.0, 4.0]);
        scene.stroke(
            &dash,
            Affine::IDENTITY,
            tokens::PAPER_RULE_STRONG,
            None,
            &KurboLine::new(map_pt(-1.0, -1.0), map_pt(1.0, 1.0)),
        );

        // Shaped response curve (`y = cal.evaluate(x)`)
        let mut curve = BezPath::new();
        for step in 0..=80 {
            let x = -1.0 + (step as f32) * (2.0 / 80.0);
            let y = cal.evaluate(x);
            let p = map_pt(x, y);
            if step == 0 {
                curve.move_to(p);
            } else {
                curve.line_to(p);
            }
        }
        scene.stroke(&Stroke::new(3.0), Affine::IDENTITY, tokens::INK_0, None, &curve);

        // Live input crosshair & signage-yellow marker dot
        let live_x = cal.live_raw_input;
        let live_y = cal.evaluate(live_x);
        let live_pt = map_pt(live_x, live_y);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SIGN_YELLOW, None, &Circle::new(live_pt, 6.0));
        scene.stroke(&Stroke::new(2.0), Affine::IDENTITY, tokens::INK_0, None, &Circle::new(live_pt, 6.0));

        scene.stroke(&Stroke::new(1.5), Affine::IDENTITY, tokens::INK_0, None, &plot);

        // 3 parameter cards below the curve plot
        let out_str = format!("{:+.2}", live_y);
        let dz_str =
            if active_shaped { format!("{:.1} %", cal.deadzone * 100.0) } else { "Not shaped".to_owned() };
        let exp_str = if active_shaped { format!("{:.2}", cal.exponent) } else { "Linear".to_owned() };
        let cards: [(&str, &str); 3] = [
            ("Center deadzone", &dz_str),
            ("Sensitivity exponent", &exp_str),
            (if active_shaped { "Live shaped output" } else { "Live linear output" }, &out_str),
        ];
        for (card_r, (k, v)) in layout.param_card_rects.iter().zip(cards.iter()) {
            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                tokens::PAPER_0,
                None,
                &RoundedRect::from_rect(*card_r, tokens::RADIUS_SM),
            );
            scene.stroke(
                &Stroke::new(tokens::HAIRLINE),
                Affine::IDENTITY,
                tokens::PAPER_RULE_STRONG,
                None,
                &RoundedRect::from_rect(card_r.inset(0.5), tokens::RADIUS_SM),
            );
            fonts.draw_text(
                scene,
                k,
                card_r.x0 + f64::from(tokens::SP_3),
                card_r.y0 + 10.0,
                TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_1),
                None,
            );
            fonts.draw_text(
                scene,
                v,
                card_r.x0 + f64::from(tokens::SP_3),
                card_r.y0 + 30.0,
                TextSpec::data(tokens::TYPE_18, 700, tokens::INK_0),
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_calibration_curve_is_monotonic_and_respects_deadzone() {
        let cal = AxisCalibration { deadzone: 0.05, exponent: 1.5, live_raw_input: 0.0 };
        assert_eq!(cal.evaluate(0.0), 0.0);
        assert_eq!(cal.evaluate(0.049), 0.0);
        assert_eq!(cal.evaluate(-0.049), 0.0);
        assert!((cal.evaluate(1.0) - 1.0).abs() < 1e-5);
        assert!((cal.evaluate(-1.0) + 1.0).abs() < 1e-5);
        assert!(cal.evaluate(0.5) > 0.0 && cal.evaluate(0.5) < 0.5);
    }

    #[test]
    fn cursor_left_clears_hover_and_arrows_tune_deadzone_and_exponent() {
        use winit::dpi::PhysicalPosition;

        let mut cal = ControlsCalibration::new();
        let layout = cal.ensure_layout(1920, 1080).clone();
        let back = layout.back_button_rect;
        let (changed, _) = cal.handle_window_event(&WindowEvent::CursorMoved {
            device_id: winit::event::DeviceId::dummy(),
            position: PhysicalPosition::new((back.x0 + back.x1) * 0.5, (back.y0 + back.y1) * 0.5),
        });
        assert!(changed && cal.hovered_back);
        let (left_changed, _) =
            cal.handle_window_event(&WindowEvent::CursorLeft { device_id: winit::event::DeviceId::dummy() });
        assert!(left_changed && !cal.hovered_back && cal.cursor_position.is_none());

        let before = cal.active_calibration();
        assert_eq!(
            cal.handle_key_press(KeyCode::ArrowRight),
            (true, Some(ControlsAction::UpdateAxis(FlightAxis::Pitch)))
        );
        assert!((cal.active_calibration().deadzone - (before.deadzone + 0.01)).abs() < 1e-6);

        cal.modifiers = ModifiersState::SHIFT;
        assert_eq!(
            cal.handle_key_press(KeyCode::ArrowRight),
            (true, Some(ControlsAction::UpdateAxis(FlightAxis::Pitch)))
        );
        assert!((cal.active_calibration().exponent - (before.exponent + 0.05)).abs() < 1e-6);

        // Clamp deadzone at 0.0 and return unchanged when already at floor.
        cal.modifiers = ModifiersState::empty();
        for _ in 0..10 {
            let _ = cal.handle_key_press(KeyCode::ArrowLeft);
        }
        assert_eq!(cal.active_calibration().deadzone, 0.0);
        assert_eq!(cal.handle_key_press(KeyCode::ArrowLeft), (false, None));
    }

    #[test]
    fn unshaped_axes_are_read_only_and_linear() {
        let mut cal = ControlsCalibration::new();
        assert!(cal.is_axis_shaped(FlightAxis::Pitch));
        assert!(cal.is_axis_shaped(FlightAxis::Roll));
        assert!(cal.is_axis_shaped(FlightAxis::Yaw));
        assert!(cal.is_axis_shaped(FlightAxis::Throttle));
        assert!(!cal.is_axis_shaped(FlightAxis::ToeBrakes));

        cal.selected_axis = FlightAxis::ToeBrakes;
        assert_eq!(cal.handle_key_press(KeyCode::ArrowRight), (false, None));
        cal.modifiers = ModifiersState::SHIFT;
        assert_eq!(cal.handle_key_press(KeyCode::ArrowRight), (false, None));
        assert_eq!(cal.active_calibration().deadzone, 0.0);
        assert_eq!(cal.active_calibration().exponent, 1.0);

        cal.absolute_throttle = true;
        assert!(!cal.is_axis_shaped(FlightAxis::Throttle));
        cal.selected_axis = FlightAxis::Throttle;
        cal.modifiers = ModifiersState::empty();
        assert_eq!(cal.handle_key_press(KeyCode::ArrowRight), (false, None));
        assert_eq!(cal.active_calibration().deadzone, 0.0);
        assert_eq!(cal.active_calibration().exponent, 1.0);
    }
}
