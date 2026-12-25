//! World-Map Flight Planner screen matching `docs/design/mockups/03-world-map-planner.html`
//! and `docs/design/ui.md` §5.3.
//!
//! Renders a two-pane layout in `vello` + `parley` + `taffy`:
//! - Left `468 px` printed flight-plan briefing sheet (`PAPER_0`, `2 px` `INK_0` right border)
//!   with route leg table, segmented initial-state selector, weight & balance table, live METAR
//!   strip, and primary signage-yellow launch CTA.
//! - Right procedural VFR sectional chart (hypsometric elevation tints, index contours, rivers/lakes,
//!   airspace rings, VOR compass rose, cased course line, airport symbols & data blocks, and layer
//!   toggles) paired with a bottom `196 px` vertical terrain-clearance profile pane.

use taffy::prelude::*;
use vello::Scene;
use vello::kurbo::{
    Affine, BezPath, Circle, Ellipse, Line as KurboLine, Point, Rect as KurboRect, RoundedRect, Stroke,
};
use vello::peniko::{Color, Fill};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use std::sync::Arc;

use crate::airport_chart::Chart;
use crate::airport_finder::{AirportSource, Finder, MAP_WORDS, fit};
use crate::fonts::{TextSpec, UiFonts, format_thin_grouped_int};
use crate::tokens;

/// Initial aircraft state selectable in the World-Map Flight Planner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitialAircraftState {
    RampColdAndDark,
    RunwayReady,
    FinalApproach,
}

impl InitialAircraftState {
    pub const ALL: [Self; 3] = [Self::RampColdAndDark, Self::RunwayReady, Self::FinalApproach];

    pub const fn segment_label(self) -> &'static str {
        match self {
            Self::RampColdAndDark => "Ramp (cold & dark)",
            Self::RunwayReady => "Runway 22 ready",
            Self::FinalApproach => "KJAC 3 nm final",
        }
    }

    pub const fn launch_button_label(self) -> &'static str {
        match self {
            Self::RampColdAndDark => "Fly from Driggs Ramp (cold & dark)",
            Self::RunwayReady => "Fly from Driggs Runway 22",
            Self::FinalApproach => "Fly KJAC 3 nm final (Runway 19)",
        }
    }
}

/// Interactive chart layer toggles in the top-right map toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartLayer {
    Sectional,
    Airspace,
    NavAids,
    SurfaceWind,
}

impl ChartLayer {
    pub const ALL: [Self; 4] = [Self::Sectional, Self::Airspace, Self::NavAids, Self::SurfaceWind];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Sectional => "Sectional",
            Self::Airspace => "Airspace",
            Self::NavAids => "NavAids",
            Self::SurfaceWind => "Surface wind",
        }
    }
}

/// Runway summary entry for the live airport selector (true heading in degrees, dimensions in feet).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunwayChoice {
    pub id: String,
    pub heading_true_deg: i32,
    pub length_ft: i32,
    pub width_ft: i32,
    /// What it's made of, or empty where nobody says.
    pub surface: String,
    /// Its lights, or empty where nobody says.
    pub lights: String,
    /// How far out a flight can start on final to it, nautical miles: 0 where terrain leaves none.
    pub final_nm: u8,
    /// Which of its values are estimates, or empty.
    pub estimated: String,
}

impl RunwayChoice {
    /// What there is to know of it in a line, but its name: size, surface, final and lights.
    pub fn facts(&self) -> String {
        let length = format_thin_grouped_int(i64::from(self.length_ft));
        let mut facts = vec![format!("{length} × {} ft", self.width_ft)];
        facts.extend([&self.surface, &self.lights].into_iter().filter(|s| !s.is_empty()).cloned());
        facts.push(match self.final_nm {
            0 => "no final: terrain".to_owned(),
            nm => format!("{nm} nm final"),
        });
        if !self.estimated.is_empty() {
            facts.push(format!("est. {}", self.estimated));
        }
        facts.join(" · ")
    }

    /// Formatted briefing line with true heading labeled `T`.
    pub fn display_label(&self) -> String {
        format!(
            "Rwy {} · {:03}°T · {} × {} ft",
            self.id,
            self.heading_true_deg.rem_euclid(360),
            crate::fonts::format_thin_grouped_int(i64::from(self.length_ft)),
            self.width_ft
        )
    }
}

/// Airport summary entry for the live multi-airport selector in [`WorldMapPlanner`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AirportChoice {
    pub icao: String,
    pub name: String,
    pub elevation_ft: i32,
    pub runways: Vec<RunwayChoice>,
    /// Its city and country.
    pub place: String,
    /// Latitude and longitude, degrees.
    pub at: [f64; 2],
    /// Which of its runways to start with.
    pub first_runway: usize,
    /// Why it can't be flown from, where it can't.
    pub unusable: Option<String>,
    /// Its kind and frequency, where it's a radio station and no airport.
    pub station: Option<String>,
}

impl AirportChoice {
    pub fn longest_runway(&self) -> Option<&RunwayChoice> {
        self.runways.iter().rev().max_by_key(|runway| runway.length_ft)
    }
}

/// The airport the hand-drawn Teton chart is of.
const TETON_AIRPORT: &str = "KJAC";
/// How many airports the sheet lists: the chosen one and those nearest it.
const NEARBY: usize = 6;
/// How far a pressed pointer moves before it's dragging the chart, pixels.
const DRAG: f64 = 4.0;
/// Runways listed under the chart: a row's height.
const RUNWAY_ROW: f64 = 18.0;

/// High-level actions emitted by the World-Map Flight Planner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldMapAction {
    /// Return to the screen that opened the map (its label is [`WorldMapPlanner::back_label`]).
    Back,
    SelectInitialState(InitialAircraftState),
    ToggleChartLayer(ChartLayer, bool),
    LaunchFlight(InitialAircraftState),
}

/// Taffy-computed logical-pixel bounding boxes for the World-Map Flight Planner.
#[derive(Clone, Debug)]
pub struct WorldMapLayout {
    pub viewport_rect: KurboRect,
    pub compact_vertical: bool,
    pub sheet_rect: KurboRect,
    pub back_button_rect: KurboRect,
    pub route_box_rect: KurboRect,
    pub leg_rects: [KurboRect; 3],
    pub route_totals_rect: KurboRect,
    pub total_cell_rects: [KurboRect; 4],
    pub state_segment_rects: [KurboRect; 3],
    pub two_col_rects: [KurboRect; 2],
    pub wb_table_rect: KurboRect,
    pub metar_strip_rect: KurboRect,
    pub launch_button_rect: KurboRect,
    pub chart_stage_rect: KurboRect,
    pub search_box_rect: KurboRect,
    pub layer_strip_rect: KurboRect,
    pub layer_button_rects: [KurboRect; 4],
    pub profile_pane_rect: KurboRect,
    pub profile_plot_rect: KurboRect,
}

impl WorldMapLayout {
    /// Computes the World-Map Flight Planner layout for `(width, height)` in logical pixels via `taffy`.
    pub fn compute(width: u32, height: u32) -> Self {
        let vw = width.max(1) as f32;
        let vh = height.max(1) as f32;
        let compact_vertical = vh < 920.0;
        let sheet_w = if vw < 1200.0 { 412.0_f32 } else { 468.0_f32 };
        let pad_x = if vw < 1200.0 { tokens::SP_4 } else { tokens::SP_8 };
        let pad_top = if compact_vertical { tokens::SP_4 } else { tokens::SP_8 };
        let pad_bot = if compact_vertical { tokens::SP_4 } else { tokens::SP_6 };
        let profile_h = if compact_vertical { 154.0_f32 } else { 196.0_f32 };

        let mut tree: TaffyTree<()> = TaffyTree::new();

        // Left sheet children
        let nav_row_node = tree
            .new_leaf(Style {
                size: Size {
                    width: percent(1.0),
                    height: length(if compact_vertical { 32.0 } else { 40.0 }),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy nav row");

        let title_block_node = tree
            .new_leaf(Style {
                size: Size {
                    width: percent(1.0),
                    height: length(if compact_vertical { 44.0 } else { 54.0 }),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy title block");

        let leg_h = if compact_vertical { 44.0_f32 } else { 54.0_f32 };
        let mut leg_nodes = [NodeId::from(0usize); 3];
        for slot in &mut leg_nodes {
            *slot = tree
                .new_leaf(Style {
                    size: Size { width: percent(1.0), height: length(leg_h) },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .expect("taffy leg node");
        }

        let mut tot_nodes = [NodeId::from(0usize); 4];
        for slot in &mut tot_nodes {
            *slot = tree
                .new_leaf(Style {
                    size: Size { width: auto(), height: length(if compact_vertical { 38.0 } else { 44.0 }) },
                    ..Default::default()
                })
                .expect("taffy tot node");
        }

        let totals_node = tree
            .new_with_children(
                Style {
                    display: Display::Grid,
                    size: Size { width: percent(1.0), height: auto() },
                    grid_template_columns: vec![fr(1.0), fr(1.0), fr(1.0), fr(1.0)],
                    grid_template_rows: vec![auto()],
                    padding: Rect {
                        left: length(tokens::SP_3),
                        right: length(tokens::SP_3),
                        top: length(tokens::SP_1),
                        bottom: length(tokens::SP_1),
                    },
                    gap: Size { width: length(tokens::SP_2), height: zero() },
                    ..Default::default()
                },
                &tot_nodes,
            )
            .expect("taffy totals grid");

        let route_box_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                &[leg_nodes[0], leg_nodes[1], leg_nodes[2], totals_node],
            )
            .expect("taffy route box");

        let seg_h = if compact_vertical { 32.0_f32 } else { 36.0_f32 };
        let mut seg_nodes = [NodeId::from(0usize); 3];
        for slot in &mut seg_nodes {
            *slot = tree
                .new_leaf(Style { size: Size { width: auto(), height: length(seg_h) }, ..Default::default() })
                .expect("taffy seg node");
        }

        let seg_group_node = tree
            .new_with_children(
                Style {
                    display: Display::Grid,
                    size: Size { width: percent(1.0), height: auto() },
                    grid_template_columns: vec![fr(1.0), fr(1.0), fr(1.0)],
                    grid_template_rows: vec![auto()],
                    margin: Rect { left: zero(), right: zero(), top: length(20.0), bottom: zero() },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                &seg_nodes,
            )
            .expect("taffy seg group");

        let field_box_h = if compact_vertical { 34.0_f32 } else { 40.0_f32 };
        let col0_node = tree
            .new_leaf(Style {
                size: Size { width: auto(), height: length(field_box_h) },
                ..Default::default()
            })
            .expect("taffy col0");
        let col1_node = tree
            .new_leaf(Style {
                size: Size { width: auto(), height: length(field_box_h) },
                ..Default::default()
            })
            .expect("taffy col1");

        let two_col_node = tree
            .new_with_children(
                Style {
                    display: Display::Grid,
                    size: Size { width: percent(1.0), height: auto() },
                    grid_template_columns: vec![fr(1.0), fr(1.0)],
                    grid_template_rows: vec![auto()],
                    gap: Size { width: length(tokens::SP_3), height: zero() },
                    margin: Rect { left: zero(), right: zero(), top: length(20.0), bottom: zero() },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                &[col0_node, col1_node],
            )
            .expect("taffy two col");

        let wb_table_node = tree
            .new_leaf(Style {
                size: Size {
                    width: percent(1.0),
                    height: length(if compact_vertical { 68.0 } else { 78.0 }),
                },
                margin: Rect { left: zero(), right: zero(), top: length(20.0), bottom: zero() },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy wb table");

        let metar_strip_node = tree
            .new_leaf(Style {
                size: Size {
                    width: percent(1.0),
                    height: length(if compact_vertical { 32.0 } else { 36.0 }),
                },
                margin: Rect { left: zero(), right: zero(), top: length(20.0), bottom: zero() },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy metar strip");

        let plan_top_gap = if compact_vertical { tokens::SP_2 } else { tokens::SP_6 };
        let plan_top_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    size: Size { width: percent(1.0), height: auto() },
                    gap: Size { width: zero(), height: length(plan_top_gap) },
                    ..Default::default()
                },
                &[
                    nav_row_node,
                    title_block_node,
                    route_box_node,
                    seg_group_node,
                    two_col_node,
                    wb_table_node,
                    metar_strip_node,
                ],
            )
            .expect("taffy plan top");

        let launch_btn_node = tree
            .new_leaf(Style {
                size: Size {
                    width: percent(1.0),
                    height: length(if compact_vertical { 40.0 } else { 44.0 }),
                },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy launch button");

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
                        top: length(pad_top),
                        bottom: length(pad_bot),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                &[plan_top_node, launch_btn_node],
            )
            .expect("taffy plan sheet");

        // Right column: chart stage + profile pane
        let chart_stage_node = tree
            .new_leaf(Style {
                flex_grow: 1.0,
                size: Size { width: percent(1.0), height: auto() },
                ..Default::default()
            })
            .expect("taffy chart stage");

        let profile_pane_node = tree
            .new_leaf(Style {
                size: Size { width: percent(1.0), height: length(profile_h) },
                flex_shrink: 0.0,
                ..Default::default()
            })
            .expect("taffy profile pane");

        let chart_col_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    size: Size { width: auto(), height: percent(1.0) },
                    ..Default::default()
                },
                &[chart_stage_node, profile_pane_node],
            )
            .expect("taffy chart col");

        let root_node = tree
            .new_with_children(
                Style {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    size: Size { width: length(vw), height: length(vh) },
                    ..Default::default()
                },
                &[sheet_node, chart_col_node],
            )
            .expect("taffy world map root");

        tree.compute_layout(
            root_node,
            Size { width: AvailableSpace::Definite(vw), height: AvailableSpace::Definite(vh) },
        )
        .expect("taffy compute world map layout");

        let sheet_rect = node_rect(&tree, sheet_node, 0.0, 0.0);
        let top_rect = node_rect(&tree, plan_top_node, sheet_rect.x0, sheet_rect.y0);
        let nav_row_rect = node_rect(&tree, nav_row_node, top_rect.x0, top_rect.y0);
        let back_button_rect =
            KurboRect::new(nav_row_rect.x0, nav_row_rect.y0, nav_row_rect.x0 + 96.0, nav_row_rect.y0 + 28.0);

        let route_box_rect = node_rect(&tree, route_box_node, top_rect.x0, top_rect.y0);
        let leg_rects = leg_nodes.map(|id| node_rect(&tree, id, route_box_rect.x0, route_box_rect.y0));
        let route_totals_rect = node_rect(&tree, totals_node, route_box_rect.x0, route_box_rect.y0);
        let total_cell_rects =
            tot_nodes.map(|id| node_rect(&tree, id, route_totals_rect.x0, route_totals_rect.y0));

        let seg_group_rect = node_rect(&tree, seg_group_node, top_rect.x0, top_rect.y0);
        let state_segment_rects =
            seg_nodes.map(|id| node_rect(&tree, id, seg_group_rect.x0, seg_group_rect.y0));

        let two_col_rect = node_rect(&tree, two_col_node, top_rect.x0, top_rect.y0);
        let two_col_rects = [
            node_rect(&tree, col0_node, two_col_rect.x0, two_col_rect.y0),
            node_rect(&tree, col1_node, two_col_rect.x0, two_col_rect.y0),
        ];

        let wb_table_rect = node_rect(&tree, wb_table_node, top_rect.x0, top_rect.y0);
        let metar_strip_rect = node_rect(&tree, metar_strip_node, top_rect.x0, top_rect.y0);
        let launch_button_rect = node_rect(&tree, launch_btn_node, sheet_rect.x0, sheet_rect.y0);

        let chart_col_rect = node_rect(&tree, chart_col_node, 0.0, 0.0);
        let chart_stage_rect = node_rect(&tree, chart_stage_node, chart_col_rect.x0, chart_col_rect.y0);
        let profile_pane_rect = node_rect(&tree, profile_pane_node, chart_col_rect.x0, chart_col_rect.y0);

        // Floating chart controls inside `chart_stage_rect`
        let tb_y0 = chart_stage_rect.y0 + f64::from(tokens::SP_4);
        let search_w = (chart_stage_rect.width() * 0.32).clamp(210.0, 340.0);
        let search_box_rect = KurboRect::new(
            chart_stage_rect.x0 + f64::from(tokens::SP_4),
            tb_y0,
            chart_stage_rect.x0 + f64::from(tokens::SP_4) + search_w,
            tb_y0 + 40.0,
        );

        let layer_widths = [80.0_f64, 76.0, 74.0, 98.0];
        let layer_total_w: f64 = layer_widths.iter().sum();
        let layer_x1 = chart_stage_rect.x1 - f64::from(tokens::SP_4);
        let layer_x0 = layer_x1 - layer_total_w;
        let layer_strip_rect = KurboRect::new(layer_x0, tb_y0, layer_x1, tb_y0 + 40.0);
        let mut cur_lx = layer_x0;
        let mut layer_button_rects = [KurboRect::ZERO; 4];
        for (i, w) in layer_widths.iter().copied().enumerate() {
            layer_button_rects[i] = KurboRect::new(cur_lx, tb_y0, cur_lx + w, tb_y0 + 40.0);
            cur_lx += w;
        }

        let profile_plot_rect = KurboRect::new(
            profile_pane_rect.x0 + 68.0,
            profile_pane_rect.y0 + 36.0,
            profile_pane_rect.x1 - f64::from(tokens::SP_6),
            profile_pane_rect.y1 - 24.0,
        );

        Self {
            viewport_rect: KurboRect::new(0.0, 0.0, f64::from(vw), f64::from(vh)),
            compact_vertical,
            sheet_rect,
            back_button_rect,
            route_box_rect,
            leg_rects,
            route_totals_rect,
            total_cell_rects,
            state_segment_rects,
            two_col_rects,
            wb_table_rect,
            metar_strip_rect,
            launch_button_rect,
            chart_stage_rect,
            search_box_rect,
            layer_strip_rect,
            layer_button_rects,
            profile_pane_rect,
            profile_plot_rect,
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

/// Interactive World-Map Flight Planner controller and procedural sectional chart renderer.
pub struct WorldMapPlanner {
    pub visible: bool,
    pub initial_state: InitialAircraftState,
    pub layers_enabled: [bool; 4],
    pub metar_text: String,
    hovered_segment: Option<usize>,
    hovered_layer: Option<usize>,
    hovered_back: bool,
    hovered_launch: bool,
    cursor_position: Option<(f64, f64)>,
    scale_factor: f64,
    modifiers: ModifiersState,
    cached_size: (u32, u32),
    cached_layout: WorldMapLayout,
    back_label: &'static str,
    /// Optional active `(icao, runway_id)` supplied by the live host so the start-mode buttons
    /// and launch CTA accurately name the active airport and runway instead of the sample plan.
    active_launch: Option<(String, String)>,
    /// Live airport catalogue populated by `vfs-app` (`vfs_world::airports::airports()`).
    airports: Vec<AirportChoice>,
    selected_airport: usize,
    selected_runway: usize,
    /// Every airport there is to find, where the app has given it.
    source: Option<Arc<dyn AirportSource>>,
    /// The `(icao, runway_id)` being flown, as the host last said it.
    flown: Option<(String, String)>,
    /// Whether the airports listed are still to be looked up.
    unlisted: bool,
    finder: Finder,
    chart: Chart,
    /// Where the pointer was pressed on the chart, and whether it's dragged it since.
    pressed: Option<(Point, bool)>,
}

impl Default for WorldMapPlanner {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldMapPlanner {
    /// The back button's label, naming the screen [`WorldMapAction::Back`] returns to.
    pub fn back_label(&self) -> &'static str {
        self.back_label
    }

    /// Labels the back button for the screen that opened the map (set by the overlay on entry).
    pub fn set_back_label(&mut self, label: &'static str) {
        self.back_label = label;
    }

    /// Active `(icao, runway)` used to label the start-mode segments and launch CTA, if set.
    pub fn active_launch(&self) -> Option<(&str, &str)> {
        self.active_launch.as_ref().map(|(icao, rwy)| (icao.as_str(), rwy.as_str()))
    }

    /// Populates the live airport picker list and synchronizes selection with `active_launch`.
    pub fn set_airports(&mut self, airports: Vec<AirportChoice>) {
        self.airports = airports;
        if let Some((icao, rwy)) = self.active_launch.clone() {
            self.sync_selection_from_launch(&icao, &rwy);
        } else if let Some(first) = self.airports.first() {
            self.selected_airport = 0;
            self.selected_runway = 0;
            if let Some(rwy) = first.runways.first() {
                self.active_launch = Some((first.icao.clone(), rwy.id.clone()));
            }
        }
    }

    pub fn airports(&self) -> &[AirportChoice] {
        &self.airports
    }

    pub fn selected_airport(&self) -> Option<&AirportChoice> {
        self.airports.get(self.selected_airport)
    }

    pub fn selected_runway(&self) -> Option<&RunwayChoice> {
        self.selected_airport()?.runways.get(self.selected_runway)
    }

    /// Returns the currently selected `(icao, runway, initial_state)` for launching a flight.
    pub fn selected_launch(&self) -> Option<(&str, &str, InitialAircraftState)> {
        let state = self.start_state();
        if let (Some(ap), Some(rwy)) = (self.selected_airport(), self.selected_runway())
            && !self.unlisted
        {
            return Some((ap.icao.as_str(), rwy.id.as_str(), state));
        }
        self.active_launch.as_ref().map(|(icao, rwy)| (icao.as_str(), rwy.as_str(), state))
    }

    /// Selects airport index `idx` (clamped), takes the runway it starts with, and updates `active_launch`.
    pub fn select_airport(&mut self, idx: usize) {
        if idx >= self.airports.len() {
            return;
        }
        self.selected_airport = idx;
        let ap = &self.airports[idx];
        self.selected_runway = ap.first_runway;
        let rwy = ap.runways.get(ap.first_runway).map_or("", |r| r.id.as_str());
        self.active_launch = Some((ap.icao.clone(), rwy.to_owned()));
        self.chart.look_at(ap.at);
    }

    /// Selects runway index `idx` on the active airport and updates `active_launch`.
    pub fn select_runway(&mut self, idx: usize) {
        if let Some(ap) = self.airports.get(self.selected_airport)
            && idx < ap.runways.len()
        {
            self.selected_runway = idx;
            self.active_launch = Some((ap.icao.clone(), ap.runways[idx].id.clone()));
        }
    }

    fn sync_selection_from_launch(&mut self, icao: &str, runway: &str) {
        self.unlisted |= self.source.is_some();
        if let Some(a_idx) = self.airports.iter().position(|a| a.icao.eq_ignore_ascii_case(icao)) {
            self.selected_airport = a_idx;
            self.selected_runway = self.airports[a_idx]
                .runways
                .iter()
                .position(|r| r.id.eq_ignore_ascii_case(runway))
                .unwrap_or(0);
        }
    }

    /// Sets the active `(icao, runway)` so start-state buttons and the launch CTA describe the
    /// actual flight start rather than the sample KDIJ/KJAC plan.
    pub fn set_active_launch(&mut self, icao: impl Into<String>, runway: impl Into<String>) {
        let icao = icao.into();
        let runway = runway.into();
        self.sync_selection_from_launch(&icao, &runway);
        self.active_launch = Some((icao, runway));
    }

    /// Label for one initial-state segment button, reflecting [`Self::active_launch`] when set.
    pub fn segment_label_for(&self, state: InitialAircraftState) -> String {
        match &self.active_launch {
            Some((_, rwy)) => match state {
                InitialAircraftState::RampColdAndDark => format!("Cold & dark, Rwy {rwy}"),
                InitialAircraftState::RunwayReady => format!("Runway {rwy} ready"),
                InitialAircraftState::FinalApproach if self.final_nm() == 0 => "No final: terrain".to_owned(),
                InitialAircraftState::FinalApproach => format!("{} nm final, Rwy {rwy}", self.final_nm()),
            },
            None => state.segment_label().to_owned(),
        }
    }

    /// Label for the primary launch CTA, reflecting [`Self::active_launch`] when set.
    pub fn launch_button_label_for(&self, state: InitialAircraftState) -> String {
        let final_nm = self.final_nm();
        match &self.active_launch {
            Some((icao, rwy)) => match state {
                InitialAircraftState::RampColdAndDark => format!("Fly {icao} {rwy}, cold & dark"),
                InitialAircraftState::RunwayReady => format!("Fly {icao} {rwy}, runway ready"),
                InitialAircraftState::FinalApproach if final_nm == 0 => {
                    format!("Fly {icao} {rwy}, runway ready")
                }
                InitialAircraftState::FinalApproach => format!("Fly {icao} {rwy}, {final_nm} nm final"),
            },
            None => state.launch_button_label().to_owned(),
        }
    }

    pub fn new() -> Self {
        let initial_size = (1920, 1080);
        Self {
            visible: true,
            initial_state: InitialAircraftState::RampColdAndDark,
            layers_enabled: [true, true, true, false],
            metar_text: "KJAC 022156Z 19008KT 10SM FEW065 SCT110 11/M02 A3014".to_owned(),
            hovered_segment: None,
            hovered_layer: None,
            hovered_back: false,
            hovered_launch: false,
            cursor_position: None,
            scale_factor: 1.0,
            modifiers: ModifiersState::empty(),
            cached_size: initial_size,
            cached_layout: WorldMapLayout::compute(initial_size.0, initial_size.1),
            back_label: "← Hangar",
            active_launch: None,
            airports: Vec::new(),
            selected_airport: 0,
            selected_runway: 0,
            source: None,
            flown: None,
            unlisted: false,
            finder: Finder::default(),
            chart: Chart::default(),
            pressed: None,
        }
    }

    /// Gives the map every airport `source` has to search, list and chart. It isn't asked for any
    /// until the map is drawn or used.
    pub fn set_airport_source(&mut self, source: Arc<dyn AirportSource>) {
        self.source = Some(source);
        self.unlisted = true;
    }

    /// The `(icao, runway)` being flown.
    pub fn flown(&self) -> Option<(&str, &str)> {
        self.flown.as_ref().map(|(icao, runway)| (icao.as_str(), runway.as_str()))
    }

    /// The flight is now from `icao`'s `runway`, so the map starts with it chosen. It's said every
    /// frame, and only a new one changes the choice.
    pub fn set_flown(&mut self, icao: &str, runway: &str) -> bool {
        if self.flown() == Some((icao, runway)) {
            return false;
        }
        self.flown = Some((icao.to_owned(), runway.to_owned()));
        self.finder.close();
        self.set_active_launch(icao, runway);
        true
    }

    /// Looks up what the map shows, once it's to be seen: the chosen airport and those nearest it,
    /// and every airport's place on the chart.
    fn look_up(&mut self) {
        if !self.unlisted {
            return;
        }
        let Some(source) = self.source.clone() else { return };
        self.unlisted = false;
        if !self.chart.has_points() {
            self.chart.set_points(source.points());
        }
        let (icao, runway) =
            self.active_launch.clone().unwrap_or_else(|| (TETON_AIRPORT.to_owned(), String::new()));
        if let Some(airport) = source.find(&icao) {
            self.list_around(airport, source.as_ref());
            if let Some(found) = self.airports[0].runways.iter().position(|r| r.id == runway) {
                self.selected_runway = found;
            }
            self.name_launch();
        }
    }

    /// Lists `airport`, chosen, and those nearest it, and centers the chart on it.
    fn list_around(&mut self, airport: AirportChoice, source: &dyn AirportSource) {
        let near = source.nearest(airport.at[0], airport.at[1], NEARBY);
        self.chart.look_at(airport.at);
        self.selected_airport = 0;
        self.selected_runway = airport.first_runway.min(airport.runways.len().saturating_sub(1));
        let others = near.into_iter().filter(|other| other.icao != airport.icao).take(NEARBY - 1);
        let others: Vec<AirportChoice> = others.collect();
        self.airports = std::iter::once(airport).chain(others).collect();
    }

    /// Takes the chosen airport and runway as those to launch from.
    fn name_launch(&mut self) {
        if let (Some(airport), Some(runway)) = (self.selected_airport(), self.selected_runway()) {
            self.active_launch = Some((airport.icao.clone(), runway.id.clone()));
        }
    }

    /// Chooses an airport found by searching or on the chart, unless it can't be flown from.
    fn choose(&mut self, airport: AirportChoice) {
        let Some(source) = self.source.clone() else { return };
        if airport.unusable.is_some() || airport.runways.is_empty() {
            return;
        }
        self.finder.close();
        self.list_around(airport, source.as_ref());
        self.name_launch();
    }

    /// Whether the chart is the real one: the hand-drawn Teton chart stays until its airport isn't
    /// the one chosen, or the chart is moved.
    fn charted(&self) -> bool {
        self.source.is_some()
            && (self.chart.moved || self.selected_airport().is_none_or(|a| a.icao != TETON_AIRPORT))
    }

    /// Nautical miles of final the chosen runway has: 3 for one nobody has measured.
    fn final_nm(&self) -> u8 {
        self.selected_runway().map_or(3, |runway| runway.final_nm)
    }

    /// The state a flight starts in: the one chosen, or on the runway where that's a final and
    /// terrain leaves none.
    pub fn start_state(&self) -> InitialAircraftState {
        match self.initial_state {
            InitialAircraftState::FinalApproach if self.final_nm() == 0 => InitialAircraftState::RunwayReady,
            state => state,
        }
    }

    /// Whether a point of the screen is on the chart itself, not on what stands over it.
    fn on_chart(&self, at: Point) -> bool {
        let layout = &self.cached_layout;
        self.source.is_some()
            && layout.chart_stage_rect.contains(at)
            && !layout.search_box_rect.contains(at)
            && !layout.layer_strip_rect.contains(at)
            && self.finder.list_rect(layout.search_box_rect).is_none_or(|list| !list.contains(at))
    }

    /// Takes what's typed on the map: into the search box, which a letter opens. Returns whether it
    /// was taken.
    pub fn type_text(&mut self, text: &str) -> bool {
        let Some(source) = self.source.clone() else { return false };
        // Closed, a digit chooses the initial state and a space does nothing.
        if !self.finder.focused && !text.starts_with(char::is_alphabetic) {
            return false;
        }
        let typed = self.finder.type_text(text, source.as_ref());
        self.finder.focused |= typed;
        typed
    }

    /// Takes a key while the search box has the keyboard: whether it was taken.
    fn finder_key(&mut self, code: KeyCode) -> bool {
        let Some(source) = self.source.clone().filter(|_| self.finder.focused) else { return false };
        match code {
            KeyCode::Escape => self.finder.close(),
            KeyCode::Backspace => self.finder.backspace(source.as_ref()),
            KeyCode::ArrowDown => self.finder.step(1),
            KeyCode::ArrowUp => self.finder.step(-1),
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some(found) = self.finder.highlighted().cloned() {
                    self.choose(found);
                } else if self.finder.query().trim().is_empty() {
                    self.finder.close();
                }
            }
            _ => return false,
        }
        true
    }

    /// Handles a press of the pointer on the search box, its results or the chart: whether it was
    /// one.
    fn press_chart(&mut self, at: Point) -> bool {
        if self.source.is_none() {
            return false;
        }
        let search_box = self.cached_layout.search_box_rect;
        if search_box.contains(at) {
            self.finder.focus();
            return true;
        }
        if let Some(found) = self.finder.result_at(search_box, at).cloned() {
            self.choose(found);
            return true;
        }
        self.finder.focused = false;
        // The real chart has nothing to switch.
        if self.charted() && self.cached_layout.layer_strip_rect.contains(at) {
            return true;
        }
        if self.on_chart(at) {
            self.pressed = Some((at, false));
            return true;
        }
        false
    }

    /// Handles the pointer's moving by `(dx, dy)` to `at` with the chart pressed: whether the chart
    /// moved.
    fn drag_chart(&mut self, at: Point, dx: f64, dy: f64) -> bool {
        let Some((from, dragging)) = &mut self.pressed else { return false };
        let stage = self.cached_layout.chart_stage_rect;
        if *dragging {
            self.chart.drag(stage, dx, dy);
        } else if from.distance(at) >= DRAG {
            *dragging = true;
            let all = at - *from;
            self.chart.drag(stage, all.x, all.y);
        } else {
            return false;
        }
        true
    }

    /// Handles the pointer's release: a press that didn't drag picks the airport under it. Whether
    /// one was picked.
    fn release_chart(&mut self) -> bool {
        let Some((at, false)) = self.pressed.take() else { return false };
        if !self.charted() {
            return false;
        }
        let stage = self.cached_layout.chart_stage_rect;
        let picked = self.chart.pick(stage, at).map(|point| point.code.clone());
        let found = picked.and_then(|code| self.source.as_ref()?.find(&code));
        let some = found.is_some();
        found.into_iter().for_each(|airport| self.choose(airport));
        some
    }

    /// Zooms the chart in about its middle by `steps` of the wheel, or out by less than none.
    pub fn zoom_chart(&mut self, steps: f64) {
        let stage = self.cached_layout.chart_stage_rect;
        self.chart.zoom(stage, stage.center(), steps);
    }

    /// Handles the wheel, `steps` up: over the results it scrolls them, over the chart it zooms.
    fn wheel(&mut self, steps: f64) -> bool {
        let Some((x, y)) = self.cursor_position else { return false };
        let at = Point::new(x, y);
        let list = self.finder.list_rect(self.cached_layout.search_box_rect);
        if list.is_some_and(|list| list.contains(at)) {
            self.finder.scroll(-steps.round() as isize);
        } else if self.on_chart(at) {
            self.chart.zoom(self.cached_layout.chart_stage_rect, at, steps);
        } else {
            return false;
        }
        true
    }

    /// Where the chosen airport's runways are listed under the real chart, each with its place in
    /// the list: down each of up to three columns.
    fn runway_row_rects(&self, layout: &WorldMapLayout) -> Vec<KurboRect> {
        if !self.charted() {
            return Vec::new();
        }
        let count = self.selected_airport().map_or(0, |airport| airport.runways.len());
        let pane = layout.profile_pane_rect;
        let (x0, x1) = (pane.x0 + f64::from(tokens::SP_6), pane.x1 - f64::from(tokens::SP_6));
        let (y0, gap) = (pane.y0 + 40.0, 24.0);
        let rows = ((pane.y1 - 6.0 - y0) / RUNWAY_ROW).floor().max(1.0) as usize;
        let columns = count.div_ceil(rows).clamp(1, 3);
        let wide = (x1 - x0 - gap * (columns - 1) as f64) / columns as f64;
        (0..count.min(rows * columns))
            .map(|i| {
                let x = x0 + (i / rows) as f64 * (wide + gap);
                let y = y0 + (i % rows) as f64 * RUNWAY_ROW;
                KurboRect::new(x, y, x + wide, y + RUNWAY_ROW)
            })
            .collect()
    }

    fn airport_chip_rects(&self, layout: &WorldMapLayout) -> Vec<KurboRect> {
        let n = self.airports.len();
        if n == 0 {
            return Vec::new();
        }
        let area = KurboRect::new(
            layout.route_box_rect.x0 + 8.0,
            layout.route_box_rect.y0 + 22.0,
            layout.route_box_rect.x1 - 8.0,
            layout.route_totals_rect.y0 - 44.0,
        );
        let cols = 3_usize;
        let rows = n.div_ceil(cols).max(1);
        let gap = 5.0;
        let cell_w = ((area.width() - gap * (cols as f64 - 1.0)) / cols as f64).max(40.0);
        let cell_h = ((area.height() - gap * (rows as f64 - 1.0)) / rows as f64).clamp(24.0, 44.0);
        (0..n)
            .map(|i| {
                let r = i / cols;
                let c = i % cols;
                let x0 = area.x0 + (c as f64) * (cell_w + gap);
                let y0 = area.y0 + (r as f64) * (cell_h + gap);
                KurboRect::new(x0, y0, x0 + cell_w, y0 + cell_h)
            })
            .collect()
    }

    fn runway_pill_rects(&self, layout: &WorldMapLayout) -> Vec<KurboRect> {
        let Some(ap) = self.selected_airport() else {
            return Vec::new();
        };
        // One row of up to eight, or two shorter ones.
        let n = ap.runways.len().min(16);
        if n == 0 {
            return Vec::new();
        }
        let y0 = layout.route_totals_rect.y0 - 34.0;
        let rows = if n > 8 { 2.0 } else { 1.0 };
        let n_row = if n > 8 { n.div_ceil(2) } else { n };
        let tall = (28.0 - 2.0 * (rows - 1.0)) / rows;
        let x_start = layout.route_box_rect.x0 + 8.0;
        let x_end = layout.route_box_rect.x1 - 8.0;
        let gap = 4.0;
        let w = ((x_end - x_start - gap * (n_row as f64 - 1.0)) / n_row as f64).max(28.0);
        (0..n)
            .map(|i| {
                let x0 = x_start + ((i % n_row) as f64) * (w + gap);
                let y0 = y0 + (i / n_row) as f64 * (tall + 2.0);
                KurboRect::new(x0, y0, x0 + w, y0 + tall)
            })
            .collect()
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

    pub fn ensure_layout(&mut self, logical_width: u32, logical_height: u32) -> &WorldMapLayout {
        let size = (logical_width.max(1), logical_height.max(1));
        if self.cached_size != size {
            self.cached_size = size;
            self.cached_layout = WorldMapLayout::compute(size.0, size.1);
            if let Some((cx, cy)) = self.cursor_position {
                self.update_hover(cx, cy);
            }
        }
        &self.cached_layout
    }

    fn update_hover(&mut self, x: f64, y: f64) {
        let contains = |r: &KurboRect| x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1;
        self.hovered_back = contains(&self.cached_layout.back_button_rect);
        self.hovered_launch = contains(&self.cached_layout.launch_button_rect);
        self.hovered_segment = self.cached_layout.state_segment_rects.iter().position(contains);
        self.hovered_layer = self.cached_layout.layer_button_rects.iter().position(contains);
        // The real chart has nothing yet for the other layers to show.
        if self.charted() {
            self.hovered_layer = None;
        }
    }

    /// Processes a `winit::event::WindowEvent` and returns `(visual_state_changed, triggered_action)`.
    pub fn handle_window_event(&mut self, event: &WindowEvent) -> (bool, Option<WorldMapAction>) {
        if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
            self.set_scale_factor(*scale_factor);
            return (true, None);
        }
        if !self.visible {
            return (false, None);
        }
        self.look_up();

        match event {
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
                (false, None)
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x / self.scale_factor, position.y / self.scale_factor);
                let (x0, y0) = self.cursor_position.replace((x, y)).unwrap_or((x, y));
                if self.drag_chart(Point::new(x, y), x - x0, y - y0) {
                    return (true, None);
                }
                let prev = (self.hovered_back, self.hovered_launch, self.hovered_segment, self.hovered_layer);
                self.update_hover(x, y);
                let next = (self.hovered_back, self.hovered_launch, self.hovered_segment, self.hovered_layer);
                (prev != next, None)
            }
            WindowEvent::CursorLeft { .. } => {
                let changed = self.hovered_back
                    || self.hovered_launch
                    || self.hovered_segment.is_some()
                    || self.hovered_layer.is_some();
                self.cursor_position = None;
                self.hovered_back = false;
                self.hovered_launch = false;
                self.hovered_segment = None;
                self.hovered_layer = None;
                self.pressed = None;
                (changed, None)
            }
            WindowEvent::MouseInput { button: MouseButton::Left, state: ElementState::Released, .. } => {
                (self.release_chart(), None)
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(*y),
                    MouseScrollDelta::PixelDelta(by) => by.y / self.scale_factor / 40.0,
                };
                (self.wheel(steps), None)
            }
            WindowEvent::MouseInput { button: MouseButton::Left, state: ElementState::Pressed, .. } => {
                if self.hovered_back {
                    return (true, Some(WorldMapAction::Back));
                }
                if self.hovered_launch {
                    return (true, Some(WorldMapAction::LaunchFlight(self.start_state())));
                }
                if let Some((cx, cy)) = self.cursor_position {
                    let pt = Point::new(cx, cy);
                    if self.press_chart(pt) {
                        return (true, None);
                    }
                    let runway =
                        self.runway_row_rects(&self.cached_layout).iter().position(|r| r.contains(pt));
                    if let Some(idx) = runway {
                        self.select_runway(idx);
                        return (true, None);
                    }
                    for (idx, rect) in self.airport_chip_rects(&self.cached_layout).into_iter().enumerate() {
                        if rect.contains(pt) {
                            self.select_airport(idx);
                            return (true, None);
                        }
                    }
                    for (idx, rect) in self.runway_pill_rects(&self.cached_layout).into_iter().enumerate() {
                        if rect.contains(pt) {
                            self.select_runway(idx);
                            return (true, None);
                        }
                    }
                }
                if let Some(seg_idx) = self.hovered_segment {
                    let next_state = InitialAircraftState::ALL[seg_idx];
                    self.initial_state = next_state;
                    return (true, Some(WorldMapAction::SelectInitialState(next_state)));
                }
                if let Some(layer_idx) = self.hovered_layer {
                    self.layers_enabled[layer_idx] = !self.layers_enabled[layer_idx];
                    let layer = ChartLayer::ALL[layer_idx];
                    return (
                        true,
                        Some(WorldMapAction::ToggleChartLayer(layer, self.layers_enabled[layer_idx])),
                    );
                }
                (false, None)
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key, text, state: ElementState::Pressed, .. },
                ..
            } => {
                let code = if let PhysicalKey::Code(code) = physical_key { Some(*code) } else { None };
                if code.is_some_and(|code| self.finder_key(code)) {
                    return (true, None);
                }
                // A shortcut's letter isn't typed.
                let shortcut = self.modifiers.control_key() || self.modifiers.super_key();
                if !shortcut && text.as_ref().is_some_and(|text| self.type_text(text)) {
                    return (true, None);
                }
                code.map_or((false, None), |code| self.key(code))
            }
            _ => (false, None),
        }
    }

    /// Handles a key the search box didn't take.
    fn key(&mut self, code: KeyCode) -> (bool, Option<WorldMapAction>) {
        match code {
            KeyCode::Escape => (true, Some(WorldMapAction::Back)),
            KeyCode::Enter | KeyCode::NumpadEnter => {
                (true, Some(WorldMapAction::LaunchFlight(self.start_state())))
            }
            KeyCode::ArrowDown if !self.airports.is_empty() => {
                self.select_airport((self.selected_airport + 1) % self.airports.len());
                (true, None)
            }
            KeyCode::ArrowUp if !self.airports.is_empty() => {
                self.select_airport((self.selected_airport + self.airports.len() - 1) % self.airports.len());
                (true, None)
            }
            KeyCode::ArrowRight => {
                if let Some(ap) = self.selected_airport()
                    && !ap.runways.is_empty()
                {
                    self.select_runway((self.selected_runway + 1) % ap.runways.len());
                    return (true, None);
                }
                (false, None)
            }
            KeyCode::ArrowLeft => {
                if let Some(ap) = self.selected_airport()
                    && !ap.runways.is_empty()
                {
                    let n = ap.runways.len();
                    self.select_runway((self.selected_runway + n - 1) % n);
                    return (true, None);
                }
                (false, None)
            }
            KeyCode::Digit1 => {
                self.initial_state = InitialAircraftState::RampColdAndDark;
                (true, Some(WorldMapAction::SelectInitialState(self.initial_state)))
            }
            KeyCode::Digit2 => {
                self.initial_state = InitialAircraftState::RunwayReady;
                (true, Some(WorldMapAction::SelectInitialState(self.initial_state)))
            }
            KeyCode::Digit3 => {
                self.initial_state = InitialAircraftState::FinalApproach;
                (true, Some(WorldMapAction::SelectInitialState(self.initial_state)))
            }
            _ => (false, None),
        }
    }

    /// Encodes the World-Map Flight Planner into `scene` for `(phys_width, phys_height)`.
    pub fn build_scene(&mut self, scene: &mut Scene, fonts: &mut UiFonts, phys_width: u32, phys_height: u32) {
        scene.reset();
        if !self.visible {
            return;
        }

        self.look_up();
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

    fn encode_logical_scene(&mut self, scene: &mut Scene, fonts: &mut UiFonts, layout: &WorldMapLayout) {
        let compact = layout.compact_vertical;

        // =========================================================================
        // 1. Right Procedural VFR Sectional Chart (`chart_stage_rect`)
        // =========================================================================
        let charted = self.charted();
        if charted {
            let chosen = self.airports.get(self.selected_airport);
            self.chart.draw(scene, fonts, layout.chart_stage_rect, chosen);
        } else {
            self.encode_sectional_chart(scene, fonts, layout);
        }
        self.encode_chart_controls(scene, fonts, layout, charted);

        // =========================================================================
        // 2. Bottom Vertical Terrain Clearance Profile (`profile_pane_rect`)
        // =========================================================================
        if charted {
            self.encode_runways_pane(scene, fonts, layout);
        } else {
            self.encode_profile_pane(scene, fonts, layout);
        }

        // =========================================================================
        // 3. Left POH / ICAO Flight-Plan Sheet (`sheet_rect`)
        // =========================================================================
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

        let content_x0 = layout.route_box_rect.x0;
        let content_x1 = layout.route_box_rect.x1;

        // 3a. Top navigation row (the back button, labelled for where it goes, + the sectional's name)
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
            self.back_label,
            back_r.x0 + 10.0,
            back_r.y0 + 6.0,
            TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_0),
            None,
        );
        fonts.draw_text_right(
            scene,
            if charted { "VFR · World airports" } else { "VFR · Teton sectional" },
            content_x1,
            back_r.y0 + 7.0,
            TextSpec::ui(tokens::TYPE_12, 400, tokens::INK_2),
        );
        let nav_rule_y = back_r.y1 + if compact { 4.0 } else { 10.0 };
        scene.stroke(
            &Stroke::new(tokens::HAIRLINE),
            Affine::IDENTITY,
            tokens::PAPER_RULE,
            None,
            &KurboLine::new((content_x0, nav_rule_y), (content_x1, nav_rule_y)),
        );

        // 3b. Title & caption
        let title_y = nav_rule_y + if compact { 6.0 } else { 14.0 };
        fonts.draw_text(
            scene,
            "Flight plan",
            content_x0,
            title_y,
            TextSpec::ui(if compact { tokens::TYPE_18 } else { tokens::TYPE_24 }, 600, tokens::INK_0)
                .with_line_height(1.15),
            None,
        );
        fonts.draw_text(
            scene,
            if charted {
                "Click an airport on the chart, or type to find one."
            } else {
                "Click any airport, navaid, or ridge on the chart to insert a leg."
            },
            content_x0,
            title_y + if compact { 22.0 } else { 30.0 },
            TextSpec::ui(tokens::TYPE_12, 400, tokens::INK_2),
            Some((content_x1 - content_x0) as f32),
        );

        // 3c. Live airport & runway selector (when populated) or sample route leg table
        let rb = layout.route_box_rect;
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &RoundedRect::from_rect(rb, tokens::RADIUS_SM),
        );
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &layout.route_totals_rect);

        if !self.airports.is_empty() {
            fonts.draw_text(
                scene,
                "Airports (↑/↓ airport · ←/→ runway)",
                rb.x0 + 8.0,
                rb.y0 + 5.0,
                TextSpec::ui(tokens::TYPE_11, 600, tokens::INK_2),
                None,
            );
            let chip_rects = self.airport_chip_rects(layout);
            for (idx, (ap, rect)) in self.airports.iter().zip(chip_rects.iter()).enumerate() {
                let active = idx == self.selected_airport;
                let rr = RoundedRect::from_rect(*rect, tokens::RADIUS_SM);
                scene.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    if active { tokens::SIGN_YELLOW } else { tokens::PAPER_0 },
                    None,
                    &rr,
                );
                scene.stroke(
                    &Stroke::new(if active { tokens::STROKE_STRONG } else { tokens::HAIRLINE }),
                    Affine::IDENTITY,
                    if active { tokens::INK_0 } else { tokens::PAPER_RULE },
                    None,
                    &rr,
                );
                let ink = if active { tokens::SIGN_YELLOW_INK } else { tokens::INK_0 };
                fonts.draw_text(
                    scene,
                    &ap.icao,
                    rect.x0 + 6.0,
                    rect.y0 + 3.0,
                    TextSpec::data(tokens::TYPE_12, 700, ink),
                    None,
                );
                fonts.draw_text_right(
                    scene,
                    &format!("{} rwy", ap.runways.len()),
                    rect.x1 - 5.0,
                    rect.y0 + 4.0,
                    TextSpec::ui(
                        tokens::TYPE_11,
                        500,
                        if active { tokens::SIGN_YELLOW_INK } else { tokens::INK_2 },
                    ),
                );
                if rect.height() >= 30.0 {
                    let short_name = if self.source.is_some() {
                        let spec = TextSpec::ui(tokens::TYPE_11, 400, tokens::INK_1);
                        fit(fonts, &ap.name, spec, rect.width() as f32 - 10.0)
                    } else {
                        ap.name.chars().take(15).collect()
                    };
                    fonts.draw_text(
                        scene,
                        &short_name,
                        rect.x0 + 6.0,
                        rect.y0 + 17.0,
                        TextSpec::ui(
                            tokens::TYPE_11,
                            400,
                            if active { tokens::SIGN_YELLOW_INK } else { tokens::INK_1 },
                        ),
                        Some((rect.width() - 10.0) as f32),
                    );
                }
            }

            if let Some(ap) = self.selected_airport() {
                let pill_rects = self.runway_pill_rects(layout);
                for (idx, (rwy, rect)) in ap.runways.iter().zip(pill_rects.iter()).enumerate() {
                    let active = idx == self.selected_runway;
                    let rr = RoundedRect::from_rect(*rect, tokens::RADIUS_SM);
                    scene.fill(
                        Fill::NonZero,
                        Affine::IDENTITY,
                        if active { tokens::INK_0 } else { tokens::PAPER_0 },
                        None,
                        &rr,
                    );
                    scene.stroke(
                        &Stroke::new(tokens::HAIRLINE),
                        Affine::IDENTITY,
                        tokens::PAPER_RULE_STRONG,
                        None,
                        &rr,
                    );
                    let ink = if active { tokens::PAPER_0 } else { tokens::INK_0 };
                    fonts.draw_text(
                        scene,
                        &rwy.id,
                        rect.x0 + 5.0,
                        rect.y0 + (0.5 * rect.height() - 8.0).max(0.0),
                        TextSpec::data(tokens::TYPE_11, 700, ink),
                        None,
                    );
                }
            }

            scene.stroke(
                &Stroke::new(tokens::STROKE_STRONG),
                Affine::IDENTITY,
                tokens::INK_0,
                None,
                &KurboLine::new(
                    (layout.route_totals_rect.x0, layout.route_totals_rect.y0 + 0.75),
                    (layout.route_totals_rect.x1, layout.route_totals_rect.y0 + 0.75),
                ),
            );
            let elev_str = self.selected_airport().map_or_else(
                || "—".to_owned(),
                |a| crate::fonts::format_thin_grouped_int(i64::from(a.elevation_ft)),
            );
            let rwy_id = self.selected_runway().map_or("—", |r| r.id.as_str());
            let hdg_str = self
                .selected_runway()
                .map_or_else(|| "—".to_owned(), |r| format!("{:03}°", r.heading_true_deg.rem_euclid(360)));
            let len_str = self.selected_runway().map_or_else(
                || "—".to_owned(),
                |r| crate::fonts::format_thin_grouped_int(i64::from(r.length_ft)),
            );
            let totals_data: [(&str, &str, &str); 4] = [
                ("Field elev", &elev_str, "ft"),
                ("Runway", rwy_id, ""),
                ("True hdg", &hdg_str, "T"),
                ("Length", &len_str, "ft"),
            ];
            for (cell_r, (k, v, u)) in layout.total_cell_rects.iter().zip(totals_data.iter()) {
                let ty = cell_r.y0 + if compact { 4.0 } else { 6.0 };
                fonts.draw_text(
                    scene,
                    k,
                    cell_r.x0,
                    ty,
                    TextSpec::ui(tokens::TYPE_11, 500, tokens::INK_1),
                    None,
                );
                fonts.draw_value_with_unit(
                    scene,
                    (v, TextSpec::data(tokens::TYPE_13, 700, tokens::INK_0)),
                    (u, TextSpec::ui(tokens::TYPE_11, 400, tokens::INK_2)),
                    (cell_r.x0, ty + 14.0),
                    3.0,
                );
            }
        } else {
            let legs_data: [(&str, &str, &str, &str); 3] = [
                (
                    "Depart",
                    "KDIJ · Driggs-Reed Memorial",
                    "Ramp West · Runway 22 advisory",
                    "6\u{202F}231 ft",
                ),
                ("Via", "TETON PASS", "43°29.8'N 110°57.3'W · Pass saddle", "8\u{202F}431 ft"),
                ("Arrive", "KJAC · Jackson Hole", "Runway 19 · Straight-in VFR", "6\u{202F}451 ft"),
            ];

            for (idx, (leg_r, (role, ident, sub, elev))) in
                layout.leg_rects.iter().zip(legs_data.iter()).enumerate()
            {
                let lx0 = leg_r.x0 + f64::from(tokens::SP_3);
                let lx1 = leg_r.x1 - f64::from(tokens::SP_3);
                let ly = leg_r.y0 + if compact { 6.0 } else { 9.0 };
                fonts.draw_text(
                    scene,
                    role,
                    lx0,
                    ly + 1.0,
                    TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_2),
                    None,
                );
                fonts.draw_text(
                    scene,
                    ident,
                    lx0 + 62.0,
                    ly,
                    TextSpec::ui(tokens::TYPE_13, 600, tokens::INK_0).with_line_height(1.15),
                    None,
                );
                fonts.draw_text(
                    scene,
                    sub,
                    lx0 + 62.0,
                    ly + if compact { 16.0 } else { 19.0 },
                    TextSpec::ui(tokens::TYPE_11, 400, tokens::INK_1).with_line_height(1.15),
                    None,
                );
                fonts.draw_text_right(
                    scene,
                    elev,
                    lx1,
                    ly + 1.0,
                    TextSpec::data(tokens::TYPE_12, 400, tokens::INK_1),
                );

                if idx < 2 {
                    scene.stroke(
                        &Stroke::new(tokens::HAIRLINE),
                        Affine::IDENTITY,
                        tokens::PAPER_RULE,
                        None,
                        &KurboLine::new((leg_r.x0, leg_r.y1 - 0.5), (leg_r.x1, leg_r.y1 - 0.5)),
                    );
                }
            }

            // Route totals header rule + 4 cells
            scene.stroke(
                &Stroke::new(tokens::STROKE_STRONG),
                Affine::IDENTITY,
                tokens::INK_0,
                None,
                &KurboLine::new(
                    (layout.route_totals_rect.x0, layout.route_totals_rect.y0 + 0.75),
                    (layout.route_totals_rect.x1, layout.route_totals_rect.y0 + 0.75),
                ),
            );

            let totals_data: [(&str, &str, &str); 4] = [
                ("Distance", "31.4", "nm"),
                ("Time enroute", "26", "min"),
                ("Cruise", "10\u{202F}500", "ft"),
                ("Trip fuel", "3.1", "gal"),
            ];
            for (cell_r, (k, v, u)) in layout.total_cell_rects.iter().zip(totals_data.iter()) {
                let ty = cell_r.y0 + if compact { 4.0 } else { 6.0 };
                fonts.draw_text(
                    scene,
                    k,
                    cell_r.x0,
                    ty,
                    TextSpec::ui(tokens::TYPE_11, 500, tokens::INK_1),
                    None,
                );
                fonts.draw_value_with_unit(
                    scene,
                    (v, TextSpec::data(tokens::TYPE_13, 700, tokens::INK_0)),
                    (u, TextSpec::ui(tokens::TYPE_11, 400, tokens::INK_2)),
                    (cell_r.x0, ty + 14.0),
                    3.0,
                );
            }
        }

        scene.stroke(
            &Stroke::new(tokens::STROKE_STRONG),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &RoundedRect::from_rect(rb.inset(0.75), tokens::RADIUS_SM),
        );

        // 3d. Segmented initial aircraft state selector
        let seg_first = layout.state_segment_rects[0];
        let seg_last = layout.state_segment_rects[2];
        fonts.draw_text(
            scene,
            "Initial aircraft state",
            content_x0,
            seg_first.y0 - 18.0,
            TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_1),
            None,
        );
        let seg_outer = KurboRect::new(seg_first.x0, seg_first.y0, seg_last.x1, seg_last.y1);
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &RoundedRect::from_rect(seg_outer, tokens::RADIUS_SM),
        );

        for (idx, state) in InitialAircraftState::ALL.iter().copied().enumerate() {
            let sr = layout.state_segment_rects[idx];
            let active = self.start_state() == state;
            // Terrain leaves this runway no final to start on.
            let shut = state == InitialAircraftState::FinalApproach && self.final_nm() == 0;
            let hovered = self.hovered_segment == Some(idx) && !shut;

            if active {
                scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SIGN_YELLOW, None, &sr);
            } else if hovered {
                scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &sr);
            }
            if idx > 0 {
                scene.stroke(
                    &Stroke::new(tokens::HAIRLINE),
                    Affine::IDENTITY,
                    tokens::PAPER_RULE_STRONG,
                    None,
                    &KurboLine::new((sr.x0 + 0.5, sr.y0), (sr.x0 + 0.5, sr.y1)),
                );
            }

            let fg = match (active, shut) {
                (true, _) => tokens::SIGN_YELLOW_INK,
                (false, true) => tokens::INK_2,
                (false, false) => tokens::INK_0,
            };
            let weight = if active { 600 } else { 500 };
            let seg_label = self.segment_label_for(state);
            let shaped = fonts.shape(
                &seg_label,
                TextSpec::ui(tokens::TYPE_12, weight, fg).with_line_height(1.15),
                None,
            );
            crate::fonts::draw_layout(
                scene,
                &shaped,
                sr.x0 + (sr.width() - f64::from(shaped.width())) * 0.5,
                sr.y0 + (sr.height() - f64::from(shaped.height())) * 0.5,
            );
        }
        scene.stroke(
            &Stroke::new(tokens::STROKE_STRONG),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &RoundedRect::from_rect(seg_outer.inset(0.75), tokens::RADIUS_SM),
        );

        // 3e. Two-column Aircraft & Cruise Altitude boxes
        let c0 = layout.two_col_rects[0];
        let c1 = layout.two_col_rects[1];
        fonts.draw_text(
            scene,
            "Aircraft",
            c0.x0,
            c0.y0 - 18.0,
            TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_1),
            None,
        );
        fonts.draw_text(
            scene,
            "Cruise altitude",
            c1.x0,
            c1.y0 - 18.0,
            TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_1),
            None,
        );
        for &cr in &[c0, c1] {
            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                tokens::PAPER_RAISED,
                None,
                &RoundedRect::from_rect(cr, tokens::RADIUS_SM),
            );
            scene.stroke(
                &Stroke::new(tokens::HAIRLINE),
                Affine::IDENTITY,
                tokens::PAPER_RULE_STRONG,
                None,
                &RoundedRect::from_rect(cr.inset(0.5), tokens::RADIUS_SM),
            );
        }
        let cy_mid = c0.y0 + (c0.height() - 16.0) * 0.5;
        fonts.draw_text(
            scene,
            "Trainer 180",
            c0.x0 + f64::from(tokens::SP_3),
            cy_mid,
            TextSpec::ui(tokens::TYPE_13, 500, tokens::INK_0),
            None,
        );
        fonts.draw_text_right(
            scene,
            "N180VF",
            c0.x1 - f64::from(tokens::SP_3),
            cy_mid + 1.0,
            TextSpec::data(tokens::TYPE_12, 400, tokens::INK_1),
        );
        fonts.draw_text(
            scene,
            "10\u{202F}500",
            c1.x0 + f64::from(tokens::SP_3),
            cy_mid,
            TextSpec::data(tokens::TYPE_13, 700, tokens::INK_0),
            None,
        );
        fonts.draw_text_right(
            scene,
            "ft MSL",
            c1.x1 - f64::from(tokens::SP_3),
            cy_mid + 1.0,
            TextSpec::ui(tokens::TYPE_12, 400, tokens::INK_2),
        );

        // 3f. Weight & Balance compact table
        let wb = layout.wb_table_rect;
        fonts.draw_text(
            scene,
            "Fuel, payload & center of gravity",
            wb.x0,
            wb.y0 - 18.0,
            TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_1),
            None,
        );
        scene.stroke(
            &Stroke::new(tokens::HAIRLINE),
            Affine::IDENTITY,
            tokens::PAPER_RULE_STRONG,
            None,
            &KurboLine::new((wb.x0, wb.y0 + 0.5), (wb.x1, wb.y0 + 0.5)),
        );
        scene.stroke(
            &Stroke::new(tokens::HAIRLINE),
            Affine::IDENTITY,
            tokens::PAPER_RULE_STRONG,
            None,
            &KurboLine::new((wb.x0, wb.y1 - 0.5), (wb.x1, wb.y1 - 0.5)),
        );

        let wb_rows: [(&str, &str); 3] = [
            ("Usable fuel (72% capacity)", "27.4 gal · 74 kg"),
            ("Pilot, passenger & baggage", "172 kg"),
            ("Ramp mass (max 1\u{202F}157 kg)", "1\u{202F}008 kg · CG 1.01 m"),
        ];
        let row_step = (wb.height() - 12.0) / 3.0;
        for (i, (k, v)) in wb_rows.iter().enumerate() {
            let ry = wb.y0 + 6.0 + (i as f64) * row_step;
            fonts.draw_text(
                scene,
                k,
                wb.x0,
                ry,
                TextSpec::ui(tokens::TYPE_12, if i == 2 { 500 } else { 400 }, tokens::INK_1),
                None,
            );
            fonts.draw_text_right(scene, v, wb.x1, ry, TextSpec::data(tokens::TYPE_12, 700, tokens::INK_0));
        }

        // 3g. Live METAR strip
        let ms = layout.metar_strip_rect;
        fonts.draw_text(
            scene,
            if charted { "Weather & time" } else { "Weather & time (Live METAR · 16:15 local / 22:15 UTC)" },
            ms.x0,
            ms.y0 - 18.0,
            TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_1),
            None,
        );
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::PAPER_1,
            None,
            &RoundedRect::from_rect(ms, tokens::RADIUS_SM),
        );
        scene.stroke(
            &Stroke::new(tokens::HAIRLINE),
            Affine::IDENTITY,
            tokens::PAPER_RULE_STRONG,
            None,
            &RoundedRect::from_rect(ms.inset(0.5), tokens::RADIUS_SM),
        );
        fonts.draw_text(
            scene,
            if charted { "Set in flight, under Weather & time" } else { &self.metar_text },
            ms.x0 + f64::from(tokens::SP_3),
            ms.y0 + (ms.height() - 14.0) * 0.5,
            TextSpec::mono(tokens::TYPE_11, 400, tokens::INK_0),
            Some((ms.width() - 16.0) as f32),
        );

        // 3h. Bottom Launch CTA (`btn-sign`)
        let lb = layout.launch_button_rect;
        scene.stroke(
            &Stroke::new(tokens::HAIRLINE),
            Affine::IDENTITY,
            tokens::PAPER_RULE,
            None,
            &KurboLine::new((lb.x0, lb.y0 - 12.0), (lb.x1, lb.y0 - 12.0)),
        );
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::SIGN_YELLOW,
            None,
            &RoundedRect::from_rect(lb, tokens::RADIUS_SM),
        );
        scene.stroke(
            &Stroke::new(tokens::STROKE_STRONG),
            Affine::IDENTITY,
            tokens::SIGN_YELLOW_INK,
            None,
            &RoundedRect::from_rect(lb.inset(0.75), tokens::RADIUS_SM),
        );
        let launch_label = self.launch_button_label_for(self.start_state());
        let launch_shaped = fonts.shape(
            &launch_label,
            TextSpec::ui(tokens::TYPE_15, 600, tokens::SIGN_YELLOW_INK).with_line_height(1.15),
            None,
        );
        crate::fonts::draw_layout(
            scene,
            &launch_shaped,
            lb.x0 + f64::from(tokens::SP_4),
            lb.y0 + (lb.height() - f64::from(launch_shaped.height())) * 0.5,
        );
        if self.hovered_launch {
            fonts.draw_text_right(
                scene,
                "Enter",
                lb.x1 - f64::from(tokens::SP_4),
                lb.y0 + (lb.height() - 12.0) * 0.5,
                TextSpec::mono(tokens::TYPE_12, 400, tokens::INK_1),
            );
        }
    }

    fn encode_sectional_chart(&self, scene: &mut Scene, fonts: &mut UiFonts, layout: &WorldMapLayout) {
        let stage = layout.chart_stage_rect;
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::TERRAIN_0, None, &stage);

        // Map coordinate helper from `03-world-map-planner.html` SVG viewBox `1452 x 884` into `stage`
        let sx = stage.width() / 1452.0;
        let sy = stage.height() / 884.0;
        let pt = |x: f64, y: f64| -> Point { Point::new(stage.x0 + x * sx, stage.y0 + y * sy) };

        if self.layers_enabled[0] {
            // Hypsometric elevation bands of the Teton Range running N-S down center
            draw_polygon(
                scene,
                &[
                    pt(360.0, 0.0),
                    pt(910.0, 0.0),
                    pt(870.0, 290.0),
                    pt(830.0, 520.0),
                    pt(885.0, 730.0),
                    pt(920.0, 884.0),
                    pt(310.0, 884.0),
                    pt(375.0, 650.0),
                    pt(390.0, 420.0),
                    pt(340.0, 180.0),
                ],
                tokens::TERRAIN_1,
                Some((tokens::CONTOUR, 1.0)),
            );
            draw_polygon(
                scene,
                &[
                    pt(435.0, 0.0),
                    pt(835.0, 0.0),
                    pt(795.0, 280.0),
                    pt(755.0, 515.0),
                    pt(795.0, 735.0),
                    pt(830.0, 884.0),
                    pt(405.0, 884.0),
                    pt(455.0, 660.0),
                    pt(465.0, 425.0),
                    pt(420.0, 185.0),
                ],
                tokens::TERRAIN_2,
                Some((tokens::CONTOUR, 1.0)),
            );
            draw_polygon(
                scene,
                &[
                    pt(495.0, 0.0),
                    pt(775.0, 0.0),
                    pt(742.0, 275.0),
                    pt(706.0, 505.0),
                    pt(650.0, 585.0),
                    pt(565.0, 580.0),
                    pt(515.0, 430.0),
                    pt(485.0, 190.0),
                ],
                tokens::TERRAIN_3,
                Some((tokens::CONTOUR, 1.0)),
            );
            draw_polygon(
                scene,
                &[
                    pt(555.0, 665.0),
                    pt(695.0, 665.0),
                    pt(745.0, 765.0),
                    pt(760.0, 884.0),
                    pt(490.0, 884.0),
                    pt(520.0, 750.0),
                ],
                tokens::TERRAIN_3,
                Some((tokens::CONTOUR, 1.0)),
            );
            draw_polygon(
                scene,
                &[
                    pt(552.0, 30.0),
                    pt(725.0, 30.0),
                    pt(698.0, 265.0),
                    pt(668.0, 475.0),
                    pt(618.0, 535.0),
                    pt(568.0, 450.0),
                    pt(540.0, 210.0),
                ],
                tokens::TERRAIN_4,
                Some((tokens::CONTOUR, 1.0)),
            );
            draw_polygon(
                scene,
                &[pt(596.0, 150.0), pt(676.0, 150.0), pt(664.0, 365.0), pt(618.0, 415.0), pt(585.0, 330.0)],
                tokens::TERRAIN_5,
                Some((tokens::CONTOUR_STRONG, 1.2)),
            );

            // Eastern Gros Ventre foothills
            draw_polygon(
                scene,
                &[
                    pt(1165.0, 0.0),
                    pt(1452.0, 0.0),
                    pt(1452.0, 884.0),
                    pt(1190.0, 884.0),
                    pt(1140.0, 630.0),
                    pt(1185.0, 360.0),
                    pt(1130.0, 150.0),
                ],
                tokens::TERRAIN_1,
                Some((tokens::CONTOUR, 1.0)),
            );
            draw_polygon(
                scene,
                &[
                    pt(1265.0, 90.0),
                    pt(1452.0, 90.0),
                    pt(1452.0, 790.0),
                    pt(1280.0, 790.0),
                    pt(1235.0, 580.0),
                    pt(1275.0, 330.0),
                ],
                tokens::TERRAIN_2,
                Some((tokens::CONTOUR, 1.0)),
            );
        }

        // Hydrography: Jackson Lake, Jenny Lake, Snake River, Teton River
        draw_polygon(
            scene,
            &[
                pt(835.0, 0.0),
                pt(985.0, 0.0),
                pt(965.0, 145.0),
                pt(925.0, 195.0),
                pt(862.0, 175.0),
                pt(845.0, 88.0),
            ],
            tokens::CHART_WATER,
            Some((tokens::CHART_SHORE, 1.5)),
        );
        let jenny = Ellipse::new(pt(788.0, 288.0), (22.0 * sx, 34.0 * sy), 0.0);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::CHART_WATER, None, &jenny);
        scene.stroke(&Stroke::new(1.3), Affine::IDENTITY, tokens::CHART_SHORE, None, &jenny);

        let mut snake = BezPath::new();
        snake.move_to(pt(936.0, 192.0));
        snake.curve_to(pt(985.0, 260.0), pt(1020.0, 335.0), pt(995.0, 418.0));
        snake.curve_to(pt(972.0, 495.0), pt(940.0, 565.0), pt(924.0, 655.0));
        snake.curve_to(pt(908.0, 740.0), pt(885.0, 815.0), pt(860.0, 884.0));
        scene.stroke(&Stroke::new(9.0), Affine::IDENTITY, tokens::CHART_SHORE, None, &snake);
        scene.stroke(&Stroke::new(6.0), Affine::IDENTITY, tokens::CHART_WATER, None, &snake);

        let mut teton_river = BezPath::new();
        teton_river.move_to(pt(188.0, 884.0));
        teton_river.curve_to(pt(202.0, 710.0), pt(196.0, 530.0), pt(170.0, 350.0));
        teton_river.curve_to(pt(148.0, 200.0), pt(135.0, 95.0), pt(118.0, 0.0));
        scene.stroke(&Stroke::new(5.0), Affine::IDENTITY, tokens::CHART_SHORE, None, &teton_river);
        scene.stroke(&Stroke::new(3.0), Affine::IDENTITY, tokens::CHART_WATER, None, &teton_river);

        // Valley highway landmark
        draw_polyline(
            scene,
            &[
                pt(250.0, 884.0),
                pt(268.0, 455.0),
                pt(465.0, 575.0),
                pt(615.0, 624.0),
                pt(895.0, 642.0),
                pt(958.0, 492.0),
                pt(1035.0, 230.0),
                pt(1075.0, 0.0),
            ],
            tokens::CHART_ROAD,
            2.0,
        );

        // Lat/Lon Graticule
        for &gy in &[220.0, 660.0] {
            scene.stroke(
                &Stroke::new(0.9),
                Affine::IDENTITY,
                tokens::PAPER_RULE_STRONG,
                None,
                &KurboLine::new(pt(0.0, gy), pt(1452.0, gy)),
            );
        }
        for &gx in &[330.0, 990.0] {
            scene.stroke(
                &Stroke::new(0.9),
                Affine::IDENTITY,
                tokens::PAPER_RULE_STRONG,
                None,
                &KurboLine::new(pt(gx, 0.0), pt(gx, 884.0)),
            );
        }
        let grat_spec = TextSpec::data(tokens::TYPE_11, 400, tokens::INK_1);
        let p_lat1 = pt(12.0, 202.0);
        let p_lat2 = pt(12.0, 642.0);
        let p_lon1 = pt(336.0, 862.0);
        let p_lon2 = pt(996.0, 862.0);
        fonts.draw_text(scene, "43°45'N", p_lat1.x, p_lat1.y, grat_spec, None);
        fonts.draw_text(scene, "43°30'N", p_lat2.x, p_lat2.y, grat_spec, None);
        fonts.draw_text(scene, "111°00'W", p_lon1.x, p_lon1.y, grat_spec, None);
        fonts.draw_text(scene, "110°45'W", p_lon2.x, p_lon2.y, grat_spec, None);

        // Maximum Elevation Figures (MEF) in quadrangle centers, authentic chart blue
        for (mx, my, maj, min_d) in
            [(150.0, 310.0, "9", "2"), (645.0, 435.0, "14", "1"), (1220.0, 300.0, "11", "6")]
        {
            let mp = pt(mx, my);
            let (mw, _) = fonts.draw_text(
                scene,
                maj,
                mp.x,
                mp.y,
                TextSpec::ui(tokens::TYPE_32, 600, tokens::CHART_BLUE).with_line_height(1.0),
                None,
            );
            fonts.draw_text(
                scene,
                min_d,
                mp.x + f64::from(mw) + 1.0,
                mp.y - 2.0,
                TextSpec::ui(tokens::TYPE_18, 600, tokens::CHART_BLUE).with_line_height(1.0),
                None,
            );
        }

        // Grand Teton spot elevation
        let gt_pt = pt(634.0, 296.0);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::INK_0, None, &Circle::new(gt_pt, 3.0));
        fonts.draw_text(
            scene,
            "13775 · GRAND TETON",
            gt_pt.x + 8.0,
            gt_pt.y - 7.0,
            TextSpec::data(tokens::TYPE_12, 700, tokens::INK_0),
            None,
        );

        let kdij_pt = pt(268.0, 455.0);
        let pass_pt = pt(615.0, 624.0);
        let kjac_pt = pt(964.0, 468.0);

        // Airspace layer (Class D cylinder + ceiling box `[75]` + Class E ring)
        if self.layers_enabled[1] {
            scene.stroke(
                &Stroke::new(4.0),
                Affine::IDENTITY,
                tokens::CHART_MAGENTA,
                None,
                &Circle::new(kdij_pt, 72.0 * sx.min(sy)),
            );
            let class_d_stroke = Stroke::new(2.2).with_dashes(0.0, [9.0, 6.0]);
            scene.stroke(
                &class_d_stroke,
                Affine::IDENTITY,
                tokens::CHART_BLUE,
                None,
                &Circle::new(kjac_pt, 120.0 * sx.min(sy)),
            );
            let ceil_tl = pt(1032.0, 514.0);
            let ceil_rect = KurboRect::new(ceil_tl.x, ceil_tl.y, ceil_tl.x + 36.0, ceil_tl.y + 22.0);
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &ceil_rect);
            scene.stroke(&Stroke::new(1.5), Affine::IDENTITY, tokens::CHART_BLUE, None, &ceil_rect);
            fonts.draw_text(
                scene,
                "75",
                ceil_rect.x0 + 9.0,
                ceil_rect.y0 + 3.0,
                TextSpec::data(tokens::TYPE_13, 700, tokens::CHART_BLUE),
                None,
            );
        }

        // NavAids layer (JAC VOR-DME compass rose + data box)
        if self.layers_enabled[2] {
            scene.stroke(
                &Stroke::new(1.2),
                Affine::IDENTITY,
                tokens::CHART_BLUE,
                None,
                &Circle::new(kjac_pt, 62.0 * sx.min(sy)),
            );
            let vor_tl = pt(846.0, 348.0);
            let vor_rect = KurboRect::new(vor_tl.x, vor_tl.y, vor_tl.x + 148.0, vor_tl.y + 40.0);
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &vor_rect);
            scene.stroke(&Stroke::new(1.2), Affine::IDENTITY, tokens::CHART_BLUE, None, &vor_rect);
            fonts.draw_text(
                scene,
                "JACKSON 115.4 JAC",
                vor_rect.x0 + 6.0,
                vor_rect.y0 + 4.0,
                TextSpec::data(tokens::TYPE_11, 700, tokens::CHART_BLUE),
                None,
            );
            fonts.draw_text(
                scene,
                "Ch 101 · VOR-DME",
                vor_rect.x0 + 6.0,
                vor_rect.y0 + 20.0,
                TextSpec::data(tokens::TYPE_11, 400, tokens::CHART_BLUE),
                None,
            );
        }

        // Plotted VFR course polyline (`KDIJ -> TETON PASS -> KJAC`, cased yellow-on-black)
        draw_polyline(scene, &[kdij_pt, pass_pt, kjac_pt], tokens::INK_0, 6.0);
        draw_polyline(scene, &[kdij_pt, pass_pt, kjac_pt], tokens::SIGN_YELLOW, 3.2);

        // Leg 1 & Leg 2 callout pills
        for (lx, ly, text) in [(425.0, 532.0, "128° · 16.8 nm"), (796.0, 544.0, "054° · 14.6 nm")] {
            let c = pt(lx, ly);
            let pill = KurboRect::new(c.x - 64.0, c.y - 14.0, c.x + 64.0, c.y + 14.0);
            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                tokens::INK_0,
                None,
                &RoundedRect::from_rect(pill, tokens::RADIUS_SM),
            );
            scene.stroke(
                &Stroke::new(1.5),
                Affine::IDENTITY,
                tokens::SIGN_YELLOW,
                None,
                &RoundedRect::from_rect(pill.inset(0.75), tokens::RADIUS_SM),
            );
            let shaped = fonts.shape(text, TextSpec::data(tokens::TYPE_12, 700, tokens::SIGN_YELLOW), None);
            crate::fonts::draw_layout(
                scene,
                &shaped,
                pill.x0 + (pill.width() - f64::from(shaped.width())) * 0.5,
                pill.y0 + (pill.height() - f64::from(shaped.height())) * 0.5,
            );
        }

        // Waypoint: TETON PASS diamond + callout box
        draw_polygon(
            scene,
            &[
                Point::new(pass_pt.x, pass_pt.y - 9.0),
                Point::new(pass_pt.x + 9.0, pass_pt.y),
                Point::new(pass_pt.x, pass_pt.y + 9.0),
                Point::new(pass_pt.x - 9.0, pass_pt.y),
            ],
            tokens::SIGN_YELLOW,
            Some((tokens::INK_0, 2.0)),
        );
        let pass_box = KurboRect::new(pass_pt.x - 68.0, pass_pt.y + 14.0, pass_pt.x + 68.0, pass_pt.y + 48.0);
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &RoundedRect::from_rect(pass_box, tokens::RADIUS_SM),
        );
        scene.stroke(
            &Stroke::new(1.5),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &RoundedRect::from_rect(pass_box.inset(0.75), tokens::RADIUS_SM),
        );
        fonts.draw_text(
            scene,
            "TETON PASS",
            pass_box.x0 + 26.0,
            pass_box.y0 + 3.0,
            TextSpec::data(tokens::TYPE_11, 700, tokens::INK_0),
            None,
        );
        fonts.draw_text(
            scene,
            "Pass 8\u{202F}431 ft MSL",
            pass_box.x0 + 16.0,
            pass_box.y0 + 18.0,
            TextSpec::data(tokens::TYPE_11, 400, tokens::INK_1),
            None,
        );

        // Non-towered departure airport: KDIJ (chart magenta symbol + runway 04/22 tick + data block)
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::CHART_MAGENTA, None, &Circle::new(kdij_pt, 15.0));
        scene.stroke(
            &Stroke::new(3.8),
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &KurboLine::new((kdij_pt.x - 9.0, kdij_pt.y + 9.0), (kdij_pt.x + 9.0, kdij_pt.y - 9.0)),
        );
        let kdij_box = KurboRect::new(
            (kdij_pt.x - 148.0).max(stage.x0 + 8.0),
            kdij_pt.y - 64.0,
            (kdij_pt.x - 148.0).max(stage.x0 + 8.0) + 196.0,
            kdij_pt.y - 22.0,
        );
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &RoundedRect::from_rect(kdij_box, tokens::RADIUS_SM),
        );
        scene.stroke(
            &Stroke::new(1.5),
            Affine::IDENTITY,
            tokens::CHART_MAGENTA,
            None,
            &RoundedRect::from_rect(kdij_box.inset(0.75), tokens::RADIUS_SM),
        );
        fonts.draw_text(
            scene,
            "DRIGGS-REED (KDIJ)",
            kdij_box.x0 + 8.0,
            kdij_box.y0 + 4.0,
            TextSpec::data(tokens::TYPE_12, 700, tokens::CHART_MAGENTA),
            None,
        );
        fonts.draw_text(
            scene,
            "6231 * L 73  122.7",
            kdij_box.x0 + 8.0,
            kdij_box.y0 + 21.0,
            TextSpec::data(tokens::TYPE_11, 400, tokens::CHART_MAGENTA),
            None,
        );

        // Towered destination airport: KJAC (chart blue symbol + runway 01/19 tick + data block)
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::CHART_BLUE, None, &Circle::new(kjac_pt, 16.0));
        scene.stroke(
            &Stroke::new(4.0),
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &KurboLine::new((kjac_pt.x + 3.0, kjac_pt.y - 12.0), (kjac_pt.x - 3.0, kjac_pt.y + 12.0)),
        );
        let kjac_box_x0 = (kjac_pt.x + 22.0).min(stage.x1 - 224.0);
        let kjac_box = KurboRect::new(kjac_box_x0, kjac_pt.y - 32.0, kjac_box_x0 + 216.0, kjac_pt.y + 12.0);
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &RoundedRect::from_rect(kjac_box, tokens::RADIUS_SM),
        );
        scene.stroke(
            &Stroke::new(1.5),
            Affine::IDENTITY,
            tokens::CHART_BLUE,
            None,
            &RoundedRect::from_rect(kjac_box.inset(0.75), tokens::RADIUS_SM),
        );
        fonts.draw_text(
            scene,
            "JACKSON HOLE (KJAC)",
            kjac_box.x0 + 8.0,
            kjac_box.y0 + 4.0,
            TextSpec::data(tokens::TYPE_12, 700, tokens::CHART_BLUE),
            None,
        );
        fonts.draw_text(
            scene,
            "CTAF 118.075 * 6451 L 63",
            kjac_box.x0 + 8.0,
            kjac_box.y0 + 21.0,
            TextSpec::data(tokens::TYPE_11, 400, tokens::CHART_BLUE),
            None,
        );

        // Bottom-right scale bar (`0 — 5 — 10 nm`)
        let sb_rect = KurboRect::new(stage.x1 - 228.0, stage.y1 - 50.0, stage.x1 - 16.0, stage.y1 - 14.0);
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &RoundedRect::from_rect(sb_rect, tokens::RADIUS_SM),
        );
        scene.stroke(
            &Stroke::new(1.5),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &RoundedRect::from_rect(sb_rect.inset(0.75), tokens::RADIUS_SM),
        );
        let sb_y = sb_rect.y1 - 10.0;
        let sb_x0 = sb_rect.x0 + 14.0;
        let sb_x1 = sb_rect.x1 - 18.0;
        let sb_xm = (sb_x0 + sb_x1) * 0.5;
        scene.stroke(
            &Stroke::new(2.0),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &KurboLine::new((sb_x0, sb_y), (sb_x1, sb_y)),
        );
        for &tx in &[sb_x0, sb_xm, sb_x1] {
            scene.stroke(
                &Stroke::new(1.8),
                Affine::IDENTITY,
                tokens::INK_0,
                None,
                &KurboLine::new((tx, sb_y - 6.0), (tx, sb_y + 4.0)),
            );
        }
        let sb_spec = TextSpec::data(tokens::TYPE_11, 400, tokens::INK_0);
        fonts.draw_text(scene, "0", sb_x0 - 2.0, sb_rect.y0 + 4.0, sb_spec, None);
        fonts.draw_text(scene, "5", sb_xm - 3.0, sb_rect.y0 + 4.0, sb_spec, None);
        fonts.draw_text(scene, "10 nm", sb_x1 - 24.0, sb_rect.y0 + 4.0, sb_spec, None);
    }

    /// Floating top chart controls (`search_box_rect` + `layer_strip_rect`), over either chart.
    fn encode_chart_controls(
        &self,
        scene: &mut Scene,
        fonts: &mut UiFonts,
        layout: &WorldMapLayout,
        charted: bool,
    ) {
        let sbox = layout.search_box_rect;
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &RoundedRect::from_rect(sbox, tokens::RADIUS_SM),
        );
        scene.stroke(
            &Stroke::new(tokens::STROKE_STRONG),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &RoundedRect::from_rect(sbox.inset(0.75), tokens::RADIUS_SM),
        );
        if self.source.is_some() {
            self.finder.draw(scene, fonts, sbox, MAP_WORDS);
        } else {
            fonts.draw_text(
                scene,
                "Find airport, VOR, or coordinates…",
                sbox.x0 + f64::from(tokens::SP_3),
                sbox.y0 + (sbox.height() - 16.0) * 0.5,
                TextSpec::ui(tokens::TYPE_13, 400, tokens::INK_1),
                None,
            );
        }

        let lstrip = layout.layer_strip_rect;
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            tokens::PAPER_RAISED,
            None,
            &RoundedRect::from_rect(lstrip, tokens::RADIUS_SM),
        );
        for (idx, layer) in ChartLayer::ALL.iter().copied().enumerate() {
            let lr = layout.layer_button_rects[idx];
            // The real chart is one layer; it has nothing yet for the others to show.
            let on = if charted { idx == 0 } else { self.layers_enabled[idx] };
            let hovered = self.hovered_layer == Some(idx);
            if on {
                scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::INK_0, None, &lr);
            } else if hovered {
                scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_1, None, &lr);
            }
            if idx > 0 {
                scene.stroke(
                    &Stroke::new(tokens::HAIRLINE),
                    Affine::IDENTITY,
                    tokens::PAPER_RULE_STRONG,
                    None,
                    &KurboLine::new((lr.x0 + 0.5, lr.y0), (lr.x0 + 0.5, lr.y1)),
                );
            }
            let fg = match (on, charted) {
                (true, _) => tokens::PAPER_0,
                (false, true) => tokens::INK_2,
                (false, false) => tokens::INK_0,
            };
            let shaped = fonts.shape(
                if charted && idx == 0 { "Airports" } else { layer.label() },
                TextSpec::ui(tokens::TYPE_12, 500, fg).with_line_height(1.1),
                None,
            );
            crate::fonts::draw_layout(
                scene,
                &shaped,
                lr.x0 + (lr.width() - f64::from(shaped.width())) * 0.5,
                lr.y0 + (lr.height() - f64::from(shaped.height())) * 0.5,
            );
        }
        scene.stroke(
            &Stroke::new(tokens::STROKE_STRONG),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &RoundedRect::from_rect(lstrip.inset(0.75), tokens::RADIUS_SM),
        );
    }

    /// Under the real chart, the chosen airport's runways as the database has them.
    fn encode_runways_pane(&self, scene: &mut Scene, fonts: &mut UiFonts, layout: &WorldMapLayout) {
        let pane = layout.profile_pane_rect;
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &pane);
        let rule = KurboLine::new((pane.x0, pane.y0 + 1.0), (pane.x1, pane.y0 + 1.0));
        scene.stroke(&Stroke::new(2.0), Affine::IDENTITY, tokens::INK_0, None, &rule);
        let Some(airport) = self.selected_airport() else { return };
        let (x0, x1) = (pane.x0 + f64::from(tokens::SP_6), pane.x1 - f64::from(tokens::SP_6));
        let y = pane.y0 + f64::from(tokens::SP_3);
        let place = TextSpec::ui(tokens::TYPE_12, 500, tokens::INK_1);
        let place_width = fonts.draw_text_right(scene, &airport.place, x1, y + 1.0, place).0;
        let title = TextSpec::ui(tokens::TYPE_15, 600, tokens::INK_0);
        let room = (x1 - x0) as f32 - place_width - 24.0;
        let name = fit(fonts, &format!("Runways at {}", airport.name), title, room);
        fonts.draw_text(scene, &name, x0, y, title, None);
        let rects = self.runway_row_rects(layout);
        for (index, (runway, rect)) in airport.runways.iter().zip(&rects).enumerate() {
            let chosen = index == self.selected_runway;
            if chosen {
                let row = KurboRect::new(rect.x0 - 6.0, rect.y0, rect.x1 + 6.0, rect.y1);
                scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SIGN_YELLOW, None, &row);
            }
            let ink = if chosen { tokens::SIGN_YELLOW_INK } else { tokens::INK_0 };
            let id = TextSpec::data(tokens::TYPE_12, 700, ink);
            fonts.draw_text(scene, &runway.id, rect.x0, rect.y0 + 2.0, id, None);
            let facts = TextSpec::ui(tokens::TYPE_12, 500, ink);
            let text = fit(fonts, &runway.facts(), facts, (rect.width() - 40.0) as f32);
            fonts.draw_text(scene, &text, rect.x0 + 40.0, rect.y0 + 1.5, facts, None);
        }
    }

    fn encode_profile_pane(&self, scene: &mut Scene, fonts: &mut UiFonts, layout: &WorldMapLayout) {
        let pane = layout.profile_pane_rect;
        let plot = layout.profile_plot_rect;

        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_0, None, &pane);
        scene.stroke(
            &Stroke::new(2.0),
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &KurboLine::new((pane.x0, pane.y0 + 1.0), (pane.x1, pane.y0 + 1.0)),
        );

        let hdr_y = pane.y0 + f64::from(tokens::SP_3);
        fonts.draw_text(
            scene,
            "Vertical terrain profile (2 nm corridor)",
            pane.x0 + f64::from(tokens::SP_6),
            hdr_y,
            TextSpec::ui(tokens::TYPE_15, 600, tokens::INK_0),
            None,
        );
        fonts.draw_text_right(
            scene,
            "Minimum terrain clearance: 2\u{202F}069 ft over Teton Pass",
            pane.x1 - f64::from(tokens::SP_6),
            hdr_y + 1.0,
            TextSpec::ui(tokens::TYPE_12, 500, tokens::AVIONICS_GREEN),
        );

        // Plot box (`PAPER_RAISED` + `PAPER_RULE_STRONG` border)
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_RAISED, None, &plot);

        // Altitude gridlines (`12 000`, `10 000`, `8 000`, `6 000` ft)
        let py = |norm_y: f64| -> f64 { plot.y0 + norm_y * plot.height() };
        let px = |norm_x: f64| -> f64 { plot.x0 + norm_x * plot.width() };

        for (norm_y, label) in
            [(0.18, "12\u{202F}000"), (0.45, "10\u{202F}000"), (0.72, "8\u{202F}000"), (0.96, "6\u{202F}000")]
        {
            let gy = py(norm_y);
            if norm_y < 0.90 {
                scene.stroke(
                    &Stroke::new(tokens::HAIRLINE),
                    Affine::IDENTITY,
                    tokens::PAPER_RULE,
                    None,
                    &KurboLine::new((plot.x0, gy), (plot.x1, gy)),
                );
            }
            fonts.draw_text_right(
                scene,
                label,
                plot.x0 - 8.0,
                gy - 7.0,
                TextSpec::data(tokens::TYPE_11, 400, tokens::INK_2),
            );
        }

        // Highest ridge within 2 nm corridor (`TERRAIN_2`)
        draw_polygon(
            scene,
            &[
                Point::new(px(0.0), py(0.96)),
                Point::new(px(0.14), py(0.94)),
                Point::new(px(0.30), py(0.73)),
                Point::new(px(0.44), py(0.48)),
                Point::new(px(0.535), py(0.38)),
                Point::new(px(0.615), py(0.54)),
                Point::new(px(0.75), py(0.85)),
                Point::new(px(1.0), py(0.93)),
                Point::new(px(1.0), py(1.0)),
                Point::new(px(0.0), py(1.0)),
            ],
            tokens::TERRAIN_2,
            None,
        );

        // Centerline DEM elevation profile (`TERRAIN_5` + `CONTOUR_STRONG`)
        draw_polygon(
            scene,
            &[
                Point::new(px(0.0), py(0.97)),
                Point::new(px(0.16), py(0.95)),
                Point::new(px(0.33), py(0.81)),
                Point::new(px(0.47), py(0.70)),
                Point::new(px(0.535), py(0.67)),
                Point::new(px(0.61), py(0.77)),
                Point::new(px(0.75), py(0.92)),
                Point::new(px(1.0), py(0.94)),
                Point::new(px(1.0), py(1.0)),
                Point::new(px(0.0), py(1.0)),
            ],
            tokens::TERRAIN_5,
            Some((tokens::CONTOUR_STRONG, 1.5)),
        );

        // Planned flight profile (`KDIJ -> 10 500 ft cruise -> 3 deg descent to KJAC`)
        let flight_pts = [
            Point::new(px(0.0), py(0.96)),
            Point::new(px(0.28), py(0.37)),
            Point::new(px(0.71), py(0.37)),
            Point::new(px(1.0), py(0.94)),
        ];
        draw_polyline(scene, &flight_pts, tokens::INK_0, 3.5);
        draw_polyline(scene, &flight_pts, tokens::SIGN_YELLOW, 1.8);

        // Teton Pass vertical waypoint marker
        let pass_x = px(0.535);
        let dash = Stroke::new(1.0).with_dashes(0.0, [4.0, 3.0]);
        scene.stroke(
            &dash,
            Affine::IDENTITY,
            tokens::INK_0,
            None,
            &KurboLine::new((pass_x, plot.y0), (pass_x, plot.y1)),
        );

        scene.stroke(&Stroke::new(1.0), Affine::IDENTITY, tokens::PAPER_RULE_STRONG, None, &plot);

        // Distance & waypoint captions below plot
        let cap_y = plot.y1 + 4.0;
        let cap_spec = TextSpec::data(tokens::TYPE_11, 400, tokens::INK_0);
        fonts.draw_text(scene, "0 nm · KDIJ (6\u{202F}231 ft)", plot.x0, cap_y, cap_spec, None);
        fonts.draw_text(
            scene,
            "16.8 nm · TETON PASS (8\u{202F}431 ft)",
            pass_x - 86.0,
            cap_y,
            cap_spec,
            None,
        );
        fonts.draw_text_right(scene, "31.4 nm · KJAC RWY 19 (6\u{202F}451 ft)", plot.x1, cap_y, cap_spec);
        fonts.draw_text(
            scene,
            "Cruise 10\u{202F}500 ft MSL",
            px(0.42),
            py(0.37) - 16.0,
            TextSpec::data(tokens::TYPE_11, 700, tokens::INK_0),
            None,
        );
    }
}

fn draw_polygon(scene: &mut Scene, pts: &[Point], fill: Color, stroke: Option<(Color, f64)>) {
    if pts.is_empty() {
        return;
    }
    let mut path = BezPath::new();
    path.move_to(pts[0]);
    for &p in &pts[1..] {
        path.line_to(p);
    }
    path.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, fill, None, &path);
    if let Some((sc, sw)) = stroke {
        scene.stroke(&Stroke::new(sw), Affine::IDENTITY, sc, None, &path);
    }
}

fn draw_polyline(scene: &mut Scene, pts: &[Point], color: Color, width: f64) {
    if pts.len() < 2 {
        return;
    }
    let mut path = BezPath::new();
    path.move_to(pts[0]);
    for &p in &pts[1..] {
        path.line_to(p);
    }
    scene.stroke(&Stroke::new(width), Affine::IDENTITY, color, None, &path);
}

#[cfg(test)]
mod every_airport;

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;

    #[test]
    fn world_map_layout_and_segmented_controls_work_across_viewports() {
        for (w, h) in [(1920, 1080), (1280, 720), (1024, 768)] {
            let layout = WorldMapLayout::compute(w, h);
            assert_eq!(layout.sheet_rect.height(), f64::from(h));
            assert!(layout.chart_stage_rect.x0 >= layout.sheet_rect.x1 - 0.5);
            assert!(layout.profile_pane_rect.y0 >= layout.chart_stage_rect.y1 - 0.5);
            assert!(layout.launch_button_rect.y1 <= f64::from(h));
        }

        let mut planner = WorldMapPlanner::new();
        let layout = planner.ensure_layout(1920, 1080).clone();
        assert_eq!(planner.initial_state, InitialAircraftState::RampColdAndDark);

        // Click segment 2 ("KJAC 3 nm final")
        let s2 = layout.state_segment_rects[2];
        let _ = planner.handle_window_event(&WindowEvent::CursorMoved {
            device_id: winit::event::DeviceId::dummy(),
            position: PhysicalPosition::new((s2.x0 + s2.x1) * 0.5, (s2.y0 + s2.y1) * 0.5),
        });
        let (_, action) = planner.handle_window_event(&WindowEvent::MouseInput {
            device_id: winit::event::DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        });
        assert_eq!(action, Some(WorldMapAction::SelectInitialState(InitialAircraftState::FinalApproach)));
        assert_eq!(planner.initial_state, InitialAircraftState::FinalApproach);

        // Toggle "Surface wind" layer (index 3)
        let l3 = layout.layer_button_rects[3];
        assert!(!planner.layers_enabled[3]);
        let _ = planner.handle_window_event(&WindowEvent::CursorMoved {
            device_id: winit::event::DeviceId::dummy(),
            position: PhysicalPosition::new((l3.x0 + l3.x1) * 0.5, (l3.y0 + l3.y1) * 0.5),
        });
        let (_, action) = planner.handle_window_event(&WindowEvent::MouseInput {
            device_id: winit::event::DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        });
        assert_eq!(action, Some(WorldMapAction::ToggleChartLayer(ChartLayer::SurfaceWind, true)));
        assert!(planner.layers_enabled[3]);
    }

    #[test]
    fn active_launch_labels_match_active_airport_and_runway() {
        let mut planner = WorldMapPlanner::new();
        assert_eq!(planner.active_launch(), None);
        assert_eq!(
            planner.launch_button_label_for(InitialAircraftState::RampColdAndDark),
            "Fly from Driggs Ramp (cold & dark)"
        );

        planner.set_active_launch("KBOS", "04L");
        assert_eq!(planner.active_launch(), Some(("KBOS", "04L")));
        assert_eq!(planner.segment_label_for(InitialAircraftState::RampColdAndDark), "Cold & dark, Rwy 04L");
        assert_eq!(planner.segment_label_for(InitialAircraftState::RunwayReady), "Runway 04L ready");
        assert_eq!(planner.segment_label_for(InitialAircraftState::FinalApproach), "3 nm final, Rwy 04L");
        assert_eq!(
            planner.launch_button_label_for(InitialAircraftState::RampColdAndDark),
            "Fly KBOS 04L, cold & dark"
        );
        assert_eq!(
            planner.launch_button_label_for(InitialAircraftState::RunwayReady),
            "Fly KBOS 04L, runway ready"
        );
        assert_eq!(
            planner.launch_button_label_for(InitialAircraftState::FinalApproach),
            "Fly KBOS 04L, 3 nm final"
        );
    }

    #[test]
    fn live_airport_and_runway_picker_updates_selection_and_true_headings() {
        let mut planner = WorldMapPlanner::new();
        let airports = vec![
            AirportChoice {
                icao: "KJAC".to_owned(),
                name: "Jackson Hole Airport".to_owned(),
                elevation_ft: 6_451,
                runways: vec![
                    RunwayChoice {
                        id: "19".to_owned(),
                        heading_true_deg: 194,
                        length_ft: 6_300,
                        width_ft: 150,
                        final_nm: 3,
                        ..Default::default()
                    },
                    RunwayChoice {
                        id: "01".to_owned(),
                        heading_true_deg: 14,
                        length_ft: 6_300,
                        width_ft: 150,
                        final_nm: 3,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            AirportChoice {
                icao: "KBOS".to_owned(),
                name: "Boston Logan International".to_owned(),
                elevation_ft: 20,
                runways: vec![
                    RunwayChoice {
                        id: "04L".to_owned(),
                        heading_true_deg: 20,
                        length_ft: 7_864,
                        width_ft: 150,
                        final_nm: 3,
                        ..Default::default()
                    },
                    RunwayChoice {
                        id: "22R".to_owned(),
                        heading_true_deg: 200,
                        length_ft: 7_864,
                        width_ft: 150,
                        final_nm: 3,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ];
        planner.set_airports(airports);
        assert_eq!(planner.selected_launch(), Some(("KJAC", "19", InitialAircraftState::RampColdAndDark)));
        assert!(planner.selected_runway().unwrap().display_label().contains("194°T"));

        planner.select_airport(1);
        assert_eq!(planner.selected_launch(), Some(("KBOS", "04L", InitialAircraftState::RampColdAndDark)));
        assert!(planner.selected_runway().unwrap().display_label().contains("020°T"));

        planner.select_runway(1);
        assert_eq!(planner.selected_launch(), Some(("KBOS", "22R", InitialAircraftState::RampColdAndDark)));
        assert_eq!(
            planner.launch_button_label_for(InitialAircraftState::RunwayReady),
            "Fly KBOS 22R, runway ready"
        );
    }
}
