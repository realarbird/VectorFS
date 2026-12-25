//! A runway as the airport database dresses it (docs/design/m8-every-airport.md): its surface, and
//! the paint and lights each end's data gives, no more. The six typed-in airports have no dress and
//! don't come here.
//!
//! Each end's marks and lamps are worked out first as a plan, in metres along and across the
//! runway from that end ([`paint_plan`], [`light_plan`]), and then laid on the surface.
//!
//! Dimensions come from:
//! - FAA AC 150/5340-1M, Standards for Airport Markings (2019), for paint on the runways the FAA
//!   lists;
//! - EASA CS-ADR-DSN Issue 7 (2025), chapters L and M, which publishes ICAO Annex 14's rules, for
//!   paint and lights on every other;
//! - FAA AC 150/5340-30J, Design and Installation Details for Airport Visual Aids (2018), for
//!   runway lights, end identifier lights and PAPIs, and AC 150/5345-46E (2016) for their
//!   intensities;
//! - FAA Order JO 6850.2B, Visual Guidance Lighting Systems (2010), for the approach lights, and
//!   UFC 3-535-01 (Change 4, 2023), 3-1.3, for the ALSF-1, cut at the 2,400 ft the FAA's own data
//!   guide gives it.

use bytemuck::{Pod, Zeroable};
use glam::{DQuat, DVec3};
use vfs_core::geodesy::to_ecef;
use vfs_core::math::DEG;
use vfs_world::airports::Runway;
use vfs_world::dress::{ApproachSystem, Dress, EdgeLights, Paint as Marks, Surface};

use super::{
    AMBER, APPROACH_LAMP, ASPHALT_LIFT, BAR_LIGHT_LIFT, CENTRELINE_ALTERNATE, CENTRELINE_LAMP,
    CENTRELINE_LIFT, CENTRELINE_RED, CENTRELINE_SPACING, EDGE_LIGHT_LIFT, EDGE_LIGHT_SETBACK, FOOT, Frame,
    GLYPH_STROKE, GREEN, Geometry, Light, LightKind, PAPI_LAMP, Paint, RED, RUNWAY_LAMP, SURFACE_COLUMNS,
    SURFACE_SPACING, WHITE, geodetic_up, glyph, ground_height,
};

/// How much higher a longer runway's pavement lies than a shorter one's it crosses, metres, so
/// where asphalt crosses concrete one of them shows.
const CROSSING_LIFT: f64 = 0.003;
/// The runways that show rubber: as long and as wide as the ones airliners land on. Estimates.
const RUBBER_LENGTH: f64 = 1_800.0;
const RUBBER_WIDTH: f64 = 42.0;

// Paint.

/// What a painted mark is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Mark {
    Designation,
    Centerline,
    Threshold,
    AimingPoint,
    TouchdownZone,
    Edge,
    /// The bar across the runway at a displaced threshold.
    DisplacedBar,
    /// The arrows and arrowheads before a displaced threshold.
    Arrow,
}

/// A mark's shape: metres past the runway's end and right of its centerline.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Shape {
    /// From and to along the runway, then across it.
    Rect(f64, f64, f64, f64),
    /// A line this wide through these points.
    Line(Vec<(f64, f64)>, f64),
}

/// A mark on `end`'s half of the runway, 0 or 1, in that end's coordinates.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Painted {
    pub mark: Mark,
    pub end: usize,
    pub shape: Shape,
}

/// The first of an end's marks starts this far past its threshold: 20 ft, and ICAO's 6 m.
const FIRST_MARK: f64 = 20.0 * FOOT;
/// FAA threshold stripes: 150 ft long, 5.75 ft wide and apart, and twice that apart at the
/// centerline, out to 4 ft from the runway's edge and 92 ft at most (AC 150/5340-1M, 2.5.5); on
/// the standard 75 ft runway, 5.5 ft instead.
const FAA_STRIPE: f64 = 5.75 * FOOT;
const FAA_STRIPE_75: f64 = 5.5 * FOOT;
const FAA_STRIPE_LENGTH: f64 = 150.0 * FOOT;
/// ICAO's: at least 30 m long, about 1.8 m wide and apart, out to 27 m (CS ADR-DSN.L.535).
const ICAO_STRIPE: f64 = 1.8;
const ICAO_STRIPE_LENGTH: f64 = 30.0;
/// The FAA's numerals and letters are 60 ft tall; ICAO's at least 9 m, in the same proportions
/// (Figure A-6; Figure L-2).
const FAA_GLYPH: f64 = 60.0 * FOOT;
const ICAO_GLYPH: f64 = 9.0;
/// The FAA's aiming point starts 1,020 ft past the threshold, is 150 ft long (100 ft on a runway
/// under 4,200 ft), and on a runway 150 ft wide its two bars are 30 ft wide and 72 ft apart, in
/// proportion on a narrower one (2.6).
const FAA_AIMING: f64 = 1_020.0 * FOOT;
/// The FAA's touchdown zone bars: 75 ft long, starting 520, 1,520, 2,020, 2,520 and 3,020 ft past
/// the threshold, in threes, twos, twos, ones and ones, each 6 ft wide and 5 ft apart (2.7).
const FAA_TOUCHDOWN: [(f64, u32); 5] = [(520.0, 3), (1_520.0, 2), (2_020.0, 2), (2_520.0, 1), (3_020.0, 1)];

/// Everything painted on a paved runway with these ends, by what each end's paint is.
pub(super) fn paint_plan(ends: [(&Runway, &Dress); 2]) -> Vec<Painted> {
    let mut plan = Vec::new();
    if !ends[0].1.surface.paved() {
        return plan;
    }
    let length = ends[0].0.length;
    let displaced = ends.map(|(runway, _)| runway.displaced.unwrap_or(0.0));
    let between = length - displaced[0] - displaced[1];
    // Where each end's own marks leave the centerline free to start.
    let mut clear = displaced;
    for (end, (runway, dress)) in ends.into_iter().enumerate() {
        if dress.paint == Marks::None {
            continue;
        }
        let mut add = |mark, shape| plan.push(Painted { mark, end, shape });
        let from = displaced[end];
        let bars = matches!(dress.paint, Marks::NonPrecision | Marks::Precision);
        let mut next = from + FIRST_MARK;
        if bars {
            let length = if dress.faa { FAA_STRIPE_LENGTH } else { ICAO_STRIPE_LENGTH };
            let (stripes, wide) = threshold_stripes(runway.width, dress.faa);
            for k in 0..stripes {
                let inner = wide * f64::from(2 * k + 1);
                for side in [-1.0, 1.0] {
                    let shape = Shape::Rect(next, next + length, side * inner, side * (inner + wide));
                    add(Mark::Threshold, shape);
                }
            }
            next += length + 40.0 * FOOT;
        }
        for (points, width) in designation(&runway.id, runway.width, dress.faa, &mut next) {
            add(Mark::Designation, Shape::Line(points, width));
        }
        clear[end] = next + 40.0 * FOOT;
        if bars && let Some((start, long, inner, wide)) = aiming_point(between, runway.width, dress.faa) {
            for side in [-1.0, 1.0] {
                let (a, c) = (from + start, side * inner);
                add(Mark::AimingPoint, Shape::Rect(a, a + long, c, c + side * wide));
            }
        }
        if dress.paint == Marks::Precision {
            let both = ends.iter().all(|(_, d)| d.paint == Marks::Precision);
            let shrink = (runway.width / (150.0 * FOOT)).min(1.0);
            for (start, bars) in FAA_TOUCHDOWN {
                let (start, long) = (start * FOOT, 75.0 * FOOT);
                // Tables 2-3 and 2-4: 1,800 ft in the middle stays bare, between both ends' bars or
                // between these and the other end's aiming point; half a metre of grace, as the
                // length is the distance between two surveyed points.
                let far = start + long;
                let room = if both { 2.0 * (far + 900.0 * FOOT) } else { far + (1_800.0 + 1_170.0) * FOOT };
                if between < room - 0.5 {
                    continue;
                }
                for bar in 0..bars {
                    let inner = shrink * FOOT * (36.0 + 11.0 * f64::from(bar));
                    for side in [-1.0, 1.0] {
                        let (a, c) = (from + start, side * inner);
                        let shape = Shape::Rect(a, a + long, c, c + side * shrink * 6.0 * FOOT);
                        add(Mark::TouchdownZone, shape);
                    }
                }
            }
        }
        if from > 0.0 && dress.paint != Marks::Numbers {
            displaced_marks(from, runway.width, dress.faa, &mut add);
        }
    }
    if ends.iter().any(|(_, d)| !matches!(d.paint, Marks::None | Marks::Numbers)) {
        centerline(ends, clear, &mut plan);
    }
    if ends.iter().any(|(_, d)| d.paint == Marks::Precision) {
        let half = ends[0].0.width / 2.0;
        // 36 in, or 18 in on a runway under 100 ft wide (2.8).
        let wide = if ends[0].0.width < 100.0 * FOOT - 0.1 { 18.0 } else { 36.0 } * FOOT / 12.0;
        for side in [-1.0, 1.0] {
            let shape = Shape::Rect(0.0, length, side * (half - wide), side * half);
            plan.push(Painted { mark: Mark::Edge, end: 0, shape });
        }
    }
    plan
}

/// The threshold stripes on each side of the centerline, and how wide each is and the gaps are.
fn threshold_stripes(width: f64, faa: bool) -> (u32, f64) {
    let half = width / 2.0;
    if !faa {
        let count = (half / (2.0 * ICAO_STRIPE)).floor().clamp(1.0, 8.0);
        return (count as u32, ICAO_STRIPE.min(27.0 / (2.0 * count)));
    }
    if (width - 75.0 * FOOT).abs() < 0.5 {
        return (3, FAA_STRIPE_75);
    }
    let reach = (half - 4.0 * FOOT).min(92.0 * FOOT) + 0.05;
    ((reach / (2.0 * FAA_STRIPE)).floor().max(1.0) as u32, FAA_STRIPE)
}

/// The aiming point's start past the threshold and its length, and its bars' inner edges' distance
/// from the centerline and their width; none where the runway's too short to hold both ends'.
fn aiming_point(between: f64, width: f64, faa: bool) -> Option<(f64, f64, f64, f64)> {
    let (start, long, inner, wide, full) = if faa {
        let long = if between >= 4_200.0 * FOOT - 0.5 { 150.0 } else { 100.0 };
        (FAA_AIMING, long * FOOT, 36.0 * FOOT, 30.0 * FOOT, 150.0 * FOOT)
    } else {
        // Table L-1.
        let start = if between >= 2_400.0 { 400.0 } else { 300.0 };
        (start, 45.0, 9.0, 9.0, 45.0)
    };
    let shrink = (width / full).min(1.0);
    (start + long < 0.5 * between).then_some((start, long, shrink * inner, shrink * wide))
}

/// A runway's name, its letter nearest the threshold and its number beyond, from `next`, which
/// moves to the number's far end; each stroke's points and width.
fn designation(name: &str, width: f64, faa: bool, next: &mut f64) -> Vec<(Vec<(f64, f64)>, f64)> {
    let (number, letters): (String, String) = name.chars().partition(char::is_ascii_digit);
    // The FAA never paints a leading zero; ICAO's rule has one before a single digit.
    let number = match number.parse::<u32>() {
        Ok(value) if faa => value.to_string(),
        Ok(value) => format!("{value:02}"),
        Err(_) => String::new(),
    };
    let tall = if faa { FAA_GLYPH } else { ICAO_GLYPH };
    // The FAA narrows the gap from 15 ft to 10, and then the characters, to stay 2 ft inside the
    // runway's edge (Painting Note 3).
    let room = width - 4.0 * FOOT;
    let mut out = Vec::new();
    for text in [letters, number] {
        let strokes: Vec<_> = text.chars().map(|ch| strokes(ch, text.len() == 1 && faa)).collect();
        if strokes.iter().all(Vec::is_empty) {
            continue;
        }
        let spans: Vec<(f64, f64)> = strokes.iter().map(|s| span(s)).collect();
        let inked: f64 = spans.iter().map(|(a, b)| b - a).sum();
        let gaps = (text.len() - 1) as f64;
        let scale = tall / FAA_GLYPH;
        let gap = if scale * (inked + 15.0 * FOOT * gaps) > room { 10.0 } else { 15.0 } * FOOT;
        let scale = scale.min(room / (inked + gap * gaps));
        let mut left = -0.5 * scale * (inked + gap * gaps);
        for (strokes, (from, to)) in strokes.iter().zip(spans) {
            for stroke in strokes {
                let points = stroke.iter().map(|&(x, y)| (*next + scale * y, left + scale * (x - from)));
                out.push((points.collect(), scale * GLYPH_STROKE));
            }
            left += scale * (to - from + gap);
        }
        // 20 ft between the letter and the number, 6 m by ICAO.
        *next += scale * FAA_GLYPH + 20.0 * FOOT;
    }
    if !out.is_empty() {
        *next -= 20.0 * FOOT;
    }
    out
}

/// A character's strokes, metres right of and up from its box's corner. The FAA's "1" alone stands
/// on a bar, so it isn't taken for the centerline (Figure A-6, note 5).
fn strokes(ch: char, alone: bool) -> Vec<Vec<(f64, f64)>> {
    let mut strokes: Vec<Vec<(f64, f64)>> =
        glyph(ch).into_iter().map(|s| s.into_iter().map(|(x, y)| (x * FOOT, y * FOOT)).collect()).collect();
    if ch == '1' && alone {
        strokes.push(vec![(4.0 * FOOT, 2.5 * FOOT), (16.0 * FOOT, 2.5 * FOOT)]);
    }
    strokes
}

/// How far across its box a character's ink reaches.
fn span(strokes: &[Vec<(f64, f64)>]) -> (f64, f64) {
    let across = strokes.iter().flatten().map(|p| p.0);
    let (from, to) = across.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
    (from - 0.5 * GLYPH_STROKE, to + 0.5 * GLYPH_STROKE)
}

/// The bar at a displaced threshold and what leads up to it. The FAA's bar is 10 ft wide, with a
/// row of arrowheads 5 ft before it and arrows down the centerline every 200 ft, the last one's tip
/// 80 ft before the threshold (Figure A-7). ICAO's bar is 1.8 m, with 30 m arrows 20 m apart
/// (Figure L-3).
fn displaced_marks(from: f64, width: f64, faa: bool, add: &mut impl FnMut(Mark, Shape)) {
    let half = width / 2.0;
    let bar = if faa { 10.0 * FOOT } else { 1.8 };
    add(Mark::DisplacedBar, Shape::Rect(from, from + bar, -half, half));
    let (head, spread, line) =
        if faa { (45.0 * FOOT, 7.5 * FOOT, 3.0 * FOOT) } else { (10.0, 10.0 / 3.0, 10.0 / 12.0) };
    // As wide as published, or as two side by side leave room for on a very narrow runway.
    let mut arrowhead = |tip: f64, across: f64| {
        let leg = |side: f64| (tip - head, across + side * (spread.min(width / 4.0) - 0.5 * line));
        add(Mark::Arrow, Shape::Line(vec![leg(-1.0), (tip, across), leg(1.0)], line));
    };
    if faa && from > head + 5.0 * FOOT {
        let count = if width < 60.0 * FOOT - 0.1 {
            2.0
        } else if width < 100.0 * FOOT - 0.1 {
            3.0
        } else {
            4.0
        };
        for k in 0..count as u32 {
            arrowhead(from - 5.0 * FOOT, width * ((f64::from(k) + 0.5) / count - 0.5));
        }
    }
    let (mut tip, long, every) =
        if faa { (from - 80.0 * FOOT, 120.0 * FOOT, 200.0 * FOOT) } else { (from - 14.0, 30.0, 50.0) };
    let mut tails = Vec::new();
    while tip - long >= 0.0 {
        arrowhead(tip, 0.0);
        tails.push(tip);
        tip -= every;
    }
    let shaft = if faa { 1.5 * FOOT } else { 0.45 } / 2.0;
    for tip in tails {
        add(Mark::Arrow, Shape::Rect(tip - long, tip - 0.8 * head, -shaft, shaft));
    }
}

/// The centerline between the two ends' own marks: the FAA's 120 ft stripes and 80 ft gaps (2.4),
/// 36, 18 or 12 in wide for a precision, nonprecision or visual runway; ICAO's 30 m and 20 m,
/// 0.45 m wide or 0.3 m on a runway of code 1 or 2 (CS ADR-DSN.L.530, Figure L-1). They stretch or
/// shrink alike so a whole number fits.
fn centerline(ends: [(&Runway, &Dress); 2], clear: [f64; 2], plan: &mut Vec<Painted>) {
    let faa = ends[0].1.faa;
    let (stripe, gap) = if faa { (120.0 * FOOT, 80.0 * FOOT) } else { (30.0, 20.0) };
    let kind = |k: Marks| ends.iter().any(|(_, d)| d.paint == k);
    let wide = match (faa, kind(Marks::Precision), kind(Marks::NonPrecision)) {
        (true, true, _) => 36.0 * FOOT / 12.0,
        (true, false, true) => 18.0 * FOOT / 12.0,
        (true, false, false) => FOOT,
        (false, false, false) => 0.3,
        (false, ..) => 0.45,
    };
    let run = ends[0].0.length - clear[0] - clear[1];
    if run < 10.0 {
        return;
    }
    let count = ((run + gap) / (stripe + gap)).round().max(1.0);
    let fit = run / (count * (stripe + gap) - gap);
    for k in 0..count as u32 {
        let a = clear[0] + fit * f64::from(k) * (stripe + gap);
        let shape = Shape::Rect(a, a + fit * stripe, -0.5 * wide, 0.5 * wide);
        plan.push(Painted { mark: Mark::Centerline, end: 0, shape });
    }
}

// Lights.

/// Where a lamp's light goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Beam {
    Round,
    /// At aircraft landing on this end.
    Landing(usize),
    /// At aircraft landing on its own end, turned this far away from the runway, radians.
    Splayed(f64),
}

/// How a lamp stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mount {
    /// This far over the ground, metres.
    Ground(f64),
    /// In the approach lights' plane, level with the threshold, or over the ground where that's
    /// higher.
    Plane,
}

/// A lamp of `end`'s, in that end's coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lamp {
    pub end: usize,
    pub along: f64,
    pub across: f64,
    pub colour: [f32; 3],
    /// Lens diameter, metres, and intensity, candela.
    pub fixture: (f32, f32),
    pub kind: LightKind,
    pub beam: Beam,
    pub mount: Mount,
}

/// Edge lights at most 200 ft apart, or 60 m by ICAO.
const FAA_EDGE_SPACING: f64 = 200.0 * FOOT;
const ICAO_EDGE_SPACING: f64 = 60.0;
/// Omnidirectional low and medium intensity fixtures, by the average the FAA asks of an L-860's
/// and an L-861's white light: 25 and 125 cd (AC 150/5345-46E, Table 3). A high intensity one is
/// the L-862's 10,000 cd, as the typed-in airports' are. The lens sizes are estimates.
const LOW_LAMP: (f32, f32) = (0.1, 25.0);
const MEDIUM_LAMP: (f32, f32) = (0.12, 125.0);
/// How far outside the runway's end its threshold and end lights stand, metres.
const END_SETBACK: f64 = 1.0;
/// 10 ft between threshold lights.
const THRESHOLD_SPACING: f64 = 10.0 * FOOT;
/// A flash is a little bluer than an incandescent lamp's light. An estimate.
const FLASH_WHITE: [f32; 3] = [0.86, 0.93, 1.0];
/// End identifier lights: 40 ft out from the runway's edge, turned 15 degrees away from it.
const IDENTIFIER_OUT: f64 = 40.0 * FOOT;
const IDENTIFIER_TURN: f64 = 15.0 * DEG;
/// Touchdown zone lights: bars of three, 5 ft apart, the inner ones 72 ft apart, every 100 ft from
/// 100 ft to 3,000 ft past the threshold, or to half the runway (AC 150/5340-30J, 3.3.2 and Figure
/// A-35); an L-850B's 5,000 cd.
const TOUCHDOWN_SPACING: f64 = 100.0 * FOOT;
const TOUCHDOWN_REACH: f64 = 3_000.0 * FOOT;
const TOUCHDOWN_LAMP: (f32, f32) = CENTRELINE_LAMP;
/// A PAPI's nearest unit stands 50 ft from the runway's edge and the others 30 ft apart (7.4.4,
/// 7.5.4.7).
const PAPI_EDGE: f64 = 50.0 * FOOT;
const PAPI_SPACING: f64 = 30.0 * FOOT;
/// Its units' settings about the path it shows, minutes of arc, nearest the runway first (Tables
/// 7-2 and 7-3).
const PAPI_FOUR: [f64; 4] = [30.0, 10.0, -10.0, -30.0];
const PAPI_TWO: [f64; 2] = [15.0, -15.0];

/// Every lamp on a runway with these ends: those its data gives, and none else.
pub(super) fn light_plan(ends: [(&Runway, &Dress); 2]) -> Vec<Lamp> {
    let mut plan = Vec::new();
    edge_lamps(ends, &mut plan);
    if ends.iter().any(|(_, d)| d.centerline_lights) {
        centerline_lamps(ends, &mut plan);
    }
    for (end, (runway, dress)) in ends.into_iter().enumerate() {
        end_lamps(end, runway, dress, &mut plan);
    }
    plan
}

/// Whether an end is flown on instruments, as its paint or approach lights say.
fn instrument(dress: &Dress) -> bool {
    matches!(dress.paint, Marks::NonPrecision | Marks::Precision) || dress.approach.is_some()
}

fn edge_fixture(lights: EdgeLights) -> (f32, f32) {
    match lights {
        EdgeLights::Low => LOW_LAMP,
        // A runway that's only said to be lit is taken for the commonest kind.
        EdgeLights::Medium | EdgeLights::Lit => MEDIUM_LAMP,
        EdgeLights::High => RUNWAY_LAMP,
    }
}

/// The edge lights between the two ends' own rows, in the colour each shows aircraft landing on
/// either end: red before a displaced threshold, and yellow over the last 2,000 ft or half the
/// runway beyond an instrument approach (AC 150/5340-30J, 2.3.1.1), or by ICAO over the last 600 m
/// or third of any (CS ADR-DSN.M.675).
fn edge_lamps(ends: [(&Runway, &Dress); 2], plan: &mut Vec<Lamp>) {
    let (runway, dress) = ends[0];
    let Some(lights) = dress.edge_lights else { return };
    let length = runway.length;
    let half = runway.width / 2.0 + EDGE_LIGHT_SETBACK;
    let seen = |end: usize, along: f64| {
        let (runway, dress) = ends[end];
        let caution = match (dress.faa, instrument(dress)) {
            (true, true) => (2_000.0 * FOOT).min(length / 2.0),
            (true, false) => 0.0,
            (false, _) => 600.0_f64.min(length / 3.0),
        };
        if along < runway.displaced.unwrap_or(0.0) {
            RED
        } else if length - along < caution {
            AMBER
        } else {
            WHITE
        }
    };
    let spacing = if dress.faa { FAA_EDGE_SPACING } else { ICAO_EDGE_SPACING };
    let count = (length / spacing).ceil() as u32;
    for k in 1..count {
        let along = length * f64::from(k) / f64::from(count);
        let colours = [seen(0, along), seen(1, length - along)];
        for side in [-1.0, 1.0] {
            let lamp = |end: usize, beam| Lamp {
                end,
                along: if end == 0 { along } else { length - along },
                across: if end == 0 { side * half } else { -side * half },
                colour: colours[end],
                fixture: edge_fixture(lights),
                kind: LightKind::Edge,
                beam,
                mount: Mount::Ground(EDGE_LIGHT_LIFT),
            };
            if colours[0] == colours[1] {
                plan.push(lamp(0, Beam::Round));
            } else {
                plan.extend([lamp(0, Beam::Landing(0)), lamp(1, Beam::Landing(1))]);
            }
        }
    }
}

/// Centerline lights every 50 ft, in the colour each shows aircraft landing on either end: red and
/// white by turns from 3,000 ft to go, red for the last 1,000, and dark before a displaced
/// threshold (AC 150/5340-30J, 3.3.1).
fn centerline_lamps(ends: [(&Runway, &Dress); 2], plan: &mut Vec<Lamp>) {
    let length = ends[0].0.length;
    let seen = |end: usize, along: f64| {
        let to_go = length - along;
        if along < ends[end].0.displaced.unwrap_or(0.0) {
            None
        } else if to_go < CENTRELINE_RED {
            Some(RED)
        } else if to_go < CENTRELINE_ALTERNATE {
            let station = ((CENTRELINE_ALTERNATE - to_go) / CENTRELINE_SPACING).floor() as u32;
            Some(if station.is_multiple_of(2) { RED } else { WHITE })
        } else {
            Some(WHITE)
        }
    };
    let count = (length / CENTRELINE_SPACING).round().max(1.0) as u32;
    for k in 0..count {
        let along = length * (f64::from(k) + 0.5) / f64::from(count);
        let colours = [seen(0, along), seen(1, length - along)];
        let lamp = |end: usize, colour, beam| Lamp {
            end,
            along: if end == 0 { along } else { length - along },
            across: 0.0,
            colour,
            fixture: CENTRELINE_LAMP,
            kind: LightKind::Centreline,
            beam,
            mount: Mount::Ground(CENTRELINE_LIFT),
        };
        match colours {
            [Some(a), Some(b)] if a == b => plan.push(lamp(0, a, Beam::Round)),
            _ => plan.extend(
                (0..2).filter_map(|end| colours[end].map(|colour| lamp(end, colour, Beam::Landing(end)))),
            ),
        }
    }
}

/// One end's threshold and end lights, touchdown zone lights, identifier lights, PAPI and approach
/// lights.
fn end_lamps(end: usize, runway: &Runway, dress: &Dress, plan: &mut Vec<Lamp>) {
    let displaced = runway.displaced.unwrap_or(0.0);
    let half = runway.width / 2.0 + EDGE_LIGHT_SETBACK;
    let threshold = if displaced > 0.0 { displaced } else { -END_SETBACK };
    let mut add = |along, across, colour, fixture, kind, beam, mount| {
        plan.push(Lamp { end, along, across, colour, fixture, kind, beam, mount });
    };
    let bar = Mount::Ground(BAR_LIGHT_LIFT);
    // Two groups either side of the runway: four lights each on an instrument runway and three on
    // any other, 10 ft apart from the edge lights' line inward (AC 150/5340-30J, 2.3.2.2), or
    // ICAO's six spread over half the width (CS ADR-DSN.M.680, M.685).
    let inward: Vec<f64> = if dress.faa {
        let lights = if instrument(dress) && dress.edge_lights != Some(EdgeLights::Low) { 4 } else { 3 };
        let fit = (half / THRESHOLD_SPACING).floor().max(1.0) as u32;
        (0..lights.min(fit)).map(|k| half - THRESHOLD_SPACING * f64::from(k)).collect()
    } else {
        vec![half, 0.75 * half, 0.5 * half]
    };
    if let Some(lights) = dress.edge_lights {
        let fixture = edge_fixture(lights);
        for &across in &inward {
            for side in [-1.0, 1.0] {
                let seen = Beam::Landing(1 - end);
                add(-END_SETBACK, side * across, RED, fixture, LightKind::End, seen, bar);
            }
        }
        if dress.approach.is_none() {
            // A displaced threshold's stand outward from the edge lights' line, clear of aircraft
            // rolling over it.
            let outward = |across: f64| if displaced > 0.0 { 2.0 * half - across } else { across };
            for &across in &inward {
                for side in [-1.0, 1.0] {
                    let across = side * outward(across);
                    add(threshold, across, GREEN, fixture, LightKind::Threshold, Beam::Landing(end), bar);
                }
            }
        }
    }
    if let Some(system) = dress.approach {
        // The approach lights' own threshold bar, inset where the threshold is displaced.
        let mount = if displaced > 0.0 { Mount::Ground(CENTRELINE_LIFT) } else { bar };
        for across in threshold_bar(system, runway.width) {
            add(threshold, across, GREEN, RUNWAY_LAMP, LightKind::Threshold, Beam::Landing(end), mount);
        }
        for (station, across, colour, kind) in approach_system(system) {
            let along = displaced - station;
            let mount = if along >= 0.0 { Mount::Ground(CENTRELINE_LIFT) } else { Mount::Plane };
            add(along, across, colour, APPROACH_LAMP, kind, Beam::Landing(end), mount);
        }
    }
    if dress.touchdown_lights {
        let bars = (TOUCHDOWN_REACH.min(runway.length / 2.0) / TOUCHDOWN_SPACING + 1e-6).floor() as u32;
        for bar in 1..=bars {
            for k in 0..3 {
                let across = FOOT * (36.0 + 5.0 * f64::from(k));
                for side in [-1.0, 1.0] {
                    let along = displaced + TOUCHDOWN_SPACING * f64::from(bar);
                    let mount = Mount::Ground(CENTRELINE_LIFT);
                    let (kind, beam) = (LightKind::TouchdownZone, Beam::Landing(end));
                    add(along, side * across, WHITE, TOUCHDOWN_LAMP, kind, beam, mount);
                }
            }
        }
    }
    if dress.identifier_lights {
        for side in [-1.0, 1.0] {
            let across = side * (runway.width / 2.0 + IDENTIFIER_OUT);
            let beam = Beam::Splayed(side * IDENTIFIER_TURN);
            let mount = Mount::Ground(0.6);
            add(threshold, across, FLASH_WHITE, APPROACH_LAMP, LightKind::Identifier, beam, mount);
        }
    }
    if let Some(papi) = dress.papi {
        let settings: &[f64] = if papi.units == 2 { &PAPI_TWO } else { &PAPI_FOUR };
        let along = displaced + papi_distance(runway, papi.units, papi.angle);
        let side = if papi.right { 1.0 } else { -1.0 };
        for (unit, minutes) in settings.iter().enumerate() {
            let across = side * (runway.width / 2.0 + PAPI_EDGE + PAPI_SPACING * unit as f64);
            let kind = LightKind::PapiUnit((papi.angle + minutes / 60.0) * DEG);
            add(along, across, WHITE, PAPI_LAMP, kind, Beam::Landing(end), Mount::Ground(0.8));
        }
    }
}

/// How far past the threshold a PAPI stands: where the lowest path it shows as on course crosses
/// the threshold at the height for the aircraft that use the runway, allowing for its slope (AC
/// 150/5340-30J, 7.5.4.3 and Table 7-1). The height is taken as 40 ft for a two-unit PAPI, and for
/// a four-unit one 45 ft, or 50 ft on a runway of 6,000 ft or more.
fn papi_distance(runway: &Runway, units: u8, angle: f64) -> f64 {
    let (height, low) = match units {
        2 => (40.0, PAPI_TWO[1]),
        _ if runway.length < 6_000.0 * FOOT => (45.0, PAPI_FOUR[2]),
        _ => (50.0, PAPI_FOUR[2]),
    };
    let slope = (runway.end_elevation - runway.elevation) / runway.length;
    let rise = ((angle + low / 60.0) * DEG).tan() + slope;
    (height * FOOT / rise.max(0.01)).min(0.4 * runway.length)
}

/// Where an approach light system's green threshold bar has its lights: 10 ft apart between the
/// edge lights' lines, or for the ALSFs 5 ft apart and out to 45 ft past the runway's edges.
fn threshold_bar(system: ApproachSystem, width: f64) -> impl Iterator<Item = f64> {
    let (reach, spacing) = match system {
        ApproachSystem::Alsf1 | ApproachSystem::Alsf2 => (width / 2.0 + 45.0 * FOOT, 5.0 * FOOT),
        _ => (width / 2.0 + EDGE_LIGHT_SETBACK, THRESHOLD_SPACING),
    };
    let gaps = (2.0 * reach / spacing).round().max(1.0) as u32;
    (0..=gaps).map(move |k| reach * (2.0 * f64::from(k) / f64::from(gaps) - 1.0))
}

/// An approach light system's lamps past its threshold bar: how far out from the threshold and
/// right of the centerline each stands, seen from the approach, metres, with its color and kind.
fn approach_system(system: ApproachSystem) -> Vec<(f64, f64, [f32; 3], LightKind)> {
    use ApproachSystem::{Alsf1, Alsf2, Mals, Malsf, Malsr, Ssalr};
    let mut lamps = Vec::new();
    let mut bar = |station: u32, across: &[f64], colour| {
        for &feet in across {
            lamps.push((f64::from(station) * FOOT, feet * FOOT, colour, LightKind::ApproachSteady));
        }
    };
    // `count` lamps `apart` feet from each other, the first `from` feet out, on both sides.
    let wings = |from: f64, count: u32, apart: f64| -> Vec<f64> {
        (0..count).map(|k| from + apart * f64::from(k)).flat_map(|c| [-c, c]).collect()
    };
    let center = |apart: f64| [-2.0, -1.0, 0.0, 1.0, 2.0].map(|k| k * apart);
    // 40.5 inches.
    let barrette = center(3.375);
    let flashers: Vec<u32> = match system {
        Mals | Malsf | Malsr => {
            (1..=7).for_each(|k| bar(200 * k, &center(2.5), WHITE));
            // A crossbar 66 ft long.
            bar(1_000, &wings(23.0, 5, 2.5), WHITE);
            match system {
                Malsf => vec![1_000, 1_200, 1_400],
                Malsr => (0..5).map(|k| 1_600 + 200 * k).collect(),
                _ => Vec::new(),
            }
        }
        Ssalr => {
            (1..=7).for_each(|k| bar(200 * k, &barrette, WHITE));
            // A crossbar 70 ft long.
            bar(1_000, &wings(15.0, 5, 5.0), WHITE);
            (0..5).map(|k| 1_600 + 200 * k).collect()
        }
        Alsf1 | Alsf2 => {
            (1..=24).for_each(|k| bar(100 * k, &barrette, WHITE));
            bar(1_000, &wings(15.0, 8, 5.0), WHITE);
            if system == Alsf2 {
                // The side rows, in line with the touchdown zone lights, and the 500 ft bar halfway
                // between them and the centerline's.
                (1..=9).for_each(|k| bar(100 * k, &wings(36.0, 3, 5.0), RED));
                bar(500, &wings(0.5 * (6.75 + 36.0) - 7.5, 4, 5.0), WHITE);
            } else {
                // The pre-threshold and terminating bars.
                bar(100, &wings(75.0, 5, 3.5), RED);
                bar(200, &wings(15.0, 3, 5.0), RED);
            }
            (10..=24).map(|k| 100 * k).collect()
        }
    };
    let of = flashers.len() as u32;
    for (index, station) in (0..).zip(flashers) {
        lamps.push((f64::from(station) * FOOT, 0.0, FLASH_WHITE, LightKind::Flasher { index, of }));
    }
    lamps
}

// Laying them.

/// A point on an unpaved runway: where it is, relative to the airport's anchor, and on the runway.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct TurfVertex {
    pub position: [f32; 3],
    /// 0 mown grass, 1 gravel, 2 bare earth, 3 snow.
    pub material: f32,
    /// Metres from the runway's end and right of its centerline.
    pub along: f32,
    pub across: f32,
    /// The runway's length and half its width, metres.
    pub length: f32,
    pub half: f32,
}

/// The unpaved runways: grass, which takes the color of the ground around it, and the rest, which
/// have their own.
#[derive(Default, Debug)]
pub struct Turf {
    pub vertices: Vec<TurfVertex>,
    pub grass: Vec<u32>,
    pub bare: Vec<u32>,
}

impl Turf {
    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }
}

fn material(surface: Surface) -> Option<f32> {
    Some(match surface {
        Surface::Asphalt | Surface::Concrete => return None,
        Surface::Grass => 0.0,
        Surface::Gravel => 1.0,
        Surface::Dirt | Surface::Unpaved | Surface::Unknown => 2.0,
        Surface::Snow => 3.0,
    })
}

impl Geometry {
    /// Lays a dressed runway from its two ends' frames: its surface, paint and lights. `rank` is
    /// how many of the airport's runways are shorter.
    pub(super) fn dressed(&mut self, frames: [Frame; 2], dresses: [&Dress; 2], rank: usize) {
        let runway = frames[0].runway;
        let surface = dresses[0].surface;
        let rubber = surface.paved() && runway.length >= RUBBER_LENGTH && runway.width >= RUBBER_WIDTH;
        let frames = frames.map(|frame| Frame { rubber, ..frame });
        let ends = [(frames[0].runway, dresses[0]), (frames[1].runway, dresses[1])];
        match material(surface) {
            Some(material) => self.turf(&frames[0], material),
            None => self.pavement(&frames[0], surface, ASPHALT_LIFT + CROSSING_LIFT * rank.min(3) as f64),
        }
        for Painted { end, shape, .. } in paint_plan(ends) {
            match shape {
                Shape::Rect(a0, a1, c0, c1) => self.quad(&frames[end], a0, a1, c0, c1),
                Shape::Line(points, width) => self.stroke(&frames[end], &points, width),
            }
        }
        let lamps = light_plan(ends);
        if lamps.is_empty() {
            return;
        }
        let strip = surface.paved().then(|| frames[0].strip());
        // Which way aircraft landing on each end are, level at its threshold, and how high that is.
        let approaches = [0, 1].map(|end: usize| {
            let displaced = frames[end].runway.displaced.unwrap_or(0.0);
            let (threshold, _) = frames[end].place(displaced, 0.0, 0.0);
            let (out, _) = frames[end].place(displaced - 100.0, 0.0, 0.0);
            let up = geodetic_up(threshold);
            let back = out - threshold;
            ((back - up * back.dot(up)).normalize(), up)
        });
        let heights = frames.each_ref().map(|f| height(f, f.runway.displaced.unwrap_or(0.0), 0.0));
        for lamp in lamps {
            let frame = &frames[lamp.end];
            let ecef = match lamp.mount {
                Mount::Ground(lift) => frame.place(lamp.along, lamp.across, lift).0,
                Mount::Plane => {
                    let ground = height(frame, lamp.along, lamp.across);
                    let (lat, lon) = frame.at(lamp.along, lamp.across);
                    DVec3::from(to_ecef(lat, lon, ground.max(heights[lamp.end]) + 0.9))
                }
            };
            let aim = match lamp.beam {
                Beam::Round => None,
                Beam::Landing(end) => Some(approaches[end].0),
                Beam::Splayed(turn) => {
                    let (out, up) = approaches[lamp.end];
                    // `out` faces back down the approach, where the runway's right is on its left,
                    // so a turn away from the runway on its right is anticlockwise from above.
                    Some((DQuat::from_axis_angle(up, turn) * out).normalize())
                }
            };
            let (size, intensity_cd) = lamp.fixture;
            let strip = strip.filter(|_| lamp.kind.on_pavement().is_some());
            self.lights.push(Light {
                ecef,
                colour: lamp.colour,
                size,
                intensity_cd,
                kind: lamp.kind,
                aim,
                strip,
            });
        }
    }

    /// A paved runway's surface.
    fn pavement(&mut self, frame: &Frame, surface: Surface, lift: f64) {
        let paint = match (surface, frame.rubber) {
            (Surface::Concrete, true) => Paint::Concrete,
            (Surface::Concrete, false) => Paint::CleanConcrete,
            _ => Paint::None,
        };
        let length = frame.runway.length;
        let base = self.vertices.len() as u32;
        let mut indices = Vec::new();
        for (along, across) in lattice(frame.runway, base, &mut indices) {
            // Clean concrete still knows how far along it is, for its joints.
            let near = along.min(length - along).max(0.0) as f32;
            let touchdown = if paint == Paint::None && !frame.rubber { -1.0 } else { near };
            self.vertex_at(frame.place(along, across, lift), paint, touchdown, across as f32);
        }
        self.indices.extend(indices);
    }

    /// An unpaved runway's, laid over the terrain's own ground.
    fn turf(&mut self, frame: &Frame, material: f32) {
        let runway = frame.runway;
        let base = self.turf.vertices.len() as u32;
        let grass = material == 0.0;
        let indices = if grass { &mut self.turf.grass } else { &mut self.turf.bare };
        for (along, across) in lattice(runway, base, indices) {
            let (ecef, _) = frame.place(along, across, ASPHALT_LIFT);
            self.turf.vertices.push(TurfVertex {
                position: (ecef - self.anchor).as_vec3().to_array(),
                material,
                along: along as f32,
                across: across as f32,
                length: runway.length as f32,
                half: (runway.width / 2.0) as f32,
            });
        }
    }
}

/// The ground's ellipsoid height at a point on `frame`'s runway or its approach.
fn height(frame: &Frame, along: f64, across: f64) -> f64 {
    let (lat, lon) = frame.at(along, across);
    ground_height(frame.surface, lat, lon, frame.runway.elevation)
}

/// The points of a runway's surface, along and across it, and into `indices` its triangles, their
/// first vertex `base`: as the typed-in airports' asphalt is laid.
fn lattice(runway: &Runway, base: u32, indices: &mut Vec<u32>) -> Vec<(f64, f64)> {
    let rows = (runway.length / SURFACE_SPACING).ceil().max(1.0) as u32;
    let half = runway.width / 2.0;
    let stride = SURFACE_COLUMNS + 1;
    let mut points = Vec::new();
    for s in 0..=rows {
        let along = runway.length * f64::from(s) / f64::from(rows);
        for k in 0..=SURFACE_COLUMNS {
            points.push((along, half * (2.0 * f64::from(k) / f64::from(SURFACE_COLUMNS) - 1.0)));
        }
        if s > 0 {
            for k in 0..SURFACE_COLUMNS {
                let a = base + (s - 1) * stride + k;
                let c = base + s * stride + k;
                indices.extend([a, a + 1, c, a + 1, c + 1, c]);
            }
        }
    }
    points
}

#[cfg(test)]
mod tests;
