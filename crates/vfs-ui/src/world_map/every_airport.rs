//! The world map with every airport to find (docs/design/m8-every-airport.md).

use std::sync::atomic::{AtomicUsize, Ordering};

use winit::dpi::PhysicalPosition;
use winit::event::{DeviceId, TouchPhase};

use super::*;
use crate::airport_finder::tests::Line60;

const SIZE: (u32, u32) = (1_920, 1_080);

/// The map, open, with sixty airports to find, flying from `icao`, and its count of what it asked.
fn map(icao: &str) -> (WorldMapPlanner, Arc<Line60>) {
    let source = Arc::new(Line60(AtomicUsize::new(0)));
    let mut map = WorldMapPlanner::new();
    map.set_airport_source(source.clone());
    map.set_flown(icao, "09");
    map.ensure_layout(SIZE.0, SIZE.1);
    (map, source)
}

fn draw(map: &mut WorldMapPlanner) {
    map.build_scene(&mut Scene::new(), &mut UiFonts::new(), SIZE.0, SIZE.1);
}

fn point_at(map: &mut WorldMapPlanner, at: Point) -> bool {
    let position = PhysicalPosition::new(at.x, at.y);
    map.handle_window_event(&WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position }).0
}

fn button(map: &mut WorldMapPlanner, state: ElementState) -> Option<WorldMapAction> {
    let device_id = DeviceId::dummy();
    map.handle_window_event(&WindowEvent::MouseInput { device_id, state, button: MouseButton::Left }).1
}

fn click(map: &mut WorldMapPlanner, at: Point) -> Option<WorldMapAction> {
    point_at(map, at);
    let action = button(map, ElementState::Pressed);
    button(map, ElementState::Released);
    action
}

fn chosen(map: &WorldMapPlanner) -> &str {
    &map.selected_airport().unwrap().icao
}

#[test]
fn a_closed_map_asks_for_nothing_and_an_open_one_only_once() {
    let (mut map, source) = map("LX30");
    let asked = || source.0.load(Ordering::Relaxed);
    for _ in 0..100 {
        map.set_flown("LX30", "09");
        assert!(map.selected_launch().is_some());
    }
    assert_eq!(asked(), 0, "nothing is looked up until the map is seen");
    draw(&mut map);
    let first = asked();
    assert!(first > 0);
    for _ in 0..20 {
        map.set_flown("LX30", "09");
        draw(&mut map);
    }
    assert_eq!(asked(), first, "nor again while nothing changes");
}

#[test]
fn an_airport_found_by_typing_is_chosen_with_those_nearest_it() {
    let (mut map, _) = map("LX30");
    draw(&mut map);
    let codes: Vec<_> = map.airports().iter().map(|a| a.icao.clone()).collect();
    assert_eq!((codes.len(), codes[0].as_str()), (6, "LX30"));

    // A letter opens the box; a digit does only once it's open.
    assert!(!map.type_text("3") && !map.type_text(" "));
    assert!(map.type_text("n") && map.type_text("umber 12 "));
    draw(&mut map);
    assert!(map.finder_key(KeyCode::Enter));
    assert_eq!(chosen(&map), "LX12");
    assert_eq!(map.selected_launch(), Some(("LX12", "09", InitialAircraftState::RampColdAndDark)));
    assert_eq!(map.active_launch(), Some(("LX12", "09")));
    let near: Vec<_> = map.airports()[1..].iter().map(|a| (a.at[0] - 12.0).abs()).collect();
    assert!(near.len() == 5 && near.iter().all(|degrees| *degrees <= 3.0), "{near:?}");

    // The flight's own airport, said each frame, leaves the choice alone; a new flight takes it.
    map.set_flown("LX30", "09");
    assert_eq!(chosen(&map), "LX12");
    map.set_flown("LX44", "27");
    draw(&mut map);
    assert_eq!(map.selected_launch().map(|(icao, runway, _)| (icao, runway)), Some(("LX44", "27")));

    // With the box closed, its keys are the map's again, and Enter launches.
    assert!(!map.finder_key(KeyCode::Enter));
    let (_, action) = map.key(KeyCode::Enter);
    assert_eq!(action, Some(WorldMapAction::LaunchFlight(InitialAircraftState::RampColdAndDark)));
}

#[test]
fn an_airport_with_no_runway_is_listed_and_cannot_be_chosen() {
    let (mut map, _) = map("LX30");
    map.type_text("closed");
    draw(&mut map);
    map.finder_key(KeyCode::Enter);
    assert_eq!(chosen(&map), "LX30");
    let list = map.finder.list_rect(map.cached_layout.search_box_rect).unwrap();
    click(&mut map, list.center());
    assert_eq!(chosen(&map), "LX30");
    // Escape leaves the box, and only then the map.
    assert!(map.finder_key(KeyCode::Escape) && !map.finder_key(KeyCode::Escape));
}

#[test]
fn a_result_is_chosen_by_a_click_and_the_wheel_scrolls_the_results() {
    let (mut map, _) = map("LX30");
    let search_box = map.cached_layout.search_box_rect;
    draw(&mut map);
    click(&mut map, search_box.center());
    assert!(map.type_text("Field"));
    let list = map.finder.list_rect(search_box).unwrap();
    point_at(&mut map, Point::new(list.x0 + 20.0, list.y0 + 10.0));
    let wheel = |map: &mut WorldMapPlanner, delta| {
        let (device_id, phase) = (DeviceId::dummy(), TouchPhase::Moved);
        map.handle_window_event(&WindowEvent::MouseWheel { device_id, delta, phase }).0
    };
    assert!(wheel(&mut map, MouseScrollDelta::LineDelta(0.0, -4.0)));
    assert!(!map.chart.moved, "the results scroll, not the chart under them");
    let action = click(&mut map, Point::new(list.x0 + 20.0, list.y0 + 10.0));
    assert_eq!((action, chosen(&map)), (None, "LX04"));
    // Elsewhere on the chart, the wheel zooms.
    let chart = map.cached_layout.chart_stage_rect;
    point_at(&mut map, chart.center());
    assert!(wheel(&mut map, MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 80.0))));
    assert!(map.chart.moved);
}

#[test]
fn with_no_final_a_flight_starts_on_the_runway() {
    let (mut map, _) = map("LX04");
    map.initial_state = InitialAircraftState::FinalApproach;
    draw(&mut map);
    assert_eq!(map.start_state(), InitialAircraftState::FinalApproach);
    assert_eq!(map.segment_label_for(InitialAircraftState::FinalApproach), "2 nm final, Rwy 09");
    assert_eq!(map.launch_button_label_for(map.start_state()), "Fly LX04 09, 2 nm final");
    // Terrain leaves LX03 none.
    map.type_text("number 3 ");
    map.finder_key(KeyCode::Enter);
    draw(&mut map);
    assert_eq!(map.selected_launch(), Some(("LX03", "09", InitialAircraftState::RunwayReady)));
    assert_eq!(map.segment_label_for(InitialAircraftState::FinalApproach), "No final: terrain");
    let launch = map.cached_layout.launch_button_rect.center();
    let action = click(&mut map, launch);
    assert_eq!(action, Some(WorldMapAction::LaunchFlight(InitialAircraftState::RunwayReady)));
}

#[test]
fn the_chart_drags_and_a_click_on_it_picks_an_airport() {
    let (mut map, _) = map("LX30");
    draw(&mut map);
    let stage = map.cached_layout.chart_stage_rect;
    // Out until the airports either side of LX30 are in sight, a degree each way.
    point_at(&mut map, stage.center());
    for _ in 0..6 {
        map.wheel(-1.0);
    }
    draw(&mut map);
    let place = |map: &WorldMapPlanner, code: &str| {
        let near = |at: Point| map.chart.pick(stage, at).is_some_and(|found| found.code == code);
        let up = (0..stage.height() as i32).map(|y| Point::new(stage.center().x, stage.y0 + f64::from(y)));
        up.filter(|at| near(*at)).nth(8).unwrap_or_else(|| panic!("{code} isn't in sight"))
    };
    // A press that drags moves the chart and picks nothing.
    let from = place(&map, "LX31");
    point_at(&mut map, from);
    button(&mut map, ElementState::Pressed);
    assert!(!point_at(&mut map, from + (2.0, 0.0)), "a hand isn't steady");
    assert!(point_at(&mut map, from + (0.0, 60.0)));
    button(&mut map, ElementState::Released);
    assert_eq!(chosen(&map), "LX30");
    assert!((place(&map, "LX31").y - from.y - 60.0).abs() <= 1.0, "it moves with the pointer");
    // One that doesn't picks what's under it, in the middle from then on.
    let at = place(&map, "LX31");
    click(&mut map, at);
    assert_eq!(chosen(&map), "LX31");
    assert!(!map.chart.moved);
    // The layers, greyed on this chart, switch nothing.
    let before = map.layers_enabled;
    let layer = map.cached_layout.layer_button_rects[3].center();
    assert_eq!(click(&mut map, layer), None);
    assert_eq!((map.layers_enabled, chosen(&map)), (before, "LX31"));
}

#[test]
fn the_teton_chart_stays_until_its_moved_or_another_airport_is_chosen() {
    let (mut map, _) = map("KJAC");
    draw(&mut map);
    assert_eq!(chosen(&map), "KJAC");
    assert!(!map.charted());
    let stage = map.cached_layout.chart_stage_rect;
    point_at(&mut map, stage.center());
    button(&mut map, ElementState::Pressed);
    point_at(&mut map, stage.center() + (50.0, 0.0));
    button(&mut map, ElementState::Released);
    assert!(map.charted());
    map.type_text("number 20 ");
    map.finder_key(KeyCode::Enter);
    assert!(map.charted() && !map.chart.moved);
}

#[test]
fn a_runway_is_chosen_from_the_list_under_the_chart() {
    let (mut map, _) = map("LX30");
    draw(&mut map);
    let rows = map.runway_row_rects(&map.cached_layout);
    assert_eq!(rows.len(), 2);
    let pane = map.cached_layout.profile_pane_rect;
    assert!(rows.iter().all(|row| pane.contains(row.center()) && row.y1 <= pane.y1));
    click(&mut map, rows[1].center());
    assert_eq!(map.selected_launch().map(|(_, runway, _)| runway), Some("27"));
}

#[test]
fn a_runways_line_has_what_is_known_and_says_what_is_an_estimate() {
    let runway = RunwayChoice {
        length_ft: 2_800,
        width_ft: 50,
        surface: "grass".to_owned(),
        lights: "unlit".to_owned(),
        final_nm: 0,
        estimated: "width".to_owned(),
        ..Default::default()
    };
    assert_eq!(runway.facts(), "2\u{202f}800 × 50 ft · grass · unlit · no final: terrain · est. width");
    let plain = RunwayChoice { length_ft: 900, width_ft: 60, final_nm: 3, ..Default::default() };
    assert_eq!(plain.facts(), "900 × 60 ft · 3 nm final");
}

#[test]
fn sixteen_runway_ends_have_a_button_each() {
    let (mut map, _) = map("LX30");
    draw(&mut map);
    for ends in [2, 8, 9, 12, 16] {
        map.airports[0].runways = vec![RunwayChoice::default(); ends];
        let pills = map.runway_pill_rects(&map.cached_layout);
        assert_eq!(pills.len(), ends);
        let sheet = map.cached_layout.sheet_rect;
        for (i, pill) in pills.iter().enumerate() {
            assert!(sheet.contains(pill.origin()) && pill.x1 <= sheet.x1, "{ends}: {pill:?}");
            assert!(pills[..i].iter().all(|other| !other.overlaps(*pill)), "{ends}: {pills:?}");
            assert!(pill.y1 <= map.cached_layout.route_totals_rect.y0 - 5.0);
        }
    }
}
