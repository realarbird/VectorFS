//! Finding an airport on the world map (docs/design/m8-every-airport.md): what the app's airport
//! database gives the map, and the search box with the results that open under it.

use vello::Scene;
use vello::kurbo::{Affine, Line, Rect, RoundedRect, Stroke};
use vello::peniko::Fill;

use crate::fonts::{TextSpec, UiFonts, format_thin_grouped_int};
use crate::tokens;
use crate::world_map::AirportChoice;

/// How big an airport is, as the chart draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AirportSize {
    Large,
    Medium,
    Small,
}

/// An airport as a point on the chart.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartPoint {
    pub code: String,
    pub name: String,
    /// Latitude and longitude, degrees.
    pub at: [f64; 2],
    pub size: AirportSize,
    /// Whether it has a runway to fly from.
    pub usable: bool,
    /// Its longest runway's true heading, degrees.
    pub heading: f32,
}

/// Where the map's airports come from: the app's database.
pub trait AirportSource: Send + Sync {
    /// The airports `query` finds, best first.
    fn search(&self, query: &str, limit: usize) -> Vec<AirportChoice>;
    /// The airports to fly from nearest a point (degrees), nearest first.
    fn nearest(&self, lat: f64, lon: f64, limit: usize) -> Vec<AirportChoice>;
    /// The airport that goes by `code`.
    fn find(&self, code: &str) -> Option<AirportChoice>;
    /// Every airport, those to name first where names crowd at the front.
    fn points(&self) -> Vec<ChartPoint>;
}

/// The most results a search shows.
const RESULTS: usize = 50;
/// The longest query taken, characters.
const LONGEST_QUERY: usize = 64;
/// A result's height, and the most of them seen at once.
const ROW: f64 = 44.0;
const ROWS: usize = 8;

/// What the box says while it's empty, and what the list says when nothing is found.
#[derive(Clone, Copy)]
pub(crate) struct Words {
    pub(crate) hint: &'static str,
    pub(crate) nothing: &'static str,
}

/// The world map's.
pub(crate) const MAP_WORDS: Words =
    Words { hint: "Find an airport, city or coordinates…", nothing: "No airport found." };

/// The search box and its results.
#[derive(Default)]
pub(crate) struct Finder {
    /// Whether typing goes to the box.
    pub(crate) focused: bool,
    query: String,
    results: Vec<AirportChoice>,
    highlighted: usize,
    /// The first result seen.
    first: usize,
}

impl Finder {
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Gives the box the keyboard.
    pub(crate) fn focus(&mut self) {
        self.focused = true;
    }

    /// Closes the results and empties the box.
    pub(crate) fn close(&mut self) {
        *self = Self::default();
    }

    /// Adds what was typed. Returns whether anything was.
    pub(crate) fn type_text(&mut self, text: &str, source: &dyn AirportSource) -> bool {
        let room = LONGEST_QUERY.saturating_sub(self.query.chars().count());
        let typed: String = text.chars().filter(|c| !c.is_control()).take(room).collect();
        if typed.is_empty() {
            return false;
        }
        self.query.push_str(&typed);
        self.search(source);
        true
    }

    pub(crate) fn backspace(&mut self, source: &dyn AirportSource) {
        if self.query.pop().is_some() {
            self.search(source);
        }
    }

    fn search(&mut self, source: &dyn AirportSource) {
        self.results = source.search(&self.query, RESULTS);
        (self.highlighted, self.first) = (0, 0);
    }

    /// Moves the highlight by `by` results, keeping it in sight.
    pub(crate) fn step(&mut self, by: isize) {
        let last = self.results.len().saturating_sub(1);
        self.highlighted = self.highlighted.saturating_add_signed(by).min(last);
        self.first = self.first.clamp((self.highlighted + 1).saturating_sub(ROWS), self.highlighted);
    }

    /// Scrolls the results by `by` rows.
    pub(crate) fn scroll(&mut self, by: isize) {
        let last = self.results.len().saturating_sub(ROWS);
        self.first = self.first.saturating_add_signed(by).min(last);
    }

    /// The highlighted result.
    pub(crate) fn highlighted(&self) -> Option<&AirportChoice> {
        self.results.get(self.highlighted)
    }

    fn open(&self) -> bool {
        self.focused && !self.query.trim().is_empty()
    }

    /// Where the results show under the search box, or nowhere while there are none to show.
    pub(crate) fn list_rect(&self, search_box: Rect) -> Option<Rect> {
        let rows = self.results.len().clamp(1, ROWS) as f64;
        let y0 = search_box.y1 + 4.0;
        let wide = search_box.width().max(300.0);
        self.open().then(|| Rect::new(search_box.x0, y0, search_box.x0 + wide, y0 + rows * ROW))
    }

    /// The results in sight, each with its place in the list and where it shows.
    fn rows(&self, list: Rect) -> impl Iterator<Item = (usize, Rect)> {
        let end = self.results.len().min(self.first + ROWS);
        let first = self.first;
        (first..end).map(move |i| {
            let y0 = list.y0 + ROW * (i - first) as f64;
            (i, Rect::new(list.x0, y0, list.x1, y0 + ROW))
        })
    }

    /// The result at a point of the screen.
    pub(crate) fn result_at(&self, search_box: Rect, at: vello::kurbo::Point) -> Option<&AirportChoice> {
        let list = self.list_rect(search_box)?;
        let (index, _) = self.rows(list).find(|(_, rect)| rect.contains(at))?;
        self.results.get(index)
    }

    /// The box's text, or what to type while it's empty, and the results.
    pub(crate) fn draw(&self, scene: &mut Scene, fonts: &mut UiFonts, search_box: Rect, words: Words) {
        let x = search_box.x0 + f64::from(tokens::SP_3);
        let y = search_box.y0 + (search_box.height() - 16.0) * 0.5;
        let room = (search_box.width() - 2.0 * f64::from(tokens::SP_3)) as f32;
        if self.query.is_empty() {
            let hint = fit(fonts, words.hint, TextSpec::ui(tokens::TYPE_13, 400, tokens::INK_1), room);
            fonts.draw_text(scene, &hint, x, y, TextSpec::ui(tokens::TYPE_13, 400, tokens::INK_1), None);
        }
        let mut caret = x;
        if !self.query.is_empty() {
            let spec = TextSpec::ui(tokens::TYPE_13, 500, tokens::INK_0);
            let shown = fit_end(fonts, &self.query, spec, room);
            let (width, _) = fonts.draw_text(scene, &shown, x, y, spec, None);
            caret += f64::from(width) + 1.0;
        }
        if self.focused {
            let line = Line::new((caret, y), (caret, y + 16.0));
            scene.stroke(&Stroke::new(1.5), Affine::IDENTITY, tokens::INK_0, None, &line);
        }
        let Some(list) = self.list_rect(search_box) else { return };
        let card = RoundedRect::from_rect(list, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_RAISED, None, &card);
        if self.results.is_empty() {
            let spec = TextSpec::ui(tokens::TYPE_13, 400, tokens::INK_1);
            let text = fit(fonts, words.nothing, spec, room);
            fonts.draw_text(scene, &text, list.x0 + 12.0, list.y0 + 14.0, spec, None);
        }
        for (index, rect) in self.rows(list) {
            self.draw_row(scene, fonts, &self.results[index], rect, index == self.highlighted);
        }
        // How far down the list these are.
        if self.results.len() > ROWS {
            let share = |rows: usize| list.height() * rows as f64 / self.results.len() as f64;
            let y0 = list.y0 + share(self.first);
            let bar = Rect::new(list.x1 - 4.0, y0, list.x1 - 1.0, y0 + share(ROWS));
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_RULE_STRONG, None, &bar);
        }
        scene.stroke(&Stroke::new(tokens::STROKE_STRONG), Affine::IDENTITY, tokens::INK_0, None, &card);
    }

    fn draw_row(
        &self,
        scene: &mut Scene,
        fonts: &mut UiFonts,
        airport: &AirportChoice,
        rect: Rect,
        active: bool,
    ) {
        if active {
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SIGN_YELLOW, None, &rect);
        }
        let rule = Line::new((rect.x0, rect.y1 - 0.5), (rect.x1, rect.y1 - 0.5));
        scene.stroke(&Stroke::new(tokens::HAIRLINE), Affine::IDENTITY, tokens::PAPER_RULE, None, &rule);
        let usable = airport.unusable.is_none();
        let (strong, soft) = match (active, usable) {
            (true, true) => (tokens::SIGN_YELLOW_INK, tokens::SIGN_YELLOW_INK),
            (false, true) => (tokens::INK_0, tokens::INK_1),
            (_, false) => (tokens::INK_2, tokens::INK_2),
        };
        let (x0, x1) = (rect.x0 + 10.0, rect.x1 - 12.0);
        let code = TextSpec::data(tokens::TYPE_12, 700, strong);
        let (code_width, _) = fonts.draw_text(scene, &airport.icao, x0, rect.y0 + 6.0, code, None);
        let name_x = x0 + f64::from(code_width) + 8.0;
        let name_spec = TextSpec::ui(tokens::TYPE_13, 600, strong);
        let name = fit(fonts, &airport.name, name_spec, (x1 - name_x) as f32);
        fonts.draw_text(scene, &name, name_x, rect.y0 + 5.0, name_spec, None);
        let what = match airport.station.as_ref().or(airport.unusable.as_ref()) {
            Some(what) => what.clone(),
            None => airport.longest_runway().map_or(String::new(), |runway| {
                let length = format_thin_grouped_int(i64::from(runway.length_ft));
                format!("{length} ft {}", runway.surface).trim_end().to_owned()
            }),
        };
        let what_spec = TextSpec::ui(tokens::TYPE_11, 500, soft);
        let (what_width, _) = fonts.draw_text_right(scene, &what, x1, rect.y0 + 25.0, what_spec);
        let place_spec = TextSpec::ui(tokens::TYPE_11, 400, soft);
        let room = (x1 - x0) as f32 - what_width - 8.0;
        let place = fit(fonts, &airport.place, place_spec, room);
        fonts.draw_text(scene, &place, x0, rect.y0 + 25.0, place_spec, None);
    }
}

/// `text` in at most `width`, its end cut and "…" in place of what's gone.
pub(crate) fn fit(fonts: &mut UiFonts, text: &str, spec: TextSpec, width: f32) -> String {
    cut(fonts, text, spec, width, |kept| format!("{}…", kept.iter().collect::<String>().trim_end()), false)
}

/// `text` in at most `width`, its start cut, as a box that's typed in shows it.
fn fit_end(fonts: &mut UiFonts, text: &str, spec: TextSpec, width: f32) -> String {
    cut(fonts, text, spec, width, |kept| format!("…{}", kept.iter().collect::<String>()), true)
}

fn cut(
    fonts: &mut UiFonts,
    text: &str,
    spec: TextSpec,
    width: f32,
    shown: impl Fn(&[char]) -> String,
    keep_end: bool,
) -> String {
    if fonts.shape(text, spec, None).width() <= width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let kept = |n: usize| shown(if keep_end { &chars[chars.len() - n..] } else { &chars[..n] });
    // The most characters that fit.
    let (mut fits, mut over) = (0, chars.len());
    while fits + 1 < over {
        let middle = (fits + over) / 2;
        if fonts.shape(&kept(middle), spec, None).width() <= width {
            fits = middle;
        } else {
            over = middle;
        }
    }
    kept(fits)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::world_map::RunwayChoice;

    /// Sixty airports in a line up the Greenwich meridian, a degree apart, and one that can't be
    /// flown from; and how often it's been asked anything.
    pub(crate) struct Line60(pub(crate) AtomicUsize);

    fn airport(k: usize) -> AirportChoice {
        let runway = |id: &str, heading| RunwayChoice {
            id: id.to_owned(),
            heading_true_deg: heading,
            length_ft: 3_000 + 100 * k as i32,
            width_ft: 60,
            surface: "grass".to_owned(),
            final_nm: if k == 3 { 0 } else { 2 },
            ..Default::default()
        };
        AirportChoice {
            icao: format!("LX{k:02}"),
            name: format!("Field number {k} with quite a long name for a field"),
            place: "Somewhere, Nowhere".to_owned(),
            elevation_ft: 100,
            at: [k as f64, 0.0],
            runways: vec![runway("09", 90), runway("27", 270)],
            ..Default::default()
        }
    }

    impl Line60 {
        fn asked(&self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    impl AirportSource for Line60 {
        fn search(&self, query: &str, limit: usize) -> Vec<AirportChoice> {
            self.asked();
            if query == "closed" {
                let shut = AirportChoice {
                    runways: Vec::new(),
                    unusable: Some("No usable runway".to_owned()),
                    ..airport(7)
                };
                return vec![shut];
            }
            (0..60).map(airport).filter(|a| a.name.contains(query)).take(limit).collect()
        }
        fn nearest(&self, lat: f64, _lon: f64, limit: usize) -> Vec<AirportChoice> {
            self.asked();
            let mut all: Vec<_> = (0..60).map(airport).collect();
            all.sort_by(|a, b| (a.at[0] - lat).abs().total_cmp(&(b.at[0] - lat).abs()));
            all.truncate(limit);
            all
        }
        fn find(&self, code: &str) -> Option<AirportChoice> {
            self.asked();
            let jackson = AirportChoice { icao: "KJAC".to_owned(), at: [43.6, -110.7], ..airport(1) };
            (0..60).map(airport).chain([jackson]).find(|a| a.icao == code)
        }
        fn points(&self) -> Vec<ChartPoint> {
            self.asked();
            (0..60)
                .map(airport)
                .map(|a| ChartPoint {
                    code: a.icao,
                    name: a.name,
                    at: a.at,
                    size: AirportSize::Small,
                    usable: true,
                    heading: 90.0,
                })
                .collect()
        }
    }

    #[test]
    fn typing_searches_and_the_highlight_stays_in_sight() {
        let source = Line60(AtomicUsize::new(0));
        let mut finder = Finder::default();
        finder.focus();
        assert!(!finder.type_text("\u{8}\r", &source), "control characters aren't typed");
        assert!(finder.type_text("Field", &source));
        assert_eq!(finder.results.len(), RESULTS);
        let search_box = Rect::new(10.0, 10.0, 310.0, 50.0);
        let list = finder.list_rect(search_box).unwrap();
        assert_eq!(finder.rows(list).count(), ROWS);
        for _ in 0..20 {
            finder.step(1);
            let shown: Vec<usize> = finder.rows(list).map(|(i, _)| i).collect();
            assert!(shown.contains(&finder.highlighted));
        }
        assert_eq!(finder.highlighted().unwrap().icao, "LX20");
        finder.scroll(100);
        assert_eq!(finder.rows(list).last().unwrap().0, RESULTS - 1);
        finder.step(-100);
        assert_eq!((finder.highlighted, finder.first), (0, 0));
        // The third row's middle is the third airport.
        let at = vello::kurbo::Point::new(list.x0 + 20.0, list.y0 + 2.5 * ROW);
        assert_eq!(finder.result_at(search_box, at).unwrap().icao, "LX02");
        while !finder.query().is_empty() {
            finder.backspace(&source);
        }
        assert!(finder.list_rect(search_box).is_none(), "an empty box shows no results");
        for _ in 0..100 {
            finder.type_text("é", &source);
        }
        assert_eq!(finder.query().chars().count(), LONGEST_QUERY);
        finder.close();
        assert!(!finder.focused && finder.query().is_empty() && finder.results.is_empty());
    }

    #[test]
    fn long_text_is_cut_to_the_room_it_has() {
        let mut fonts = UiFonts::new();
        let spec = TextSpec::ui(tokens::TYPE_13, 400, tokens::INK_0);
        let name = "Ouagadougou Thomas Sankara International Airport";
        for width in [40.0, 90.0, 200.0] {
            let shown = fit(&mut fonts, name, spec, width);
            assert!(shown.ends_with('…') && name.starts_with(shown.trim_end_matches('…')));
            assert!(fonts.shape(&shown, spec, None).width() <= width);
            let typed = fit_end(&mut fonts, name, spec, width);
            assert!(typed.starts_with('…') && name.ends_with(typed.trim_start_matches('…')));
        }
        assert_eq!(fit(&mut fonts, "Vágar", spec, 200.0), "Vágar");
    }
}
