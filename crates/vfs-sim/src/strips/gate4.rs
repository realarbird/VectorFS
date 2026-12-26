//! Gate 4, the profile (m7-strip-step1.md, "Gates, frozen now", item 4), under the lead's rulings
//! after both passes (m7-strip-step1.md, "The lead's rulings after both passes", 12 December).
//!
//! The two pass files hold each pass's reads as made, and the held reads file the reads held
//! until Antigravity ruled (m7-strip-step1.md, "The held reads"), joined to each pass's page 202
//! series here. The rulings are applied here, not in the files:
//! - Ruling 1: only points both passes read, as (a) or (b), count. A point read as (a) in one
//!   pass and (b) in the other counts as read in both (coincident rule (c)). In each pass, the
//!   rules run over both-read points only.
//! - Ruling 1, the cl_max increment: Figure 53's cl_max(δ) − cl_max(0), both terms from each
//!   pass, compared here. Page 202's cl_max is the cross-check, reported beside it with rule 7
//!   run the other way, and not used.
//! - Ruling 2: α_L0(0) is a least-squares fit; rule 6 stays for every other deflection. −15°'s
//!   membership in N₋ is reported per pass, and the table holds pass A's.
//! - Ruling 3: the 0009's peak isn't a (b) read in either pass. Past the 0009's peak only (a)
//!   counts, and its cl_max is the highest both-read point below the peak.
//! - Ruling 4: +20° is unread, so no control table has a +20° node, and the elevator's and
//!   rudder's tables have no node at ±20°.
//! - Ruling 6: B's (b) groups were read on crops centered on A's columns, so their agreement is
//!   listed as its own class and not claimed as independent.
//!
//! The flaps' profile commit (m7-strip-flaps.md, section 5) took the flaps' factor table and cl_max
//! increment from Report 661 instead. The pairing's checks on Figure 53 still gate both passes'
//! reads, which the profile no longer uses; the control-table test checks the flaps against
//! Report 661.
//!
//! The table holds pass A (item 4). Its α nodes are the lift chart's both-read symbols, with
//! pass A's α and cl; cm and cd at a node follow the lead's merge rule (m7-strip-step1.md, "Gate
//! 4's tests, drafted", answer 1), so the table is checked node by node for cl, cm and cd.
use serde_json::Value;
use std::collections::BTreeMap;
use vfs_core::{
    flight_model::{LiftingSurfaceKind, SectionPolarDefinition, StripAerodynamicsDefinition, StripControl},
    math::DEG,
    types::{Provenance, ProvenanceStatus},
};

use super::flight::Harness;
use super::gate_h::the_harness;
use super::profile;
use super::revision2::{with_the_tables, without_them};
use super::tap;

const PASS_A: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/m7-strip-pass-a.json"));
const PASS_B: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/m7-strip-pass-b.json"));
/// The held reads: ruling 2(c)'s window on page 202's 0° series in both passes, and pass A's
/// outward score of +30°'s lower bracket (ruling 1).
const HELD: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/m7-strip-held-reads.json"));

/// Gate 4's digitizing tolerances: α in degrees, then cl, cd and cm.
const TOL_ALPHA_DEG: f64 = 0.25;
const TOL_CL: f64 = 0.02;
const TOL_CD: f64 = 0.0004;
const TOL_CM: f64 = 0.005;

/// The charts held as lists, with their x and y tolerances. x is α in degrees, except on the
/// drag polars (cl) and Figure 53 (the deflection, in degrees).
const LISTS: [(&str, f64, f64); 8] = [
    ("2412-lift", TOL_ALPHA_DEG, TOL_CL),
    ("2412-lift-5.7M-negative", TOL_ALPHA_DEG, TOL_CL),
    ("2412-cm", TOL_ALPHA_DEG, TOL_CM),
    ("2412-drag", TOL_CL, TOL_CD),
    ("0009-lift", TOL_ALPHA_DEG, TOL_CL),
    ("0009-cm", TOL_ALPHA_DEG, TOL_CM),
    ("0009-drag", TOL_CL, TOL_CD),
    ("53-clmax", TOL_ALPHA_DEG, TOL_CL),
];

/// Page 202's charts, held by deflection (`p5` is +5°, `m5` is −5°): α against cl.
const BY_DEFLECTION: [&str; 2] = ["202-zero", "202-peak"];

/// Page 202's deflections, by key.
const DEFLECTIONS: [(&str, f64); 10] = [
    ("p0", 0.0),
    ("p5", 5.0),
    ("p10", 10.0),
    ("p15", 15.0),
    ("p20", 20.0),
    ("p30", 30.0),
    ("m5", -5.0),
    ("m10", -10.0),
    ("m15", -15.0),
    ("m20", -20.0),
];

/// The 0009's peak, by pass A's angle (pass B names it by the same number). Rule 5 identified
/// it; ruling 3 takes it out of both passes.
const PEAK_0009_A_DEG: f64 = 13.341003;

/// Ruling 2's window for α_L0(0): the 0° series' symbols at nominal test angles from −2° to 6°
/// inclusive, the nominal angle being the read α rounded to the nearest degree. Gate 4's slope
/// window for the 2412 and the 0009.
const ZERO_FIT_WINDOW_DEG: [f64; 2] = [-2.0, 6.0];

/// Glauert's τ for page 202's 0.20c flap, 0.5498…: the note's 0.550 in r(δ) = s(δ) / (0.550 δ)
/// ("The large-deflection factor, normalized"), computed by the profile's own function wherever
/// it appears, so every to-the-bit check has one definition (the lead, answer 7). The profile
/// makes `glauert_tau` `pub(crate)` for this.
fn tau_202() -> f64 {
    profile::glauert_tau(0.20)
}

/// The normalizers' deflections: N₊ over +5° and +10°; N₋ over −5° and −10°, and also −15° and
/// −20° where each one's raw factor is within 0.03 of −10°'s. τ(0.20) cancels in r / N.
const N_PLUS: [&str; 2] = ["p5", "p10"];
const N_MINUS: [&str; 2] = ["m5", "m10"];
const N_MINUS_IF_FLAT: [&str; 2] = ["m15", "m20"];
const FLAT_WITHIN: f64 = 0.03;

/// The flaps' range, 0° to the legacy's 30°: Figure 53's deflections the increment must have.
const INCREMENT_DEFLECTIONS_DEG: [i32; 6] = [0, 5, 10, 15, 20, 30];

/// A page 202 chart's deflections. `202-zero` has all of `DEFLECTIONS`. `202-peak` has the
/// flaps' range only, where Figure 53's cross-check has page 202's cl_max: both passes read it
/// there (m7-strip-step1.md, "Gate 4's run", the rerun). Its keys are built from
/// `INCREMENT_DEFLECTIONS_DEG`, so the two can't drift (the lead, 14 December). A deflection
/// `DEFLECTIONS` lacks panics, and so does a named series a pass's file lacks.
fn deflections_of(chart: &str) -> Vec<(&'static str, f64)> {
    match chart {
        "202-zero" => DEFLECTIONS.to_vec(),
        "202-peak" => INCREMENT_DEFLECTIONS_DEG
            .iter()
            .map(|&d| {
                *DEFLECTIONS
                    .iter()
                    .find(|(_, v)| *v == f64::from(d))
                    .unwrap_or_else(|| panic!("page 202 has no {d}° deflection"))
            })
            .collect(),
        other => panic!("{other} isn't a page 202 chart"),
    }
}

/// Rule 7, run the other way (ruling 1): page 202's cl_max against Figure 53's, a difference over
/// 0.1 reported for the lead.
const RULE_7: f64 = 0.1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Read {
    /// (a): the series' own symbol, singled out.
    Singled,
    /// (b): a coincident group's center.
    Group,
    /// The 2412's crossings at −4°: interpolated, out of the fits and gate 4.
    Interpolated,
    Unread,
}

impl Read {
    fn of(v: &Value) -> Read {
        match v["read"].as_str() {
            Some("a") => Read::Singled,
            Some("b") => Read::Group,
            Some("interpolated") => Read::Interpolated,
            Some("unread") => Read::Unread,
            other => panic!("a read the rules don't have: {other:?}"),
        }
    }

    fn counts(self) -> bool {
        matches!(self, Read::Singled | Read::Group)
    }
}

#[derive(Clone, Debug)]
struct Point {
    x: f64,
    y: Option<f64>,
    read: Read,
    label: Option<String>,
    /// Pass B's groups name pass A's angle.
    a_label: Option<f64>,
    note: Option<String>,
}

impl Point {
    fn of(v: &Value) -> Point {
        Point {
            x: v["x"].as_f64().expect("every point has an x"),
            y: v["y"].as_f64(),
            read: Read::of(v),
            label: v["label"].as_str().map(str::to_owned),
            a_label: v["a_label"].as_f64(),
            note: v["note"].as_str().map(str::to_owned),
        }
    }

    fn y(&self) -> f64 {
        self.y.expect("a read point has a y")
    }

    /// Past the stall: the files label these points `L24s` and `L9s`.
    fn past_the_stall(&self) -> bool {
        self.label.as_deref().is_some_and(|l| l.starts_with("L24s") || l.starts_with("L9s"))
    }
}

/// How a both-read point was read in the two passes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
enum Class {
    /// (a) in both passes.
    Singled,
    /// (b) in both. Pass B's were read on crops centered on pass A's columns (ruling 6).
    GroupsOnAsColumns,
    /// (a) in one pass and (b) in the other: coincident rule (c). The table holds A's value.
    Coincident,
}

fn class(a: &Point, b: &Point) -> Class {
    match (a.read, b.read) {
        (Read::Singled, Read::Singled) => Class::Singled,
        (Read::Group, Read::Group) => Class::GroupsOnAsColumns,
        _ => Class::Coincident,
    }
}

/// One point as the two passes hold it. `None` where a pass has no such point at all (pass A's
/// two 0° circles scored for rule 6).
#[derive(Clone, Debug)]
struct Pair {
    a: Option<Point>,
    b: Option<Point>,
}

impl Pair {
    fn both_read(&self) -> bool {
        matches!((&self.a, &self.b), (Some(a), Some(b)) if a.read.counts() && b.read.counts())
    }

    fn one_pass(&self) -> Option<(&'static str, &Point)> {
        let a = self.a.as_ref().filter(|p| p.read.counts());
        let b = self.b.as_ref().filter(|p| p.read.counts());
        match (a, b) {
            (Some(p), None) => Some(("A", p)),
            (None, Some(p)) => Some(("B", p)),
            _ => None,
        }
    }

    /// The pass's own values, for a both-read point.
    fn of(&self, pass: Pass) -> &Point {
        match pass {
            Pass::A => self.a.as_ref(),
            Pass::B => self.b.as_ref(),
        }
        .expect("a both-read point is in both passes")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pass {
    A,
    B,
}

struct Passes {
    a: Value,
    b: Value,
}

fn passes() -> Passes {
    let mut a: Value = serde_json::from_str(PASS_A).unwrap();
    let mut b: Value = serde_json::from_str(PASS_B).unwrap();
    assert_eq!(a["pass"], "A");
    assert_eq!(b["pass"], "B");
    // Each held read joins its pass's series at its deflection: the window's circles at 0° in
    // both passes, and pass A's triangle at +30°.
    let held: Value = serde_json::from_str(HELD).unwrap();
    for (pass, file) in [("A", &mut a), ("B", &mut b)] {
        for (series, points) in held[pass]["202-zero"].as_object().expect("the held reads") {
            let key = series.split('-').next().expect("a key");
            let target = file["charts"]["202-zero"][key].as_array_mut().expect("a held read's series");
            target.extend(points.as_array().expect("held points").iter().cloned());
        }
    }
    Passes { a, b }
}

/// Whether two points of a list chart are the same symbol. Labeled points match by label;
/// pass B's groups name pass A's angle to three places; the rest (the interpolated crossings
/// and the 0009's moment at 0°) are built identically in both files. Anything else fails.
fn same_point(a: &Point, b: &Point) -> bool {
    match (&a.label, &b.label, b.a_label) {
        (Some(la), Some(lb), _) => la == lb,
        (_, None, Some(named)) => (named - a.x).abs() < 5e-4,
        (None, None, None) => a.x == b.x && a.read == b.read,
        _ => false,
    }
}

/// A list chart's points, paired in file order, each pair checked to be one symbol.
fn list_pairs(p: &Passes, chart: &str) -> Vec<Pair> {
    let a = p.a["charts"][chart].as_array().unwrap_or_else(|| panic!("{chart} in pass A"));
    let b = p.b["charts"][chart].as_array().unwrap_or_else(|| panic!("{chart} in pass B"));
    assert_eq!(a.len(), b.len(), "{chart}: the passes hold the same points");
    a.iter()
        .zip(b)
        .map(|(a, b)| {
            let (a, b) = (Point::of(a), Point::of(b));
            assert!(same_point(&a, &b), "{chart}: {a:?} and {b:?} aren't one symbol");
            Pair { a: Some(a), b: Some(b) }
        })
        .collect()
}

/// The page 202 symbols only one pass holds, by chart, deflection, nominal test angle and the
/// pass that holds it: pass A's two 0° circles scored for rule 6. Pass B's +30° triangle at
/// −16.296° is in both now, pass A's score being a held read. Any other symbol must be in both.
const ONE_FILE_ONLY: [(&str, &str, i64, Pass); 2] =
    [("202-zero", "p0", -8, Pass::A), ("202-zero", "p0", -10, Pass::A)];

/// A page 202 chart's points at one deflection. Page 202's points carry no label, and not every
/// symbol sits near a whole degree with one per degree (gate 4's run, 13 December). So pairing
/// is by order, not by nominal angle:
/// - the symbols `ONE_FILE_ONLY` names are set aside, matched by nominal angle (each is within
///   0.02° of its whole degree). Each entry must match exactly one symbol, labeled in its file.
///   They pair with `None`;
/// - each pass's other symbols are sorted by angle, the passes must hold the same number, and
///   they pair in ascending angle. A symbol only one pass holds and `ONE_FILE_ONLY` doesn't name
///   fails as a count mismatch;
/// - a pair the digitizing test doesn't compare, not being read in both passes, must still be
///   one symbol, with no tolerance: each of its two symbols is the other's nearest in angle in
///   the other pass's series, set-aside symbols included (the lead, 13 December, 20:53 UTC).
///
/// A mispaired symbol the test compares fails its α and cl tolerances. Where every symbol is
/// within 0.45° of a distinct whole degree in both passes, this gives the pairs, in the order,
/// that pairing by nominal angle gave.
fn deflection_pairs(p: &Passes, chart: &str, key: &str) -> Vec<Pair> {
    let split = |v: &Value, pass: Pass| -> (Vec<Point>, Vec<Point>) {
        let points =
            v["charts"][chart][key].as_array().unwrap_or_else(|| panic!("{chart} {key} in {pass:?}"));
        let named = |q: &Point| {
            let n = q.x.round() as i64;
            ONE_FILE_ONLY.iter().any(|&(c, k, m, o)| (c, k, m, o) == (chart, key, n, pass))
        };
        let (aside, mut rest): (Vec<Point>, Vec<Point>) = points.iter().map(Point::of).partition(named);
        for &(c, k, m, o) in &ONE_FILE_ONLY {
            if (c, k, o) == (chart, key, pass) {
                let matched = aside.iter().filter(|q| q.x.round() as i64 == m).count();
                assert_eq!(
                    matched, 1,
                    "{chart} {key}: ONE_FILE_ONLY's pass {pass:?} symbol at {m}° matches {matched}"
                );
            }
        }
        for q in &aside {
            assert!(q.label.is_some(), "{chart} {key}: pass {pass:?}'s symbol at {}° isn't labeled", q.x);
        }
        rest.sort_by(|x, y| x.x.total_cmp(&y.x));
        (aside, rest)
    };
    let (aside_a, a) = split(&p.a, Pass::A);
    let (aside_b, b) = split(&p.b, Pass::B);
    assert_eq!(
        a.len(),
        b.len(),
        "{chart} {key}: pass A holds {} symbols and pass B {}, after setting aside ONE_FILE_ONLY's",
        a.len(),
        b.len()
    );
    let series_a: Vec<f64> = aside_a.iter().chain(&a).map(|q| q.x).collect();
    let series_b: Vec<f64> = aside_b.iter().chain(&b).map(|q| q.x).collect();
    let mut pairs: Vec<Pair> = a.into_iter().zip(b).map(|(a, b)| Pair { a: Some(a), b: Some(b) }).collect();
    // The digitizing test compares only pairs read in both passes. A shift in the order behind an
    // unread symbol would pair symbols it never compares, so each such pair must be mutual
    // nearest neighbors in angle: no other symbol of either series as near as, or nearer than,
    // its partner.
    let nearest = |x: f64, partner: f64, series: &[f64]| {
        let d = (x - partner).abs();
        series.iter().filter(|&&y| (x - y).abs() <= d).count() == 1
    };
    for q in pairs.iter().filter(|q| !q.both_read()) {
        let (a, b) = (q.a.as_ref().expect("paired").x, q.b.as_ref().expect("paired").x);
        assert!(
            nearest(a, b, &series_b) && nearest(b, a, &series_a),
            "{chart} {key}: pass A's symbol at {a}° and pass B's at {b}° pair in order, but aren't one symbol"
        );
    }
    pairs.extend(aside_a.into_iter().map(|q| Pair { a: Some(q), b: None }));
    pairs.extend(aside_b.into_iter().map(|q| Pair { a: None, b: Some(q) }));
    // In ascending angle, the set-aside symbols among the rest, as pairing by nominal angle had
    // them.
    let angle = |q: &Pair| q.a.as_ref().or(q.b.as_ref()).expect("a pair holds a symbol").x;
    pairs.sort_by(|x, y| angle(x).total_cmp(&angle(y)));
    pairs
}

/// Every chart's pairs, with the chart's name, the deflection's key where it has one, and the
/// tolerances.
fn every_pair(p: &Passes) -> Vec<(String, Pair, f64, f64)> {
    let mut out = Vec::new();
    for (chart, tx, ty) in LISTS {
        let pairs = if chart.ends_with("-lift") { lift_pairs(p, chart) } else { list_pairs(p, chart) };
        out.extend(pairs.into_iter().map(|q| (chart.to_owned(), q, tx, ty)));
    }
    for chart in BY_DEFLECTION {
        for (key, _) in deflections_of(chart) {
            out.extend(
                deflection_pairs(p, chart, key)
                    .into_iter()
                    .map(|q| (format!("{chart} {key}"), q, TOL_ALPHA_DEG, TOL_CL)),
            );
        }
    }
    out
}

#[test]
fn gate_4_digitizing_the_passes_agree_at_every_point_both_read() {
    let p = passes();
    let mut failures = Vec::new();
    let mut by_class: BTreeMap<Class, usize> = BTreeMap::new();
    let mut one_pass = Vec::new();
    // Each page 202 series' largest |Δα| and |Δcl| over its compared pairs, so the pairing's
    // quality shows, not only that it passed.
    let mut largest_202: Vec<(String, usize, f64, f64)> = Vec::new();
    for (chart, pair, tx, ty) in every_pair(&p) {
        if let Some((pass, q)) = pair.one_pass() {
            one_pass.push(format!("{chart}: {pass} only, ({}, {:?})", q.x, q.y));
            continue;
        }
        if !pair.both_read() {
            continue;
        }
        let (a, b) = (pair.of(Pass::A), pair.of(Pass::B));
        let c = class(a, b);
        *by_class.entry(c).or_default() += 1;
        let (dx, dy) = ((a.x - b.x).abs(), (a.y() - b.y()).abs());
        println!("{chart}: {c:?} A ({}, {}) B ({}, {}) dx {dx:.4} dy {dy:.5}", a.x, a.y(), b.x, b.y());
        if chart.starts_with("202-") {
            match largest_202.iter_mut().find(|e| e.0 == chart) {
                Some(e) => *e = (chart.clone(), e.1 + 1, e.2.max(dx), e.3.max(dy)),
                None => largest_202.push((chart.clone(), 1, dx, dy)),
            }
        }
        if dx > tx || dy > ty {
            failures.push(format!("{chart}: {c:?} A ({}, {}) B ({}, {})", a.x, a.y(), b.x, b.y()));
        }
    }
    println!("both-read points by class: {by_class:?}");
    println!("page 202, the largest differences per series over its compared pairs:");
    for (series, n, dx, dy) in &largest_202 {
        println!("  {series}: {n} pairs, largest |Δα| {dx:.4}°, largest |Δcl| {dy:.5}");
    }
    println!("read in one pass only, out of everything in both (ruling 1):");
    for line in &one_pass {
        println!("  {line}");
    }
    assert!(failures.is_empty(), "outside gate 4's tolerances: {failures:#?}");
}

/// A lift chart's pairs under the rules: past the stall only points read as (a) in both passes
/// count, and on the 0009 the peak is out (ruling 3). What they take out is printed.
fn lift_pairs(p: &Passes, chart: &str) -> Vec<Pair> {
    let pairs = list_pairs(p, chart);
    if chart == "0009-lift" {
        let peak = pairs.iter().filter(|q| is_0009_peak(q)).count();
        assert_eq!(peak, 1, "the 0009's peak, in both passes");
    }
    pairs
        .into_iter()
        .filter(|q| {
            let why = if chart == "0009-lift" && is_0009_peak(q) {
                Some("the 0009's peak, not a (b) read in either pass (ruling 3)")
            } else if q.a.as_ref().is_some_and(Point::past_the_stall)
                && q.both_read()
                && class(q.of(Pass::A), q.of(Pass::B)) != Class::Singled
            {
                Some("past the stall, not (a) in both passes")
            } else {
                None
            };
            if let Some(why) = why {
                println!(
                    "{chart}: out, {why}: {:?} / {:?}",
                    q.a.as_ref().map(|a| (a.x, a.y)),
                    q.b.as_ref().map(|b| (b.x, b.y))
                );
            }
            why.is_none()
        })
        .collect()
}

/// A test angle's nominal value: the read α rounded to the nearest degree. The windows in gate
/// 4 and ruling 2 are windows of test angles, so they're taken over nominal angles (the lead,
/// answer 2): a symbol at −2.03° is in "from −2°". A symbol in a window more than 0.3° from its
/// nominal angle is printed.
fn nominal_in(what: &str, x: f64, from: f64, to: f64) -> bool {
    let inside = (from..=to).contains(&x.round());
    if inside && (x - x.round()).abs() > 0.3 {
        println!("{what}, window {from}° to {to}°: a symbol at {x}°, more than 0.3° from {}°", x.round());
    }
    inside
}

/// The least-squares slope of y on x, x in degrees, per radian.
fn slope_per_rad(points: &[(f64, f64)]) -> f64 {
    assert!(points.len() >= 2, "a slope needs two points");
    let n = points.len() as f64;
    let mx = points.iter().map(|q| q.0 * DEG).sum::<f64>() / n;
    let my = points.iter().map(|q| q.1).sum::<f64>() / n;
    let sxy: f64 = points.iter().map(|q| (q.0 * DEG - mx) * (q.1 - my)).sum();
    let sxx: f64 = points.iter().map(|q| (q.0 * DEG - mx) * (q.0 * DEG - mx)).sum();
    sxy / sxx
}

fn is_0009_peak(q: &Pair) -> bool {
    let (Some(a), Some(b)) = (&q.a, &q.b) else { return false };
    (a.x - PEAK_0009_A_DEG).abs() < 5e-7 && b.a_label.is_some_and(|l| (l - PEAK_0009_A_DEG).abs() < 5e-4)
}

/// A chart's both-read points with one pass's values, in file order.
fn both_read(pairs: &[Pair], pass: Pass) -> Vec<Point> {
    pairs.iter().filter(|q| q.both_read()).map(|q| q.of(pass).clone()).collect()
}

/// A chart's points read as (a) in both passes, with one pass's values. cl_max and every point
/// past the stall come only from these ("Coincident symbols"); on the 0009, rule 5 and ruling 3
/// allow (b) groups up to the peak.
fn singled_in_both(pairs: &[Pair], pass: Pass) -> Vec<Point> {
    pairs
        .iter()
        .filter(|q| q.both_read() && class(q.of(Pass::A), q.of(Pass::B)) == Class::Singled)
        .map(|q| q.of(pass).clone())
        .collect()
}

/// Rule 6 over both-read symbols: the zero-lift angle between the highest read below cl = 0
/// and the lowest read at or above it. `None` with no read on one side.
fn rule_6(points: &[Point]) -> Option<f64> {
    let lo = points.iter().filter(|q| q.y() < 0.0).max_by(|p, q| p.y().total_cmp(&q.y()))?;
    let hi = points.iter().filter(|q| q.y() >= 0.0).min_by(|p, q| p.y().total_cmp(&q.y()))?;
    Some(lo.x - lo.y() * (hi.x - lo.x) / (hi.y() - lo.y()))
}

/// Ruling 2: α_L0(0) as the zero-cl intercept of an ordinary least-squares line of cl on α
/// through the 0° series' both-read symbols in the window. `None` with fewer than two.
fn zero_fit(points: &[Point]) -> Option<f64> {
    let window: Vec<_> = points
        .iter()
        .filter(|q| nominal_in("202 0°", q.x, ZERO_FIT_WINDOW_DEG[0], ZERO_FIT_WINDOW_DEG[1]))
        .collect();
    if window.len() < 2 {
        return None;
    }
    let n = window.len() as f64;
    let mx = window.iter().map(|q| q.x).sum::<f64>() / n;
    let my = window.iter().map(|q| q.y()).sum::<f64>() / n;
    let sxy: f64 = window.iter().map(|q| (q.x - mx) * (q.y() - my)).sum();
    let sxx: f64 = window.iter().map(|q| (q.x - mx) * (q.x - mx)).sum();
    let slope = sxy / sxx;
    Some(mx - my / slope)
}

/// One pass's values derived under the rulings.
#[derive(Debug, Default)]
struct Derived {
    alpha_l0_2412_deg: Option<f64>,
    cl_max_2412: Option<f64>,
    cl_max_0009: Option<f64>,
    cd_min_2412: Option<f64>,
    cd_min_0009: Option<f64>,
    /// Page 202's zero-lift angle by deflection: ruling 2's fit at 0°, rule 6 elsewhere.
    alpha_l0_202_deg: BTreeMap<&'static str, Option<f64>>,
    /// Page 202's cl_max by deflection: the highest symbol read as (a) in both passes. The
    /// cross-check (ruling 1): reported, not used.
    cl_max_202: BTreeMap<&'static str, Option<f64>>,
    /// Page 202's large-deflection factors. `None` if α_L0(0) or a normalizing deflection's
    /// zero-lift angle is unread.
    factors: Option<Factors>,
    /// Figure 53's cl_max by nominal deflection, in degrees (ruling 1).
    cl_max_53: BTreeMap<i32, f64>,
    /// Figure 53's cl_max(δ) − cl_max(0), by nominal deflection. Empty if 0° is unread.
    increment_53: BTreeMap<i32, f64>,
}

/// Page 202's large-deflection factors in one pass ("The large-deflection factor, normalized").
#[derive(Debug)]
struct Factors {
    /// r(δ) = s(δ) / (0.550 δ), at each deflection whose zero-lift angle is read.
    raw: BTreeMap<&'static str, f64>,
    n_plus: f64,
    n_minus: f64,
    /// N₋'s deflections: −5° and −10°, and whichever of −15° and −20° is flat.
    minus_used: Vec<&'static str>,
    /// min(1, r(δ) / N) with N of δ's sign.
    entries: BTreeMap<&'static str, f64>,
}

/// Page 202's deflection, in degrees, by key.
fn deflection(key: &str) -> f64 {
    DEFLECTIONS.iter().find(|(k, _)| *k == key).unwrap_or_else(|| panic!("a deflection {key}")).1
}

fn factors(alpha_l0: &BTreeMap<&'static str, Option<f64>>) -> Option<Factors> {
    let zero = alpha_l0["p0"]?;
    // s(δ) = α_L0(0) − α_L0(δ), in degrees.
    let shift: BTreeMap<&'static str, f64> = DEFLECTIONS
        .iter()
        .filter(|(_, delta)| *delta != 0.0)
        .filter_map(|&(key, _)| alpha_l0[key].map(|a| (key, zero - a)))
        .collect();
    let raw: BTreeMap<&'static str, f64> =
        shift.iter().map(|(&k, &s)| (k, s / (tau_202() * deflection(k)))).collect();
    for k in N_PLUS.iter().chain(&N_MINUS) {
        raw.get(k)?;
    }
    let r_m10 = raw["m10"];
    let minus_used: Vec<&'static str> = N_MINUS
        .into_iter()
        .chain(
            N_MINUS_IF_FLAT
                .into_iter()
                .filter(|k| raw.get(k).is_some_and(|r| (r - r_m10).abs() <= FLAT_WITHIN)),
        )
        .collect();
    // The least-squares slope through the origin of s against x = 0.550 δ: Σ s x / Σ x².
    let normalizer = |keys: &[&'static str]| -> f64 {
        let (sx, xx) = keys.iter().fold((0.0, 0.0), |(sx, xx), k| {
            let x = tau_202() * deflection(k);
            (sx + shift[k] * x, xx + x * x)
        });
        sx / xx
    };
    let (n_plus, n_minus) = (normalizer(&N_PLUS), normalizer(&minus_used));
    let entries = raw
        .iter()
        .map(|(&k, &r)| (k, (r / if deflection(k) > 0.0 { n_plus } else { n_minus }).min(1.0)))
        .collect();
    Some(Factors { raw, n_plus, n_minus, minus_used, entries })
}

/// A Figure 53 point's nominal deflection, from its label (`d-20` is −20°).
fn nominal_deflection(q: &Point) -> i32 {
    let label = q.label.as_deref().expect("Figure 53's points are labeled");
    let delta: i32 = label.strip_prefix('d').and_then(|d| d.parse().ok()).expect("a label d<degrees>");
    assert!((q.x - f64::from(delta)).abs() < 0.5, "Figure 53 {label} read at {}°", q.x);
    delta
}

fn highest(points: &[Point]) -> Option<f64> {
    points.iter().map(Point::y).max_by(f64::total_cmp)
}

fn least(points: &[Point]) -> Option<f64> {
    points.iter().map(Point::y).min_by(f64::total_cmp)
}

fn derived(p: &Passes, pass: Pass) -> Derived {
    let mut d = Derived::default();

    // The 2412: the zero-lift angle between both-read lift points; cl_max from points read as
    // (a) in both passes (cl_max and past the stall come only from (a)).
    let lift = lift_pairs(p, "2412-lift");
    d.alpha_l0_2412_deg = rule_6(&both_read(&lift, pass));
    d.cl_max_2412 = highest(&singled_in_both(&lift, pass));

    // The 0009 (ruling 3): cl_max is the highest both-read point below the peak, which is
    // reported beside it with its centers and spreads (the group's note).
    let pairs = list_pairs(p, "0009-lift");
    let peak = pairs.iter().find(|q| is_0009_peak(q)).expect("the 0009's peak");
    for which in [Pass::A, Pass::B] {
        let top = both_read(&pairs, which)
            .into_iter()
            .filter(|q| q.read == Read::Group)
            .map(|q| q.y())
            .fold(f64::NEG_INFINITY, f64::max);
        assert_eq!(top, peak.of(which).y(), "the peak is pass {which:?}'s highest (b) read");
    }
    let peak_alpha = peak.of(pass).x;
    let below: Vec<_> =
        both_read(&lift_pairs(p, "0009-lift"), pass).into_iter().filter(|q| q.x < peak_alpha).collect();
    d.cl_max_0009 = highest(&below);
    println!(
        "the 0009's peak in pass {pass:?}, reported beside cl_max, not read: ({}, {}), {:?}",
        peak.of(pass).x,
        peak.of(pass).y(),
        peak.of(pass).note
    );

    // The flat plate's cd_min: the least both-read cd on each drag polar.
    d.cd_min_2412 = least(&both_read(&list_pairs(p, "2412-drag"), pass));
    d.cd_min_0009 = least(&both_read(&list_pairs(p, "0009-drag"), pass));

    // Page 202: the zero-lift angles and the factors; its cl_max is the cross-check.
    for (key, delta) in deflections_of("202-zero") {
        let zero = both_read(&deflection_pairs(p, "202-zero", key), pass);
        let angle = if delta == 0.0 { zero_fit(&zero) } else { rule_6(&zero) };
        d.alpha_l0_202_deg.insert(key, angle);
    }
    for (key, _) in deflections_of("202-peak") {
        d.cl_max_202.insert(key, highest(&singled_in_both(&deflection_pairs(p, "202-peak", key), pass)));
    }
    d.factors = factors(&d.alpha_l0_202_deg);

    // Figure 53: cl_max by deflection, and the increment over 0° (ruling 1).
    for q in singled_in_both(&list_pairs(p, "53-clmax"), pass) {
        assert!(d.cl_max_53.insert(nominal_deflection(&q), q.y()).is_none(), "one point per deflection");
    }
    if let Some(&zero) = d.cl_max_53.get(&0) {
        d.increment_53 = d.cl_max_53.iter().map(|(&k, &v)| (k, v - zero)).collect();
    }
    d
}

/// Ruling 1's cross-check in one pass: page 202's cl_max at each deflection beside Figure 53's,
/// rule 7 run the other way. Reported, not gated.
fn cross_check_202(pass: Pass, d: &Derived) {
    for (key, delta) in deflections_of("202-peak") {
        // Page 202's deflections are whole degrees.
        let figure = d.cl_max_53.get(&(delta as i32)).copied();
        match (d.cl_max_202[key], figure) {
            (Some(c), Some(f)) => println!(
                "202 {key} cl_max, pass {pass:?} (not gated): {c} against Figure 53's {f}, difference {:+.4}{}",
                c - f,
                if (c - f).abs() > RULE_7 { ", over rule 7's 0.1: for the lead" } else { "" }
            ),
            (c, f) => {
                println!("202 {key} cl_max, pass {pass:?} (not gated): {c:?} against Figure 53's {f:?}")
            }
        }
    }
}

/// Where a page 202 peak series' highest symbol, read in either pass, is read in one pass only
/// (ruling 1's cross-check). Reported, not gated.
fn one_pass_peaks(p: &Passes) {
    let top = |q: &Pair| -> f64 {
        [&q.a, &q.b]
            .into_iter()
            .filter_map(|x| x.as_ref().filter(|x| x.read.counts()).map(Point::y))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    for (key, _) in deflections_of("202-peak") {
        let pairs = deflection_pairs(p, "202-peak", key);
        let highest = pairs.iter().max_by(|x, y| top(x).total_cmp(&top(y)));
        if let Some((pass, q)) = highest.and_then(Pair::one_pass) {
            println!(
                "202 {key} peak: the series' highest symbol is read in {pass} only, ({}, {:?})",
                q.x, q.y
            );
        }
    }
}

fn agree(what: &str, a: Option<f64>, b: Option<f64>, tol: f64, failures: &mut Vec<String>) {
    match (a, b) {
        (Some(a), Some(b)) => {
            println!("{what}: A {a} B {b} difference {:.5}", (a - b).abs());
            if (a - b).abs() > tol {
                failures.push(format!("{what}: A {a} B {b}"));
            }
        }
        // Both-read sets are the same symbols in both passes, so a value is unread in both or
        // in neither.
        (None, None) => println!("{what}: unread in both passes"),
        _ => failures.push(format!("{what}: A {a:?} B {b:?}, read in one pass only")),
    }
}

/// Page 202's zero-lift angles the rules leave unread: +20° (the fill rule), and 0°, where no
/// symbol in ruling 2(c)'s window is read in both passes (the held reads). Fixed from the held
/// reads, before the gate runs.
const EXPECTED_UNREAD_ZERO_LIFT: [&str; 2] = ["p0", "p20"];

#[test]
fn gate_4_digitizing_the_passes_agree_on_every_derived_value() {
    let p = passes();
    let (a, b) = (derived(&p, Pass::A), derived(&p, Pass::B));
    let mut failures = Vec::new();
    agree("2412 α_L0", a.alpha_l0_2412_deg, b.alpha_l0_2412_deg, TOL_ALPHA_DEG, &mut failures);
    agree("2412 cl_max", a.cl_max_2412, b.cl_max_2412, TOL_CL, &mut failures);
    agree("0009 cl_max", a.cl_max_0009, b.cl_max_0009, TOL_CL, &mut failures);
    agree("2412 cd_min", a.cd_min_2412, b.cd_min_2412, TOL_CD, &mut failures);
    agree("0009 cd_min", a.cd_min_0009, b.cd_min_0009, TOL_CD, &mut failures);
    // The polars need these; a value unread in both passes must not pass silently.
    for (what, v) in [
        ("2412 α_L0", a.alpha_l0_2412_deg),
        ("2412 cl_max", a.cl_max_2412),
        ("0009 cl_max", a.cl_max_0009),
        ("2412 cd_min", a.cd_min_2412),
        ("0009 cd_min", a.cd_min_0009),
    ] {
        if v.is_none() {
            failures.push(format!("{what}: unread"));
        }
    }
    for (key, _) in DEFLECTIONS {
        if !EXPECTED_UNREAD_ZERO_LIFT.contains(&key) && a.alpha_l0_202_deg[key].is_none() {
            failures.push(format!("202 {key} α_L0: unread"));
        }
        let what = format!("202 {key} α_L0");
        agree(&what, a.alpha_l0_202_deg[key], b.alpha_l0_202_deg[key], TOL_ALPHA_DEG, &mut failures);
    }
    // The cl_max increment: Figure 53's, both terms from each pass (ruling 1), at the labels'
    // nominal deflections (answer 6).
    for delta in INCREMENT_DEFLECTIONS_DEG {
        if !a.increment_53.contains_key(&delta) {
            failures.push(format!("Figure 53's increment at {delta}°: unread"));
        }
    }
    // Its terms are Figure 53's points, read values gated at 0.02 each (here, by nominal
    // deflection, and in the digitizing test). The increment's two-pass difference is reported,
    // not gated: a derived value with no tolerance in gate 4's text (the lead, on 423e709).
    let deflections: std::collections::BTreeSet<i32> =
        a.cl_max_53.keys().chain(b.cl_max_53.keys()).copied().collect();
    for k in deflections {
        let (ca, cb) = (a.cl_max_53.get(&k).copied(), b.cl_max_53.get(&k).copied());
        agree(&format!("Figure 53 cl_max at {k}°"), ca, cb, TOL_CL, &mut failures);
        let (ia, ib) = (a.increment_53.get(&k), b.increment_53.get(&k));
        println!("Figure 53 increment at {k}° (not gated): A {ia:?} B {ib:?}");
    }
    // Page 202's cl_max: the cross-check, reported, not used (ruling 1).
    cross_check_202(Pass::A, &a);
    cross_check_202(Pass::B, &b);
    one_pass_peaks(&p);
    // Page 202's factors: reported, not gated, since gate 4 gives them no tolerance (question 5).
    // Under option (d) no table holds them.
    for (pass, f) in [(Pass::A, &a.factors), (Pass::B, &b.factors)] {
        match f {
            Some(f) => println!(
                "202 factors, pass {pass:?} (not gated): r {:?}, N₊ {} over {N_PLUS:?}, N₋ {} over {:?}, entries {:?}",
                f.raw, f.n_plus, f.n_minus, f.minus_used, f.entries
            ),
            None => println!("202 factors, pass {pass:?}: unread"),
        }
    }
    match (&a.factors, &b.factors) {
        (Some(fa), Some(fb)) if fa.minus_used != fb.minus_used => println!(
            "N₋'s deflections differ (not gated): A {:?}, B {:?}; the table holds A's (ruling 2)",
            fa.minus_used, fb.minus_used
        ),
        // Under option (d) no table holds page 202's factors, so pass A's being unread is
        // reported, not a failure (the lead, 13 December, 19:22 UTC).
        (None, _) => println!("202 factors: unread in pass A (not gated under option (d))"),
        _ => {}
    }
    // Ruling 2's non-gate item: B's rule 6 bracket at 0° against B's fit.
    let zero_b = both_read(&deflection_pairs(&p, "202-zero", "p0"), Pass::B);
    let all_b: Vec<_> = deflection_pairs(&p, "202-zero", "p0")
        .into_iter()
        .filter_map(|q| q.b.filter(|b| b.read.counts()))
        .collect();
    println!(
        "202 0° (not gated): B's rule 6 bracket over B's own reads {:?}, B's fit {:?}",
        rule_6(&all_b),
        zero_fit(&zero_b)
    );
    assert!(failures.is_empty(), "outside gate 4's tolerances: {failures:#?}");
}

// ---- The profile's check values, from the frozen table (pass A, both-read points). ----

fn polar<'a>(d: &'a StripAerodynamicsDefinition, id: &str) -> &'a SectionPolarDefinition {
    d.polars.iter().find(|p| p.id == id).unwrap_or_else(|| panic!("the profile's {id}"))
}

/// The table's value at `alpha`, linearly interpolated, as the evaluator does.
fn at(alpha: &[f64], values: &[f64], at: f64) -> f64 {
    let i = alpha.partition_point(|&a| a <= at).clamp(1, alpha.len() - 1);
    let t = (at - alpha[i - 1]) / (alpha[i] - alpha[i - 1]);
    values[i - 1] + t * (values[i] - values[i - 1])
}

/// The table's zero-lift angle, in degrees: its cl's sign change nearest 0°, interpolated.
fn table_zero_lift_deg(p: &SectionPolarDefinition) -> f64 {
    let crossings: Vec<f64> = (1..p.alpha_rad.len())
        .filter(|&i| p.cl[i - 1] < 0.0 && p.cl[i] >= 0.0)
        .map(|i| {
            let (a0, a1, c0, c1) = (p.alpha_rad[i - 1], p.alpha_rad[i], p.cl[i - 1], p.cl[i]);
            (a0 - c0 * (a1 - a0) / (c1 - c0)) / DEG
        })
        .collect();
    *crossings.iter().min_by(|a, b| a.abs().total_cmp(&b.abs())).expect("a zero-lift angle")
}

// The check values. The zero-lift angle is interpolated from the table, as gate 4 says. The
// slope and the cm checks are the linear-range fits, made from the points as read
// (m7-strip-step1.md, "Coincident symbols"): pass A's both-read points, which the table holds.
// cl_max is the rulings' (ruling 1, and ruling 3 on the 0009). Gate 4's windows ("from −2° to
// 6°", "from −4° to 8°", "from −8° to 8°", "|α| ≤ 8°") are taken over nominal test angles (the
// lead, answer 2, settled after the reads).
#[test]
fn gate_4_the_2412s_check_values() {
    let (d, _) = profile::strip_profile();
    let passes = passes();
    let zero = table_zero_lift_deg(polar(&d, "naca-2412"));
    assert!((zero - -2.08).abs() <= 0.5, "2412 α_L0 {zero}°");
    let cm: Vec<f64> = both_read(&list_pairs(&passes, "2412-cm"), Pass::A)
        .iter()
        .filter(|q| nominal_in("2412 cm", q.x, -4.0, 8.0))
        .map(Point::y)
        .collect();
    let mean = cm.iter().sum::<f64>() / cm.len() as f64;
    assert!((mean - -0.053).abs() <= 0.015, "2412 cm mean {mean} over {} points", cm.len());
    let lift: Vec<(f64, f64)> = both_read(&lift_pairs(&passes, "2412-lift"), Pass::A)
        .iter()
        .filter(|q| nominal_in("2412 lift", q.x, -2.0, 6.0))
        .map(|q| (q.x, q.y()))
        .collect();
    let slope = slope_per_rad(&lift);
    assert!((5.5..=6.6).contains(&slope), "2412 slope {slope} per radian over {} points", lift.len());
    let cl_max = derived(&passes, Pass::A).cl_max_2412.expect("the 2412's cl_max");
    assert!((1.5..=1.75).contains(&cl_max), "2412 cl_max {cl_max}");
}

#[test]
fn gate_4_the_0009s_check_values() {
    let (d, _) = profile::strip_profile();
    let p = polar(&d, "naca-0009");
    let passes = passes();
    let zero = table_zero_lift_deg(p);
    assert!(zero.abs() <= 0.25, "0009 α_L0 {zero}°");
    for q in both_read(&list_pairs(&passes, "0009-cm"), Pass::A) {
        if nominal_in("0009 cm", q.x, -8.0, 8.0) {
            assert!(q.y().abs() <= 0.01, "0009 |cm| {} at {}°", q.y(), q.x);
        }
    }
    // The slope over the mirrored table's points: pass A's positive both-read points and their
    // mirror images, in the window. The chart's own negative points are the check below.
    let positive: Vec<(f64, f64)> = both_read(&lift_pairs(&passes, "0009-lift"), Pass::A)
        .iter()
        .filter(|q| q.x > 0.0)
        .map(|q| (q.x, q.y()))
        .collect();
    let lift: Vec<(f64, f64)> = positive
        .iter()
        .flat_map(|&(x, y)| [(x, y), (-x, -y)])
        .filter(|q| nominal_in("0009 lift, mirrored", q.0, -2.0, 6.0))
        .collect();
    let slope = slope_per_rad(&lift);
    assert!((5.5..=6.6).contains(&slope), "0009 slope {slope} per radian over {} points", lift.len());
    let cl_max = derived(&passes, Pass::A).cl_max_0009.expect("the 0009's cl_max");
    assert!((1.2..=1.4).contains(&cl_max), "0009 cl_max {cl_max}");
    // The chart's own negative points, within |α| ≤ 8°, against the mirrored table.
    for (chart, tol, values) in [("0009-lift", TOL_CL, &p.cl), ("0009-cm", TOL_CM, &p.cm_quarter_chord)] {
        for q in both_read(&list_pairs(&passes, chart), Pass::A) {
            if q.x < 0.0 && nominal_in(chart, q.x, -8.0, 0.0) {
                let table = at(&p.alpha_rad, values, q.x * DEG);
                assert!((table - q.y()).abs() <= tol, "{chart} at {}°: read {} table {table}", q.x, q.y());
            }
        }
    }
}

// ---- The table, merged from the charts (the lead, answer 1). ----

/// A value at `x` from points sorted by x: linear between the nearest points on either side, or
/// the point's own value at a point. With none on one side, the nearest point's value, held, and
/// `false`.
fn merged(points: &[(f64, f64)], x: f64) -> (f64, bool) {
    let i = points.partition_point(|q| q.0 < x);
    if let Some(q) = points.get(i).filter(|q| q.0 == x) {
        return (q.1, true);
    }
    match (i.checked_sub(1).map(|j| points[j]), points.get(i)) {
        (Some(lo), Some(&hi)) => (lo.1 + (x - lo.0) * (hi.1 - lo.1) / (hi.0 - lo.0), true),
        (Some(q), None) | (None, Some(&q)) => (q.1, false),
        (None, None) => panic!("no points to merge from"),
    }
}

/// The polars' charts: the lift charts the nodes come from, the moment and drag charts, and
/// whether the polar mirrors its positive side.
fn charts(id: &str) -> (&'static [&'static str], &'static str, &'static str, bool) {
    match id {
        "naca-2412" => (&["2412-lift", "2412-lift-5.7M-negative"], "2412-cm", "2412-drag", false),
        "naca-0009" => (&["0009-lift"], "0009-cm", "0009-drag", true),
        _ => panic!("a polar {id}"),
    }
}

/// The table's α nodes in the measured range: the lift charts' both-read symbols, pass A's (α,
/// cl), sorted. A mirrored polar takes its positive side and the mirror images (cl odd).
fn lift_nodes(passes: &Passes, id: &str) -> Vec<(f64, f64)> {
    let (lift, _, _, mirrored) = charts(id);
    let mut nodes: Vec<(f64, f64)> = lift
        .iter()
        .flat_map(|chart| both_read(&lift_pairs(passes, chart), Pass::A))
        .filter(|q| !mirrored || q.x > 0.0)
        .map(|q| (q.x, q.y()))
        .collect();
    if mirrored {
        let images: Vec<_> = nodes.iter().map(|&(x, y)| (-x, -y)).collect();
        nodes.extend(images);
    }
    nodes.sort_by(|p, q| p.0.total_cmp(&q.0));
    nodes
}

/// The angles of a polar's cl_min and cl_max, pass A's, in degrees. The 2412's cl_max is its
/// highest 3.1M lift point read as (a) in both passes, and its cl_min the lowest point of its
/// negative branch read so, from both lift charts (the lead, question 8(a)). The 0009's cl_max
/// is ruling 3's, the highest both-read point below the peak, and its cl_min is the mirror.
fn cl_extremes_deg(passes: &Passes, id: &str) -> (f64, f64) {
    match id {
        "naca-2412" => {
            let (lift, _, _, _) = charts(id);
            let singled = |chart: &str| singled_in_both(&lift_pairs(passes, chart), Pass::A).into_iter();
            let highest = singled("2412-lift").max_by(|p, q| p.y().total_cmp(&q.y()));
            let lowest = lift
                .iter()
                .flat_map(|&chart| singled(chart))
                .filter(|q| q.x < 0.0)
                .min_by(|p, q| p.y().total_cmp(&q.y()));
            (lowest.expect("the 2412's cl_min").x, highest.expect("the 2412's cl_max").x)
        }
        "naca-0009" => {
            let below = lift_nodes(passes, id).into_iter().filter(|q| q.0 > 0.0 && q.0 < PEAK_0009_A_DEG);
            let top = below.max_by(|p, q| p.1.total_cmp(&q.1)).expect("the 0009's cl_max").0;
            (-top, top)
        }
        _ => panic!("a polar {id}"),
    }
}

/// The angles past which a polar's points are past the stall, (negative, positive): the 2412's
/// cl_min and cl_max angles, and the 0009's peak and its mirror (rule 5: (b) groups count up to
/// the peak). The lead's reading, on b19b54b.
fn stall_deg(passes: &Passes, id: &str) -> (f64, f64) {
    match id {
        "naca-2412" => cl_extremes_deg(passes, id),
        "naca-0009" => (-PEAK_0009_A_DEG, PEAK_0009_A_DEG),
        _ => panic!("a polar {id}"),
    }
}

/// The moment symbols the table's cm comes from: the chart's both-read symbols, pass A's (α,
/// cm), past the stall on either side only those read as (a) in both passes. A mirrored polar
/// takes its positive side and the mirror images (cm odd): the images are the table's data, so
/// cm(0) is 0 (the lead, question 8(b)).
fn moments(passes: &Passes, id: &str) -> Vec<(f64, f64)> {
    let (_, chart, _, mirrored) = charts(id);
    let (negative, positive) = stall_deg(passes, id);
    let past_stall = |x: f64| x > positive || x < negative;
    let pairs = list_pairs(passes, chart);
    let past: Vec<_> = singled_in_both(&pairs, Pass::A).into_iter().filter(|q| past_stall(q.x)).collect();
    let mut points: Vec<(f64, f64)> = both_read(&pairs, Pass::A)
        .into_iter()
        .filter(|q| !past_stall(q.x))
        .chain(past)
        .filter(|q| !mirrored || q.x > 0.0)
        .map(|q| (q.x, q.y()))
        .collect();
    if mirrored {
        let images: Vec<_> = points.iter().map(|&(x, y)| (-x, -y)).collect();
        points.extend(images);
    }
    points.sort_by(|p, q| p.0.total_cmp(&q.0));
    points
}

/// The drag polar the table's cd comes from: its both-read symbols, pass A's (cl, cd), sorted by
/// cl. A mirrored polar adds the mirror images (cd even), as for cm.
fn drag_polar(passes: &Passes, id: &str) -> Vec<(f64, f64)> {
    let (_, _, chart, mirrored) = charts(id);
    let mut points: Vec<(f64, f64)> =
        both_read(&list_pairs(passes, chart), Pass::A).into_iter().map(|q| (q.x, q.y())).collect();
    if mirrored {
        let images: Vec<_> = points.iter().filter(|q| q.0 > 0.0).map(|&(x, y)| (-x, y)).collect();
        points.extend(images);
    }
    points.sort_by(|p, q| p.0.total_cmp(&q.0));
    points
}

/// The table's cm at α (degrees) under the merge rule. A held value is Estimated in the
/// provenance.
fn merged_cm(passes: &Passes, id: &str, alpha_deg: f64) -> (f64, bool) {
    merged(&moments(passes, id), alpha_deg)
}

/// How the table's cd at a node comes about (the lead, answer 1 and question 8(a)).
#[derive(Debug, PartialEq)]
enum CdFrom {
    /// Interpolated in cl along the pre-stall branch of the both-read polar.
    Polar,
    /// Pre-stall, past the polar's end: the end's cd, held. Estimated.
    Held,
    /// Past cl_max's angle (or cl_min's): Viterna-Corrigan's drag anchored there, with the cd
    /// the anchor node has. Estimated.
    Viterna,
}

/// The table's cd at a node (α in degrees, its cl) under the rule: within cl_min's and cl_max's
/// angles, interpolated in cl along the polar or held at the end it's past; beyond either angle,
/// Viterna-Corrigan's drag anchored at that angle with the anchor node's cd under the same rule.
/// So holding never runs past the stall.
fn merged_cd(
    polar_cd: &[(f64, f64)],
    nodes: &[(f64, f64)],
    extremes: (f64, f64),
    x: f64,
    cl: f64,
) -> (f64, CdFrom) {
    const CD_MAX: f64 = 2.01;
    // Past either end of the polar, the end's value: the cd at its highest or its lowest
    // both-read cl, on the pre-stall branch (the lead, on 9ca83c5). Neither side depends on
    // where the polar's largest cd sits.
    let pre_stall = |cl: f64| match merged(polar_cd, cl) {
        (cd, true) => (cd, CdFrom::Polar),
        (cd, false) => (cd, CdFrom::Held),
    };
    let anchor = if x > extremes.1 {
        extremes.1
    } else if x < extremes.0 {
        extremes.0
    } else {
        return pre_stall(cl);
    };
    let anchor_cl = nodes.iter().find(|q| q.0 == anchor).expect("a node at the anchor").1;
    let (anchor_cd, _) = pre_stall(anchor_cl);
    let (_, cd) = viterna(x * DEG, anchor * DEG, anchor_cl, anchor_cd, CD_MAX);
    (cd, CdFrom::Viterna)
}

// "The table holds pass A", node by node (the lead, answer 1, and question 8): from one α_s to
// the other, the table's nodes are the lift charts' both-read symbols with pass A's α and cl,
// and cm and cd at each follow the merge rule. Every held or Viterna value is printed; they're
// Estimated, and the polar's provenance entry names each.
#[test]
fn gate_4_the_table_holds_pass_a() {
    let (d, _) = profile::strip_profile();
    let passes = passes();
    for id in ["naca-2412", "naca-0009"] {
        let p = polar(&d, id);
        let nodes = lift_nodes(&passes, id);
        let (_, _, _, mirrored) = charts(id);
        let (lo, hi) = (nodes.first().expect("nodes").0 * DEG, nodes.last().expect("nodes").0 * DEG);
        let inside: Vec<usize> =
            (0..p.alpha_rad.len()).filter(|&i| (lo..=hi).contains(&p.alpha_rad[i])).collect();
        assert_eq!(inside.len(), nodes.len(), "{id}: the table's nodes from α_s to α_s are the lift reads");
        let polar_cd = drag_polar(&passes, id);
        let extremes = cl_extremes_deg(&passes, id);
        println!("{id}: cl_min at {}°, cl_max at {}° (pass A)", extremes.0, extremes.1);
        for (&i, &(x, cl)) in inside.iter().zip(&nodes) {
            assert_eq!(p.alpha_rad[i].to_bits(), (x * DEG).to_bits(), "{id}: a node at pass A's {x}°");
            assert_eq!(p.cl[i].to_bits(), cl.to_bits(), "{id}: cl at {x}°");
            let (cm, measured) = merged_cm(&passes, id, x);
            if !measured {
                println!("{id} at {x}°: cm {cm} held from the nearest moment symbol, Estimated");
            }
            assert!(
                (p.cm_quarter_chord[i] - cm).abs() <= 1e-12,
                "{id}: cm at {x}°, {} against {cm}",
                p.cm_quarter_chord[i]
            );
            let (cd, from) = merged_cd(&polar_cd, &nodes, extremes, x, cl);
            if from != CdFrom::Polar {
                println!("{id} at {x}°: cd {cd} {from:?}, Estimated");
            }
            assert!((p.cd[i] - cd).abs() <= 1e-12, "{id}: cd at {x}°, {} against {cd} ({from:?})", p.cd[i]);
        }
        // A mirrored polar is mirrored to the bit: cl and cm odd, cd even.
        if mirrored {
            for i in 0..p.alpha_rad.len() {
                let j = p
                    .alpha_rad
                    .iter()
                    .position(|&a| a == -p.alpha_rad[i])
                    .unwrap_or_else(|| panic!("{id}: no mirror of {}°", p.alpha_rad[i] / DEG));
                if p.alpha_rad[i] == 0.0 || p.alpha_rad[i].abs() == std::f64::consts::PI {
                    // A node at 0°, if there is one, and the ends at ±180°: cl and cm are zero
                    // there (either sign). At the ends they're equal to the bit, as every table's
                    // ends are, so they can't also be each other's negatives to the bit.
                    assert!(
                        p.cl[i] == 0.0 && p.cm_quarter_chord[i] == 0.0,
                        "{id}: cl and cm at {}°",
                        p.alpha_rad[i] / DEG
                    );
                    assert_eq!(p.cd[j].to_bits(), p.cd[i].to_bits(), "{id}: cd mirrored");
                    continue;
                }
                assert_eq!(p.cl[j].to_bits(), (-p.cl[i]).to_bits(), "{id}: cl mirrored");
                assert_eq!(
                    p.cm_quarter_chord[j].to_bits(),
                    (-p.cm_quarter_chord[i]).to_bits(),
                    "{id}: cm mirrored"
                );
                assert_eq!(p.cd[j].to_bits(), p.cd[i].to_bits(), "{id}: cd mirrored");
            }
        }
    }
}

/// The measured cm_s: the table's cm at α_s under the merge rule (the lead, answer 1). α_s stays
/// at the last measured lift point (answer 4).
fn measured_cm_s(passes: &Passes, id: &str, alpha_s: f64) -> f64 {
    merged_cm(passes, id, alpha_s / DEG).0
}

/// Viterna-Corrigan's cl and cd at `alpha`, from the stall angle's cl and cd and cd_max.
fn viterna(alpha: f64, alpha_s: f64, cl_s: f64, cd_s: f64, cd_max: f64) -> (f64, f64) {
    let (ss, cs) = (alpha_s.sin(), alpha_s.cos());
    let b1 = cd_max;
    let a1 = b1 / 2.0;
    let a2 = (cl_s - cd_max * ss * cs) * ss / (cs * cs);
    let b2 = (cd_s - cd_max * ss * ss) / cs;
    let (s, c) = (alpha.sin(), alpha.cos());
    (a1 * (2.0 * alpha).sin() + a2 * c * c / s, b1 * s * s + b2 * c)
}

// α_s is the last measured lift point (answer 4, "α_s: (b)"), each side its own: the 2412's
// positive side from its 3.1M points, its negative side from the 5.7M squares; the 0009's
// negative side mirrors its positive one.
#[test]
fn gate_4_the_joins() {
    use std::f64::consts::FRAC_PI_2;
    const CD_MAX: f64 = 2.01;
    let (d, _) = profile::strip_profile();
    let passes = passes();
    for (id, positive, negative, drag) in [
        ("naca-2412", "2412-lift", Some("2412-lift-5.7M-negative"), "2412-drag"),
        ("naca-0009", "0009-lift", None, "0009-drag"),
    ] {
        let p = polar(&d, id);
        let last = |chart: &str, sign: f64| -> f64 {
            both_read(&lift_pairs(&passes, chart), Pass::A)
                .iter()
                .map(|q| sign * q.x)
                .fold(f64::NEG_INFINITY, f64::max)
                * sign
                * DEG
        };
        let alpha_s_pos = last(positive, 1.0);
        let alpha_s_neg = match negative {
            Some(chart) => last(chart, -1.0),
            None => -alpha_s_pos,
        };
        for alpha_s in [alpha_s_pos, alpha_s_neg] {
            let i = p
                .alpha_rad
                .iter()
                .position(|&a| a == alpha_s)
                .unwrap_or_else(|| panic!("{id}: a node at α_s {}°", alpha_s / DEG));
            let (cl_s, cd_s) = (p.cl[i], p.cd[i]);
            let (cl, cd) = viterna(alpha_s, alpha_s, cl_s, cd_s, CD_MAX);
            assert!(
                (cl - cl_s).abs() <= 1e-12 && (cd - cd_s).abs() <= 1e-12,
                "{id}: Viterna-Corrigan's join at α_s {}°",
                alpha_s / DEG
            );
            // cm at α_s is the measured cm_s (Antigravity's anchor).
            let cm_s = measured_cm_s(&passes, id, alpha_s);
            assert!((p.cm_quarter_chord[i] - cm_s).abs() <= 1e-12, "{id}: cm at α_s");
            // Viterna-Corrigan's side of ±90°.
            let side = alpha_s.signum() * FRAC_PI_2;
            let (cl90, cd90) = viterna(side, alpha_s, cl_s, cd_s, CD_MAX);
            assert!(cl90.abs() <= 1e-12 && (cd90 - CD_MAX).abs() <= 1e-12, "{id}: Viterna at {side}");
        }
        // The flat plate's side of ±90°, with cd_min the least both-read cd (ruling 1).
        let cd_min = least(&both_read(&list_pairs(&passes, drag), Pass::A)).unwrap();
        for side in [FRAC_PI_2, -FRAC_PI_2] {
            let (s, c) = (side.sin(), side.cos());
            let (plate_cl, plate_cd) = (CD_MAX * s * c, cd_min + (CD_MAX - cd_min) * s * s);
            assert!(
                plate_cl.abs() <= 1e-12 && (plate_cd - CD_MAX).abs() <= 1e-12,
                "{id}: the plate at {side}"
            );
            let i = p.alpha_rad.iter().position(|&a| a == side).expect("a node at ±90°");
            // The 2412's measured pull is 0.08 there, on its positive side alone
            // (m7-strip-profile-revision.md, part A).
            let pull = if id == "naca-2412" && side > 0.0 { 0.08 } else { 0.0 };
            assert!((p.cl[i] - pull).abs() <= 1e-12, "{id}: cl at {side}");
            assert!((p.cd[i] - CD_MAX).abs() <= 1e-12, "{id}: cd at {side}");
            // x_cp = 0.25 − cm/cn is 0.50 at ±90°.
            let cn = p.cl[i] * c + p.cd[i] * s;
            let x_cp = 0.25 - p.cm_quarter_chord[i] / cn;
            assert!((x_cp - 0.5).abs() <= 1e-12, "{id}: x_cp at {side}");
        }
    }
}

/// Where the revision changed the 2412's cl and cd (m7-strip-profile-revision.md, part A), both
/// ends left out: the last measured lift point's own angle and 110°.
const REVISED_DEG: (f64, f64) = (20.499168, 110.0);

// Part A's rule at every row it changed, worked out here from the measured stall alone.
#[test]
fn gate_4_the_2412s_revised_rows_are_the_note_s() {
    const CD_MAX: f64 = 2.01;
    const BY: f64 = 26.0;
    let (d, _) = profile::strip_profile();
    let p = polar(&d, "naca-2412");
    let row = |deg: f64| p.alpha_rad.iter().position(|&a| a == deg * DEG).expect("a node");
    let (alpha_s, stall) = (REVISED_DEG.0 * DEG, row(REVISED_DEG.0));
    let (cl_s, cd_s) = (p.cl[stall], p.cd[stall]);
    // The lift before the pull: Viterna-Corrigan's from α_s, which the revision left alone.
    let lift = |a: f64| viterna(a, alpha_s, cl_s, cd_s, CD_MAX).0;
    let on_chord = |a: f64, cl: f64, cd: f64| (cl * a.cos() + cd * a.sin(), cd * a.cos() - cl * a.sin());
    let start = on_chord(alpha_s, cl_s, cd_s).1;
    let let_go = (-0.02 + lift(BY * DEG) * (BY * DEG).sin()) / (BY * DEG).cos();
    let cd_min = least(&both_read(&list_pairs(&passes(), "2412-drag"), Pass::A)).unwrap();
    let mut rows = 0;
    for i in stall + 1..row(REVISED_DEG.1) {
        let a = p.alpha_rad[i];
        let deg = a / DEG;
        // The force square to the chord and the one along it.
        let (square, along) = if deg <= BY {
            let along = start + (-0.02 - start) * (deg - REVISED_DEG.0) / (BY - REVISED_DEG.0);
            let cd = (along + lift(a) * a.sin()) / a.cos();
            (on_chord(a, lift(a), cd).0, along)
        } else if deg <= 90.0 {
            let cd = viterna(a, BY * DEG, lift(BY * DEG), let_go, CD_MAX).1;
            let along = match deg {
                _ if deg <= 45.0 => -0.02 - 0.005 * (deg - 26.0) / 19.0,
                _ if deg <= 60.0 => -0.025 - 0.025 * (deg - 45.0) / 15.0,
                _ if deg <= 72.5 => -0.05 - 0.03 * (deg - 60.0) / 12.5,
                _ => -0.08,
            };
            (on_chord(a, lift(a), cd).0, along)
        } else {
            let (cl, cd) = (CD_MAX * a.sin() * a.cos(), cd_min + (CD_MAX - cd_min) * a.sin().powi(2));
            let (square, plates) = on_chord(a, cl, cd);
            (square, -0.08 + (plates + 0.08) * (deg - 90.0) / 20.0)
        };
        let (cl, cd) = (square * a.cos() - along * a.sin(), square * a.sin() + along * a.cos());
        assert!((p.cl[i] - cl).abs() <= 1e-12, "cl at {deg}°: {} against {cl}", p.cl[i]);
        assert!((p.cd[i] - cd).abs() <= 1e-12, "cd at {deg}°: {} against {cd}", p.cd[i]);
        rows += 1;
    }
    assert_eq!(rows, 43, "every row between the stall's and 110°");
}

/// Every number in both tables that the revision left alone, to the bit: a digest of the profile
/// at 74d149f7, taken by this function on that file.
#[test]
fn gate_4_the_revision_left_the_rest_of_the_tables_alone() {
    use sha2::{Digest, Sha256};
    let (d, _) = profile::strip_profile();
    let mut hash = Sha256::new();
    for id in ["naca-2412", "naca-0009"] {
        let p = polar(&d, id);
        for i in 0..p.alpha_rad.len() {
            let revised = id == "naca-2412"
                && p.alpha_rad[i] > REVISED_DEG.0 * DEG
                && p.alpha_rad[i] < REVISED_DEG.1 * DEG;
            hash.update(p.alpha_rad[i].to_le_bytes());
            hash.update(p.cm_quarter_chord[i].to_le_bytes());
            if !revised {
                hash.update(p.cl[i].to_le_bytes());
                hash.update(p.cd[i].to_le_bytes());
            }
        }
    }
    const LEFT_ALONE_SHA256: &str = "7c8bf525b5a23a2dae88ee4f7899aa99b7208bb3fb5fe2ee05e4e4771b81d1b5";
    assert_eq!(format!("{:x}", hash.finalize()), LEFT_ALONE_SHA256);
}

// Part A's incidences: the wing's level to the break and 3° less at the tip, the half-tails' at
// −3.5° (m7-strip-profile-revision.md; m7-wing-twist.md). The fin's stay 0.
#[test]
fn gate_4_the_incidences_are_the_manual_s() {
    let (d, _) = profile::strip_profile();
    for s in &d.surfaces {
        let got: Vec<[f64; 2]> =
            s.panels.iter().map(|p| [p.root_incidence_rad / DEG, p.tip_incidence_rad / DEG]).collect();
        let want: &[[f64; 2]] = match s.kind {
            LiftingSurfaceKind::Wing => &[[1.5, 1.5], [1.5, -1.5]],
            LiftingSurfaceKind::HorizontalTail => &[[-3.5, -3.5]],
            LiftingSurfaceKind::Fin => &[[0.0, 0.0]],
        };
        assert_eq!(got.len(), want.len(), "{}", s.id);
        for (g, w) in got.iter().flatten().zip(want.iter().flatten()) {
            assert!((g - w).abs() <= 1e-12, "{}: {got:?} against {want:?}", s.id);
        }
    }
}

/// Glauert's τ for a chord fraction, computed here independently of the profile.
fn glauert(chord_fraction: f64) -> f64 {
    let theta = (2.0 * chord_fraction - 1.0).acos();
    1.0 - (theta - theta.sin()) / std::f64::consts::PI
}

#[test]
fn gate_4_the_controls() {
    let (d, _) = profile::strip_profile();
    for s in &d.surfaces {
        for c in &s.controls {
            // k is part B's of m7-strip-profile-revision.md, for the three plain-flapped controls.
            let effect = match c.control {
                StripControl::Trim => 1.0,
                StripControl::Flaps => glauert(c.chord_fraction),
                _ => 0.885 * glauert(c.chord_fraction),
            };
            let want = effect * c.deflection_per_command_rad;
            assert!(
                (c.angle_per_command_rad - want).abs() <= 1e-12,
                "{} {:?}: {} against {want}",
                s.id,
                c.control,
                c.angle_per_command_rad
            );
        }
    }
    // The signs, as the signs table states (m7-strip-step1.md, "The profile commit"; the lead,
    // answer 4): each control's deflection per command is its sign times the legacy's limit, but for
    // the rudder's, the certified 16°10' (m7-control-travels.md, approved 21 December), the
    // sign being the one that makes a positive command move cl as the legacy's does
    // (`aerodynamics.rs`): the flaps raise it, the left aileron raises it and the right lowers
    // it, the elevator and trim lower the half-tails', and the rudder raises the fin's.
    const SIGNS: [(&str, StripControl, f64, f64); 9] = [
        ("left-wing", StripControl::Flaps, 1.0, 30.0),
        ("left-wing", StripControl::Aileron, 1.0, 20.0),
        ("right-wing", StripControl::Flaps, 1.0, 30.0),
        ("right-wing", StripControl::Aileron, -1.0, 20.0),
        ("left-tail", StripControl::Elevator, -1.0, 25.0),
        ("left-tail", StripControl::Trim, -1.0, 8.0),
        ("right-tail", StripControl::Elevator, -1.0, 25.0),
        ("right-tail", StripControl::Trim, -1.0, 8.0),
        ("fin", StripControl::Rudder, 1.0, 16.0 + 10.0 / 60.0),
    ];
    let mut seen = 0;
    for s in &d.surfaces {
        for c in &s.controls {
            let &(_, _, sign, limit) = SIGNS
                .iter()
                .find(|(id, control, _, _)| *id == s.id && *control == c.control)
                .unwrap_or_else(|| panic!("{} {:?}: not in the signs table", s.id, c.control));
            let want = sign * limit * DEG;
            assert!(
                (c.deflection_per_command_rad - want).abs() <= 1e-12,
                "{} {:?}: {} against {want}",
                s.id,
                c.control,
                c.deflection_per_command_rad
            );
            seen += 1;
        }
    }
    assert_eq!(seen, SIGNS.len(), "every control in the signs table is in the profile");
}

// The control tables. Restated by the flaps' profile commit (m7-strip-flaps.md, sections 4 and
// 5), before it runs: the flaps' tables are Report 661's. Restated again by the profile's revision,
// part B: the ailerons', elevator's and rudder's are the note's, where they were option (d)'s 1s.
// - The flaps: the factor table and the cl_max increment are `report_661_flaps()`'s, to the bit,
//   which D2 checked against the reads file's hand computation. The factor table starts at (0, 1),
//   ends at the flaps' range, has a node at each of Table I's deflections read and no other, and
//   every factor is in (0, 1]. The increment starts at (0, 0), at the same nodes, and each entry
//   is Table I's c_l_max(δ) − c_l_max(0) scaled by τ(the surface's flap chord fraction) / 0.550.
// - The ailerons, elevator and rudder: m7-strip-profile-revision.md's table, written out here, the
//   same for both signs and through (0, 1); its last point is the control's range, its deflection
//   per command (checked against the signs table in `gate_4_the_controls`), to the bit. The effect,
//   the factor times the deflection, doesn't fall by more than 0.005% anywhere. No cl_max increment.
// - Trim: both tables empty.
#[test]
fn gate_4_the_control_tables_are_report_661_s_and_the_revision_s() {
    let (d, _) = profile::strip_profile();
    let (flaps_factor, flaps_increment) = profile::report_661_flaps();
    let rows = profile::REPORT_661_PLAIN_FLAP;
    let bits =
        |t: &[[f64; 2]]| -> Vec<[u64; 2]> { t.iter().map(|p| [p[0].to_bits(), p[1].to_bits()]).collect() };
    let mut flaps_seen = 0;
    for s in &d.surfaces {
        for c in &s.controls {
            let what = format!("{} {:?}", s.id, c.control);
            let table = &c.large_deflection;
            let range = c.deflection_per_command_rad.abs();
            match c.control {
                StripControl::Trim => {
                    assert!(
                        table.is_empty() && c.cl_max_increment.is_empty(),
                        "{what}: trim's tables are empty"
                    );
                }
                StripControl::Flaps => {
                    flaps_seen += 1;
                    assert_eq!(bits(table), bits(&flaps_factor), "{what}: {table:?}");
                    let increment = &c.cl_max_increment;
                    assert_eq!(bits(increment), bits(&flaps_increment), "{what}: {increment:?}");
                    assert_eq!(table.len(), rows.len(), "{what}: a node per deflection read");
                    assert_eq!(table.first(), Some(&[0.0, 1.0]), "{what}: the factor from (0, 1)");
                    assert_eq!(
                        table.last().map(|p| p[0].to_bits()),
                        Some(range.to_bits()),
                        "{what}: the factor ends at the flaps' range"
                    );
                    assert_eq!(increment.first(), Some(&[0.0, 0.0]), "{what}: the increment from (0, 0)");
                    // τ(the flaps' cf) / τ(0.20), both from the profile's function (answer 7).
                    let scale = profile::glauert_tau(c.chord_fraction) / tau_202();
                    for ((p, q), row) in table.iter().zip(increment).zip(&rows) {
                        let delta = row.0 * DEG;
                        assert!((p[0] - delta).abs() <= 1e-12, "{what}: a factor at {}°", p[0] / DEG);
                        assert!((q[0] - delta).abs() <= 1e-12, "{what}: an increment at {}°", q[0] / DEG);
                        assert!(p[1] > 0.0 && p[1] <= 1.0, "{what}: the factor at {}°, {}", row.0, p[1]);
                        let want = (row.1 - rows[0].1) * scale;
                        assert!(
                            (q[1] - want).abs() <= 1e-12,
                            "{what}: the increment at {}°, {} against {want}",
                            row.0,
                            q[1]
                        );
                    }
                }
                StripControl::Aileron | StripControl::Elevator | StripControl::Rudder => {
                    let up: &[[f64; 2]] = match c.control {
                        StripControl::Aileron => &[[10.0, 1.0], [15.0, 0.97], [20.0, 0.92]],
                        StripControl::Rudder => &[[10.0, 1.0], [15.0, 0.97], [16.0 + 10.0 / 60.0, 0.96]],
                        _ => &[[10.0, 1.0], [15.0, 1.0], [20.0, 0.99], [22.5, 0.89], [25.0, 0.81]],
                    };
                    let mut want = vec![[0.0, 1.0]];
                    for &[deg, factor] in up {
                        want.push([deg * DEG, factor]);
                        want.insert(0, [-deg * DEG, factor]);
                    }
                    assert_eq!(bits(table), bits(&want), "{what}: {table:?} against {want:?}");
                    assert_eq!(
                        table.last().map(|p| p[0].to_bits()),
                        Some(range.to_bits()),
                        "{what}: its range"
                    );
                    let mut most = 0.0f64;
                    for pair in table.windows(2).filter(|pair| pair[0][0] >= 0.0) {
                        for step in 0..=1000 {
                            let part = f64::from(step) / 1000.0;
                            let [delta, factor] =
                                [0, 1].map(|n| pair[0][n] + (pair[1][n] - pair[0][n]) * part);
                            assert!(
                                delta * factor >= most * (1.0 - 5e-5),
                                "{what}: falls at {}°",
                                delta / DEG
                            );
                            most = most.max(delta * factor);
                        }
                    }
                    assert!(c.cl_max_increment.is_empty(), "{what}: only the flaps have a cl_max increment");
                }
            }
        }
    }
    assert_eq!(flaps_seen, 2, "both wings carry the flaps");
}

// The second profile revision's four tables (m7-strip-profile-revision-2.md): the note's, written out in
// revision2.rs, to the bit, and nowhere but where the note puts them.
#[test]
fn gate_4_the_second_revision_s_tables_are_the_note_s() {
    let (d, _) = profile::strip_profile();
    let bytes = |d: &StripAerodynamicsDefinition| serde_json::to_string(d).unwrap();
    assert_eq!(bytes(&d), bytes(&with_the_tables(&d)));
    assert_ne!(bytes(&d), bytes(&without_them(&d)));
    // Every control's own table reaches its travel.
    for c in d.surfaces.iter().flat_map(|s| &s.controls).filter(|c| !c.lift_limit_change.is_empty()) {
        assert!(c.lift_limit_change.last().unwrap()[0] >= c.deflection_per_command_rad.abs());
    }
}

#[test]
fn gate_4_the_warning_margin_is_the_rules() {
    warning_margin_on(&the_harness());
}

pub(super) fn warning_margin_on(h: &Harness) {
    let d = &h.d;
    let p = polar(d, "naca-2412");
    let (i_max, cl_max) = p
        .alpha_rad
        .iter()
        .zip(&p.cl)
        .enumerate()
        .filter(|(_, (a, _))| a.abs() <= 30.0 * DEG)
        .max_by(|x, y| x.1.1.total_cmp(y.1.1))
        .map(|(i, (_, &c))| (i, c))
        .unwrap();
    let alpha_max = p.alpha_rad[i_max];
    let limit = cl_max * (53.0 / 60.5_f64).powi(2);
    let margin = (1..)
        .map(|k| f64::from(k) * 0.25 * DEG)
        .find(|&m| at(&p.alpha_rad, &p.cl, alpha_max - m) <= limit)
        .unwrap();
    tap::values([limit, margin].iter());
    assert_eq!(d.stall_warning.margin_rad.to_bits(), margin.to_bits());
}

#[test]
fn gate_4_provenance_covers_every_value() {
    let (d, entries) = profile::strip_profile();
    let status = |key: &str| -> ProvenanceStatus {
        let e: &Provenance = entries.get(key).unwrap_or_else(|| panic!("a provenance entry {key}"));
        e.status
    };
    // One entry per polar, Published: the approved types' "one for each polar" (the lead, answer
    // 3). Its text names the digitized range and the extension's method and range, and lists
    // each held cm node, each held cd node and each Viterna range of the merge rule, saying that
    // holding understates the drag's rise before the stall (the lead, on b19b54b). Checked in
    // review, not here.
    for p in &d.polars {
        assert_eq!(status(&format!("strips.polar.{}", p.id)), ProvenanceStatus::Published);
    }
    for s in &d.surfaces {
        for c in &s.controls {
            // The flaps' tables are read from Report 661's Table I: Published (m7-strip-flaps.md,
            // section 5, restated by the flaps' profile commit). The other controls' are option
            // (d)'s, Estimated at 1 (m7-strip-step1.md, answer 5 and ruling 2).
            let key = format!("strips.control.{}.{:?}", s.id, c.control).to_lowercase();
            let want = if c.control == StripControl::Flaps {
                ProvenanceStatus::Published
            } else {
                ProvenanceStatus::Estimated
            };
            assert_eq!(status(&key), want, "{key}");
        }
    }
    // The incidences: the manual's twist and stabilizer, and the root's second-hand figure
    // (m7-strip-profile-revision.md, part A).
    for key in ["strips.incidence.wing-twist", "strips.incidence.tail"] {
        assert_eq!(status(key), ProvenanceStatus::Published, "{key}");
    }
    for key in [
        "strips.body",
        "strips.interference",
        "strips.warning",
        "strips.incidence.wing-root",
        "strips.propeller",
        "strips.body.sideslip",
        "strips.interference.fin-fade",
        "strips.control-limit.ailerons-and-rudder",
        "strips.control-limit.elevator",
    ] {
        assert_eq!(status(key), ProvenanceStatus::Estimated, "{key}");
    }
}

#[test]
fn gate_4_the_profile_is_pinned() {
    use sha2::{Digest, Sha256};
    let (d, entries) = profile::strip_profile();
    let bytes = serde_json::to_vec(&(d, entries)).unwrap();
    // Pinned in the commit that freezes docs/design/m7-strip-profile.rs, bb38e19f…, moved when
    // step 3 added the propwash and the lag to the profile (m7-strip-step3.md, item 2), and moved
    // again by the flaps' profile commit, which reads their tables from Report 661
    // (m7-strip-flaps.md, section 5), and again by the rudder's certified travel
    // (m7-control-travels.md), and again by the revision of 24 December
    // (m7-strip-profile-revision.md). It was e5f4b2eb…, then 5e3769ac…, then 78781f37…, then
    // 24c654ee… with the revision's part A alone, then 40bf75a1… with part B. Step 7's propeller
    // factors, both 1, moved it to 65c47349… (m7-strip-step7.md, item 2). The second revision's four
    // tables moved it last (m7-strip-profile-revision-2.md).
    const PROFILE_SHA256: &str = "4bf9f8644049ce53e74d89c15e9a074faa286910fa14efef62d87b954e006341";
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), PROFILE_SHA256);
}

// ---- The pairing's own checks (the lead, 13 December, 20:53 UTC): no input file is read. ----

/// Passes whose 202-zero −5° series hold the given symbols: (angle, read in that pass).
fn synthetic(a: &[(f64, bool)], b: &[(f64, bool)]) -> Passes {
    let series = |pass: &str, points: &[(f64, bool)]| {
        let points: Vec<Value> = points
            .iter()
            .map(|&(x, read)| {
                if read {
                    serde_json::json!({ "x": x, "y": 0.1 * x, "read": "a" })
                } else {
                    serde_json::json!({ "x": x, "read": "unread" })
                }
            })
            .collect();
        serde_json::json!({ "pass": pass, "charts": { "202-zero": { "m5": points } } })
    };
    Passes { a: series("A", a), b: series("B", b) }
}

#[test]
#[should_panic(expected = "aren't one symbol")]
fn gate_4_pairing_refuses_a_series_shifted_behind_an_unread_symbol() {
    // A = r1, unread, r2; B = r1, r2, unread. In order, A's unread symbol pairs with B's r2, but
    // the nearest of A's symbols to B's r2 is A's r2.
    let p = synthetic(&[(1.0, true), (2.1, false), (3.0, true)], &[(1.0, true), (3.0, true), (4.0, false)]);
    deflection_pairs(&p, "202-zero", "m5");
}

#[test]
fn gate_4_pairing_passes_a_clean_series() {
    let p = synthetic(&[(1.0, true), (2.0, false), (3.0, true)], &[(1.02, true), (2.05, true), (2.98, true)]);
    let pairs = deflection_pairs(&p, "202-zero", "m5");
    let xs: Vec<(f64, f64)> =
        pairs.iter().map(|q| (q.a.as_ref().unwrap().x, q.b.as_ref().unwrap().x)).collect();
    assert_eq!(xs, [(1.0, 1.02), (2.0, 2.05), (3.0, 2.98)]);
}
