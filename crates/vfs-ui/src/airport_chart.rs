//! The world map's chart of every airport (docs/design/m8-every-airport.md): a Mercator map with a
//! graticule and a scale bar, to drag, zoom and pick an airport on.
//!
//! It draws only what the airport database holds. There are no coasts, terrain or airspace on it.

use std::f64::consts::{PI, TAU};

use vello::Scene;
use vello::kurbo::{Affine, BezPath, Circle, Line, Point, Rect, RoundedRect, Shape, Stroke};
use vello::peniko::{Color, Fill};

use crate::airport_finder::{AirportSize, ChartPoint};
use crate::fonts::{TextSpec, UiFonts, format_thin_grouped_int};
use crate::tokens;
use crate::world_map::AirportChoice;

/// The Earth's radius the chart's scale goes by, and a nautical mile, metres.
const EARTH_M: f64 = 6_371_008.8;
const NM: f64 = 1_852.0;
/// The map ends at the latitude where it's square, as web maps do.
const MAX_LATITUDE: f64 = 85.05;
/// A pixel is at least this wide, metres.
const CLOSEST_M: f64 = 8.0;
/// Chosen or looked at first, an airport has this many metres to a pixel around it: about 40
/// nautical miles across a laptop's chart.
const FIRST_LOOK_M: f64 = 80.0;
/// The most airports named at once.
const NAMES: usize = 36;
/// How close to an airport's middle a click picks it, pixels.
const REACH: f64 = 14.0;

/// An airport's place on the map: a longitude, and its latitude stretched as Mercator does.
struct Placed {
    point: ChartPoint,
    x: f64,
    y: f64,
}

pub(crate) struct Chart {
    points: Vec<Placed>,
    /// What's in the middle, as `Placed` has it.
    middle: [f64; 2],
    /// Pixels to a radian of longitude.
    scale: f64,
    /// Whether it's been dragged or zoomed since its airport was chosen.
    pub(crate) moved: bool,
}

impl Default for Chart {
    fn default() -> Self {
        Self { points: Vec::new(), middle: [0.0, 0.0], scale: EARTH_M / FIRST_LOOK_M, moved: false }
    }
}

fn mercator(lat: f64) -> f64 {
    let lat = lat.clamp(-MAX_LATITUDE, MAX_LATITUDE).to_radians();
    (0.25 * PI + 0.5 * lat).tan().ln()
}

fn latitude(y: f64) -> f64 {
    (2.0 * y.exp().atan() - 0.5 * PI).to_degrees()
}

/// `x` from -180 to 180 degrees, in radians.
fn wrapped(x: f64) -> f64 {
    (x + PI).rem_euclid(TAU) - PI
}

impl Chart {
    pub(crate) fn set_points(&mut self, points: Vec<ChartPoint>) {
        self.points = points
            .into_iter()
            .filter(|p| p.at[0].abs() <= MAX_LATITUDE)
            .map(|point| Placed { x: point.at[1].to_radians(), y: mercator(point.at[0]), point })
            .collect();
    }

    pub(crate) fn has_points(&self) -> bool {
        !self.points.is_empty()
    }

    /// Puts a place (degrees) in the middle, as an airport is first looked at.
    pub(crate) fn look_at(&mut self, [lat, lon]: [f64; 2]) {
        self.middle = [lon.to_radians(), mercator(lat)];
        self.scale = EARTH_M / FIRST_LOOK_M * lat.clamp(-MAX_LATITUDE, MAX_LATITUDE).to_radians().cos();
        self.moved = false;
    }

    /// Metres to a pixel in the middle.
    fn metres(&self) -> f64 {
        EARTH_M * latitude(self.middle[1]).to_radians().cos() / self.scale
    }

    /// Keeps the map covering `stage`: never narrower than it, nor past its own top or bottom.
    fn hold(&mut self, stage: Rect) {
        let top = mercator(MAX_LATITUDE);
        let widest = (stage.width() / TAU).max(stage.height() / (2.0 * top));
        self.scale = self.scale.clamp(widest, EARTH_M / CLOSEST_M);
        let reach = (top - 0.5 * stage.height() / self.scale).max(0.0);
        self.middle = [wrapped(self.middle[0]), self.middle[1].clamp(-reach, reach)];
    }

    /// Moves the map with a pointer dragged this far.
    pub(crate) fn drag(&mut self, stage: Rect, dx: f64, dy: f64) {
        self.middle[0] -= dx / self.scale;
        self.middle[1] += dy / self.scale;
        self.moved = true;
        self.hold(stage);
    }

    /// Zooms in by `steps` of the wheel, or out by less than none, about a point of the screen.
    pub(crate) fn zoom(&mut self, stage: Rect, about: Point, steps: f64) {
        self.hold(stage);
        let from = about - stage.center();
        let under = [self.middle[0] + from.x / self.scale, self.middle[1] - from.y / self.scale];
        self.scale *= 1.25_f64.powf(steps.clamp(-8.0, 8.0));
        self.hold(stage);
        self.middle = [under[0] - from.x / self.scale, under[1] + from.y / self.scale];
        self.moved = true;
        self.hold(stage);
    }

    /// Where a place of the map is on the screen.
    fn at(&self, stage: Rect, x: f64, y: f64) -> Point {
        let centre = stage.center();
        let dx = wrapped(x - self.middle[0]) * self.scale;
        Point::new(centre.x + dx, centre.y - (y - self.middle[1]) * self.scale)
    }

    /// How big an airport's symbol is at this scale, its radius in pixels.
    fn radius(&self, size: AirportSize) -> f64 {
        // From the whole world, where a small one is a speck, to a sectional's size at 40 nm.
        let near = ((2_000.0 / self.metres()).log2() / 5.0).clamp(0.0, 1.0);
        let [far, close] = match size {
            AirportSize::Large => [1.8, 9.0],
            AirportSize::Medium => [1.1, 7.5],
            AirportSize::Small => [0.6, 6.0],
        };
        far + (close - far) * near
    }

    /// The airport picked by a click at a point of the screen, the nearest in reach.
    pub(crate) fn pick(&self, stage: Rect, at: Point) -> Option<&ChartPoint> {
        let near = |p: &Placed| self.at(stage, p.x, p.y).distance(at);
        let mut found: Vec<(f64, &Placed)> =
            self.points.iter().filter(|p| p.point.usable).map(|p| (near(p), p)).collect();
        found.retain(|(distance, _)| *distance <= REACH);
        found.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, p)| &p.point)
    }

    /// Draws the map over `stage`, `chosen` marked on it.
    pub(crate) fn draw(
        &mut self,
        scene: &mut Scene,
        fonts: &mut UiFonts,
        stage: Rect,
        chosen: Option<&AirportChoice>,
    ) {
        self.hold(stage);
        scene.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &stage);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::TERRAIN_0, None, &stage);
        self.draw_graticule(scene, fonts, stage);
        let taken = chosen.map(|airport| self.block(stage, airport));
        self.draw_airports(scene, fonts, stage, taken);
        if let Some(airport) = chosen {
            self.draw_chosen(scene, fonts, stage, airport);
        }
        self.draw_scale_bar(scene, fonts, stage);
        scene.pop_layer();
    }

    /// Meridians and parallels at whole degrees or minutes, labelled along the left and the foot.
    fn draw_graticule(&self, scene: &mut Scene, fonts: &mut UiFonts, stage: Rect) {
        // Sixtieths of a degree.
        const STEPS: [f64; 13] =
            [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1_800.0, 3_600.0];
        let pixels = |minutes: f64| (minutes / 60.0).to_radians() * self.scale;
        let step = STEPS.into_iter().find(|&m| pixels(m) >= 110.0).unwrap_or(3_600.0);
        let label = TextSpec::data(tokens::TYPE_11, 400, tokens::INK_1);
        let rule = Stroke::new(0.9);
        let line = |scene: &mut Scene, from: (f64, f64), to: (f64, f64)| {
            let line = Line::new(from, to);
            scene.stroke(&rule, Affine::IDENTITY, tokens::PAPER_RULE_STRONG, None, &line);
        };
        let minutes = |x: f64| x.to_degrees() * 60.0 / step;
        let half = 0.5 * stage.width() / self.scale;
        let (west, east) = (self.middle[0] - half, self.middle[0] + half);
        for k in minutes(west).ceil() as i64..=minutes(east).floor() as i64 {
            let degrees = k as f64 * step / 60.0;
            let x = stage.center().x + (degrees.to_radians() - self.middle[0]) * self.scale;
            line(scene, (x, stage.y0), (x, stage.y1));
            // The scale bar stands over the last ones.
            if x + 60.0 < self.scale_bar(stage).0.x0 {
                let text = angle(wrapped(degrees.to_radians()).to_degrees(), ["E", "W"]);
                fonts.draw_text(scene, &text, x + 4.0, stage.y1 - 20.0, label, None);
            }
        }
        let tall = 0.5 * stage.height() / self.scale;
        let south = latitude(self.middle[1] - tall).to_radians();
        let north = latitude(self.middle[1] + tall).to_radians();
        for k in minutes(south).ceil() as i64..=minutes(north).floor() as i64 {
            let degrees = k as f64 * step / 60.0;
            let y = stage.center().y - (mercator(degrees) - self.middle[1]) * self.scale;
            line(scene, (stage.x0, y), (stage.x1, y));
            // The search box and the layers stand over the top ones.
            if y > stage.y0 + 80.0 && y < stage.y1 - 36.0 {
                let text = angle(degrees, ["N", "S"]);
                fonts.draw_text(scene, &text, stage.x0 + 12.0, y - 15.0, label, None);
            }
        }
    }

    /// Every airport in sight as a point or, close up, a sectional's symbol: small ones first, so
    /// larger ones stand over them. Then the names there's room for.
    fn draw_airports(&self, scene: &mut Scene, fonts: &mut UiFonts, stage: Rect, taken: Option<Rect>) {
        let seen = stage.inflate(12.0, 12.0);
        let in_sight: Vec<(Point, &ChartPoint)> = (self.points.iter())
            .map(|p| (self.at(stage, p.x, p.y), &p.point))
            .filter(|(at, _)| seen.contains(*at))
            .collect();
        for size in [AirportSize::Small, AirportSize::Medium, AirportSize::Large] {
            let radius = self.radius(size);
            let ink = if size == AirportSize::Small { tokens::CHART_MAGENTA } else { tokens::CHART_BLUE };
            for (usable, color) in [(false, tokens::PAPER_RULE_STRONG), (true, ink)] {
                let these = in_sight.iter().filter(|(_, p)| p.size == size && p.usable == usable);
                let (mut shapes, mut ticks) = (BezPath::new(), BezPath::new());
                for (at, point) in these {
                    if radius < 2.5 {
                        let corner = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                        let corner = corner.map(|(x, y)| Point::new(at.x + radius * x, at.y + radius * y));
                        shapes.move_to(corner[0]);
                        corner[1..].iter().for_each(|&p| shapes.line_to(p));
                        shapes.close_path();
                    } else {
                        shapes.extend(Circle::new(*at, radius).path_elements(0.1));
                        let (sin, cos) = f64::from(point.heading).to_radians().sin_cos();
                        let along = vello::kurbo::Vec2::new(sin, -cos) * (0.7 * radius);
                        ticks.move_to(*at - along);
                        ticks.line_to(*at + along);
                    }
                }
                if !shapes.is_empty() {
                    scene.fill(Fill::NonZero, Affine::IDENTITY, color, None, &shapes);
                }
                if !ticks.is_empty() {
                    let line = Stroke::new(0.28 * radius);
                    scene.stroke(&line, Affine::IDENTITY, tokens::PAPER_RAISED, None, &ticks);
                }
            }
        }
        // Names from the first in the list, each where nothing else is named: the search box, the
        // layers and the scale bar have their places already.
        let mut kept =
            vec![Rect::new(stage.x0, stage.y0, stage.x1, stage.y0 + 64.0), self.scale_bar(stage).0];
        kept.extend(taken);
        let close = self.radius(AirportSize::Small) >= 3.0;
        let mut named = 0;
        for (at, point) in &in_sight {
            if named == NAMES {
                break;
            }
            // Far out, only the larger ones are named.
            if !close && point.size == AirportSize::Small {
                continue;
            }
            let x = at.x + self.radius(point.size) + 4.0;
            // About as wide as its text, before shaping it.
            let wide = 7.2 * point.code.chars().count() as f64;
            let place = Rect::new(x, at.y - 7.0, x + wide, at.y + 7.0);
            if !stage.contains(*at) || kept.iter().any(|k| k.inflate(4.0, 3.0).overlaps(place)) {
                continue;
            }
            let color = match (point.usable, point.size) {
                (false, _) => tokens::INK_2,
                (_, AirportSize::Small) => tokens::CHART_MAGENTA,
                _ => tokens::CHART_BLUE,
            };
            // On paper of its own, so the points behind don't break its letters.
            scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::TERRAIN_0, None, &place.inflate(1.0, -1.0));
            let spec = TextSpec::data(tokens::TYPE_11, 700, color);
            fonts.draw_text(scene, &point.code, x, at.y - 7.0, spec, None);
            kept.push(place);
            named += 1;
        }
    }

    /// Where the chosen airport's data block goes, beside its symbol and inside the chart.
    fn block(&self, stage: Rect, airport: &AirportChoice) -> Rect {
        let at = self.at(stage, airport.at[1].to_radians(), mercator(airport.at[0]));
        let x0 = if at.x + 252.0 < stage.x1 { at.x + 22.0 } else { at.x - 252.0 };
        Rect::new(x0, at.y - 24.0, x0 + 230.0, at.y + 20.0)
    }

    /// The chosen airport: a ring about its symbol, and its name, elevation and longest runway.
    fn draw_chosen(&self, scene: &mut Scene, fonts: &mut UiFonts, stage: Rect, airport: &AirportChoice) {
        let at = self.at(stage, airport.at[1].to_radians(), mercator(airport.at[0]));
        if !stage.inflate(20.0, 20.0).contains(at) {
            return;
        }
        let ring = |scene: &mut Scene, color: Color, width: f64| {
            scene.stroke(&Stroke::new(width), Affine::IDENTITY, color, None, &Circle::new(at, 14.0));
        };
        ring(scene, tokens::INK_0, 6.0);
        ring(scene, tokens::SIGN_YELLOW, 3.2);
        let block = self.block(stage, airport);
        let card = RoundedRect::from_rect(block, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_RAISED, None, &card);
        let edge = RoundedRect::from_rect(block.inset(-0.75), tokens::RADIUS_SM);
        scene.stroke(&Stroke::new(1.5), Affine::IDENTITY, tokens::INK_0, None, &edge);
        let room = block.width() as f32 - 16.0;
        let title = TextSpec::data(tokens::TYPE_12, 700, tokens::INK_0);
        let code = format!(" ({})", airport.icao);
        let code_width = fonts.shape(&code, title, None).width();
        let name = crate::airport_finder::fit(fonts, &airport.name, title, room - code_width);
        fonts.draw_text(scene, &format!("{name}{code}"), block.x0 + 8.0, block.y0 + 5.0, title, None);
        let mut facts = format!("{} ft", format_thin_grouped_int(i64::from(airport.elevation_ft)));
        if let Some(longest) = airport.longest_runway() {
            let length = format_thin_grouped_int(i64::from(longest.length_ft));
            facts.push_str(&format!(" · longest {length} ft"));
        }
        let spec = TextSpec::data(tokens::TYPE_11, 400, tokens::INK_1);
        fonts.draw_text(scene, &facts, block.x0 + 8.0, block.y0 + 23.0, spec, None);
    }

    /// The scale bar's card, how long the bar is, pixels, and the nautical miles that stands for.
    fn scale_bar(&self, stage: Rect) -> (Rect, f64, f64) {
        const BARS: [f64; 13] =
            [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0];
        let pixels = |miles: f64| miles * NM / self.metres();
        let miles = BARS.into_iter().rev().find(|&m| pixels(m) <= 180.0).unwrap_or(BARS[0]);
        let long = pixels(miles);
        let wide = (long + 28.0).max(84.0);
        let card = Rect::new(stage.x1 - 16.0 - wide, stage.y1 - 50.0, stage.x1 - 16.0, stage.y1 - 14.0);
        (card, long, miles)
    }

    /// A bar of a round number of nautical miles, true in the middle of the chart.
    fn draw_scale_bar(&self, scene: &mut Scene, fonts: &mut UiFonts, stage: Rect) {
        let (card, long, miles) = self.scale_bar(stage);
        let shape = RoundedRect::from_rect(card, tokens::RADIUS_SM);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::PAPER_RAISED, None, &shape);
        let edge = RoundedRect::from_rect(card.inset(-0.75), tokens::RADIUS_SM);
        scene.stroke(&Stroke::new(1.5), Affine::IDENTITY, tokens::INK_0, None, &edge);
        let (x0, y) = (card.x0 + 14.0, card.y1 - 10.0);
        let mut bar = BezPath::new();
        bar.move_to((x0, y));
        bar.line_to((x0 + long, y));
        for x in [x0, x0 + 0.5 * long, x0 + long] {
            bar.move_to((x, y - 6.0));
            bar.line_to((x, y + 4.0));
        }
        scene.stroke(&Stroke::new(2.0), Affine::IDENTITY, tokens::INK_0, None, &bar);
        let spec = TextSpec::data(tokens::TYPE_11, 400, tokens::INK_0);
        fonts.draw_text(scene, "0", x0 - 2.0, card.y0 + 4.0, spec, None);
        let text = format!("{} nm", format_thin_grouped_int(miles as i64));
        fonts.draw_text_right(scene, &text, card.x1 - 8.0, card.y0 + 4.0, spec);
    }
}

/// An angle as a chart labels it: "43°45'N", or "60°W" at a whole degree.
fn angle(degrees: f64, [positive, negative]: [&str; 2]) -> String {
    let minutes = (degrees.abs() * 60.0).round() as i64;
    let side = match minutes {
        0 | 10_800 => "",
        _ if degrees > 0.0 => positive,
        _ => negative,
    };
    match minutes % 60 {
        0 => format!("{}°{side}", minutes / 60),
        rest => format!("{}°{rest:02}'{side}", minutes / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: Rect = Rect::new(468.0, 0.0, 1_920.0, 884.0);

    fn point(code: &str, lat: f64, lon: f64) -> ChartPoint {
        ChartPoint {
            code: code.to_owned(),
            name: code.to_owned(),
            at: [lat, lon],
            size: AirportSize::Large,
            usable: true,
            heading: 0.0,
        }
    }

    #[test]
    fn a_place_stays_under_the_pointer_as_the_chart_zooms() {
        let mut chart = Chart::default();
        chart.set_points(vec![point("KJAC", 43.6, -110.7)]);
        chart.look_at([43.6, -110.7]);
        assert!((chart.metres() - FIRST_LOOK_M).abs() < 0.01);
        let about = Point::new(1_500.0, 300.0);
        let under = |chart: &Chart| {
            let from = about - STAGE.center();
            [chart.middle[0] + from.x / chart.scale, chart.middle[1] - from.y / chart.scale]
        };
        let before = under(&chart);
        chart.zoom(STAGE, about, 2.5);
        chart.zoom(STAGE, about, -3.0);
        let after = under(&chart);
        assert!((0..2).all(|i| (after[i] - before[i]).abs() < 1e-9), "{before:?} {after:?}");
        assert!(chart.moved);
        // Dragged 100 pixels right, what was in the middle is 100 pixels right of it.
        chart.look_at([43.6, -110.7]);
        chart.drag(STAGE, 100.0, -40.0);
        let at = chart.at(STAGE, (-110.7_f64).to_radians(), mercator(43.6));
        assert!(
            (at.x - STAGE.center().x - 100.0).abs() < 1e-6 && (at.y - STAGE.center().y + 40.0).abs() < 1e-6
        );
    }

    #[test]
    fn the_map_covers_the_chart_however_far_out_and_near_the_poles() {
        let mut chart = Chart::default();
        chart.look_at([78.2, 15.5]);
        for _ in 0..40 {
            chart.zoom(STAGE, Point::new(700.0, 100.0), -1.0);
        }
        assert!(chart.scale * TAU >= STAGE.width() - 1e-6);
        let top = mercator(MAX_LATITUDE);
        assert!(chart.middle[1] + 0.5 * STAGE.height() / chart.scale <= top + 1e-9);
        for _ in 0..80 {
            chart.zoom(STAGE, Point::new(700.0, 100.0), 1.0);
        }
        assert!((EARTH_M / chart.scale - CLOSEST_M).abs() < 1e-6);
    }

    #[test]
    fn a_click_picks_the_nearest_airport_across_the_antimeridian_too() {
        let mut chart = Chart::default();
        let shut = ChartPoint { usable: false, ..point("SHUT", -16.69, -179.875) };
        chart.set_points(vec![point("NFNL", -16.467, 179.340), point("NFNM", -16.691, -179.877), shut]);
        chart.look_at([-16.6, 179.8]);
        chart.zoom(STAGE, STAGE.center(), -2.0);
        for (code, lat, lon) in [("NFNL", -16.467, 179.340_f64), ("NFNM", -16.691, -179.877)] {
            let at = chart.at(STAGE, lon.to_radians(), mercator(lat));
            assert!(STAGE.contains(at), "{code} is at {at:?}");
            assert_eq!(chart.pick(STAGE, at + (3.0, 3.0)).unwrap().code, code);
        }
        assert!(chart.pick(STAGE, STAGE.center() + (0.0, 300.0)).is_none());
    }

    #[test]
    fn angles_are_labelled_as_charts_have_them() {
        assert_eq!(angle(43.75, ["N", "S"]), "43°45'N");
        assert_eq!(angle(-60.0, ["E", "W"]), "60°W");
        assert_eq!(angle(0.0, ["E", "W"]), "0°");
        assert_eq!(angle(-180.0, ["E", "W"]), "180°");
        assert_eq!(angle(-0.25, ["N", "S"]), "0°15'S");
    }
}
