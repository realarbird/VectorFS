//! Taxiway paint and lights, from the centrelines of the airport's offline pavement bake.
//!
//! The centrelines are OpenStreetMap ways and the widths are the bake's configured corridor
//! widths, inferred rather than surveyed (`crates/vfs-world/data/pavement/KJAC/README.md`).
//! Runway holding position markings, taxilanes and stands' lead-in lines come from a separate
//! OpenStreetMap extract (`markings.rs`), since the bake does not include them.

use std::collections::HashMap;

use glam::DVec3;
use vfs_core::geodesy::to_ecef;
use vfs_core::types::TerrainSampler;
use vfs_world::airports::{Airport, metres_per_radian};
use vfs_world::pavement::PavementLayout;

use super::{
    Geometry, Light, LightKind, PAINT_LIFT, PAINT_SPACING, Paint, TAXIWAY_ASPHALT_LIFT, ground_height,
    on_surface, strips,
};

/// FAA taxiway centreline marking: a continuous 6 in (15 cm) yellow line (AC 150/5340-1).
const CENTRELINE_WIDTH: f64 = 0.15;
/// The runway holding position marking: its four lines' offsets from the mapped line, metres,
/// and which are dashed (the two on the runway's side), and the dashes' and gaps' length (3 ft).
const HOLD_LINES: [(f64, bool); 4] = [(0.15, false), (0.45, false), (0.15, true), (0.45, true)];
const HOLD_DASH: f64 = 0.9144;
/// Longest piece of a taxilane or lead-in line, metres, so its paint follows the pavement's edge.
const GUIDE_PIECE: f64 = 2.0;
/// The centreline stops this far short of a runway's edge, leaving the runway's own paint.
const PAINT_RUNWAY_GAP: f64 = 1.0;
/// Taxiway edge lights (AC 150/5340-30): at most 200 ft (61 m) apart where the edge runs
/// straight, closer round curves, and set back a little outside the pavement.
pub(super) const EDGE_SPACING: f64 = 60.0;
const CURVE_SPACING: f64 = 15.0;
/// A segment belongs to a curve where it turns more than this (radians) from a neighbour.
const CURVE_TURN: f64 = 0.07;
pub(super) const EDGE_SETBACK: f64 = 1.5;
/// Taxiway lights stay this far outside a runway's edge, where the runway has its own.
pub(super) const RUNWAY_CLEARANCE: f64 = 8.0;
/// Edge lights of two taxiways that come closer than this are one fixture.
pub(super) const MERGE: f64 = 8.0;
const EDGE_LIFT: f64 = 0.35;
/// A taxiway edge light's lens diameter, metres, and its lamp's intensity, candela. An estimate
/// set against the renderer's exposure: real ones give a few candela through the blue filter,
/// but a frame exposed for the runway lights then loses them, where a night-adapted eye does not.
/// At 400 cd they stay a faint blue network beside the runway seen from the final approach.
const EDGE_LAMP: (f32, f32) = (0.2, 400.0);
/// Aviation blue: the fraction of the lamp's light the filter passes in each channel.
pub const BLUE: [f32; 3] = [0.1, 0.3, 1.0];
/// Apron floodlight masts stand about this far apart along the aprons' edges, just off the
/// pavement, and this tall: about 100 m apart, 25 m up, as for a general aviation or regional
/// apron lit to ICAO's 20 lux. A mast stays out of the runways' transitional surfaces (7:1 from
/// the primary surface, 76 m either side of a runway's centreline, so 25 m up stands 250 m out)
/// and out of the taxiways' object free areas (about 40 m either side of a centreline). So they
/// line the aprons' landside edges.
pub const MAST_SPACING: f64 = 100.0;
pub const MAST_HEIGHT: f64 = 25.0;
/// Taxiway and apron asphalt is laid in triangles no longer than this on a side, so it follows
/// the ground, and each taxiway bend is a round joint in this many pieces.
const PAVEMENT_EDGE: f64 = 12.0;
const JOINT_PIECES: u32 = 12;
/// A mast stands this far off the apron's edge, or, where a building stands there, this far in.
const MAST_SETBACK: f64 = 3.0;
const MAST_RUNWAY_CLEARANCE: f64 = 250.0;
const MAST_TAXIWAY_CLEARANCE: f64 = 45.0;
/// Nor does a mast stand within this of one of the building kit's structures.
const MAST_STRUCTURE_CLEARANCE: f64 = 5.0;
/// A mast's head gives off this much light below the horizontal: about four 1 kW metal halide
/// floodlights, which puts some 50 lux on the apron under it and ICAO's 20 lux on average between
/// masts 100 m apart. An estimate.
pub const MAST_LUMENS: f64 = 400_000.0;
/// Floodlights on the building kit's larger structures (a footprint of 1 000 m² or more), on the
/// face towards the runway, as a terminal or hangar lights the apron in front of it: every 45 m
/// along it, 12 m up and 1.5 m out from the wall, each 100 000 lm. Estimates.
const FACADE_MIN_M2: f64 = 1_000.0;
const FACADE_SPACING: f64 = 45.0;
pub const FACADE_HEIGHT: f64 = 12.0;
const FACADE_OUT: f64 = 1.5;
pub const FACADE_LUMENS: f64 = 100_000.0;
/// The rotating beacon's head on the building kit's tower and fire station: model x and z, and
/// the height over the structure's base (build_kjac.py's `beacon_pos`). Its white and green lenses
/// are this wide (the model's) and this intense, about an L-801's (estimates).
const BEACON_MODEL: [f64; 2] = [2.0, 13.0];
const BEACON_HEIGHT: f64 = 17.05;
const BEACON_LENS: f32 = 0.44;
const BEACON_WHITE_CD: f32 = 75_000.0;
const BEACON_GREEN_CD: f32 = 15_000.0;

type Point = [f64; 2];

/// East-north metres on the plane tangent at the airport's reference point.
pub(super) struct Local {
    lat: f64,
    lon: f64,
    metres: [f64; 2],
}

impl Local {
    pub(super) fn new(airport: &Airport) -> Self {
        Self { lat: airport.lat, lon: airport.lon, metres: metres_per_radian(airport.lat) }
    }
    pub(super) fn to(&self, lat: f64, lon: f64) -> Point {
        [(lon - self.lon) * self.metres[1], (lat - self.lat) * self.metres[0]]
    }
    fn geodetic(&self, p: Point) -> (f64, f64) {
        (self.lat + p[1] / self.metres[0], self.lon + p[0] / self.metres[1])
    }
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn along(a: Point, d: Point, t: f64) -> Point {
    [a[0] + d[0] * t, a[1] + d[1] * t]
}
fn length(v: Point) -> f64 {
    v[0].hypot(v[1])
}
/// The unit vector a quarter turn left of `d`.
fn left(d: Point) -> Point {
    [-d[1], d[0]]
}
pub(super) fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let ab = sub(b, a);
    let l2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t =
        if l2 == 0.0 { 0.0 } else { (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / l2).clamp(0.0, 1.0) };
    length(sub(p, along(a, ab, t)))
}

/// Each runway's centreline and half width, in the local plane.
pub(super) struct Runways(Vec<(Point, Point, f64)>);

impl Runways {
    pub(super) fn new(airport: &Airport, local: &Local) -> Self {
        Self(
            strips(&airport.runways)
                .iter()
                .map(|s| {
                    let r = &s.near;
                    (local.to(r.lat, r.lon), local.to(r.end_lat, r.end_lon), r.width / 2.0)
                })
                .collect(),
        )
    }
    /// Distance from `p` to the nearest runway centreline.
    pub(super) fn distance(&self, p: Point) -> f64 {
        self.0.iter().map(|&(a, b, _)| segment_distance(p, a, b)).fold(f64::INFINITY, f64::min)
    }

    /// Whether `p` is on a runway or within `margin` of its edge.
    pub(super) fn near(&self, p: Point, margin: f64) -> bool {
        self.0.iter().any(|&(a, b, half)| segment_distance(p, a, b) <= half + margin)
    }
    /// Where the line from `outside` to `inside` comes within `margin` of a runway, to a
    /// millimetre: the last point of it still outside.
    fn edge(&self, outside: Point, inside: Point, margin: f64) -> Point {
        let (mut lo, mut hi) = (0.0, 1.0);
        let d = sub(inside, outside);
        while (hi - lo) * length(d) > 1e-3 {
            let mid = 0.5 * (lo + hi);
            if self.near(along(outside, d, mid), margin) { hi = mid } else { lo = mid }
        }
        along(outside, d, lo)
    }
}

/// The edge lights placed so far, by squares a little wider than `MERGE`, so that every light nearer
/// than that is in a point's own square or one of the eight round it.
#[derive(Default)]
struct Apart(HashMap<[i64; 2], Vec<Point>>);

impl Apart {
    fn square(p: Point) -> [i64; 2] {
        p.map(|v| (v / (1.125 * MERGE)).floor() as i64)
    }
    /// Whether one stands within `MERGE` of `p`.
    fn near(&self, p: Point) -> bool {
        let [x, y] = Self::square(p);
        (x - 1..=x + 1)
            .flat_map(|x| (y - 1..=y + 1).map(move |y| [x, y]))
            .filter_map(|square| self.0.get(&square))
            .flatten()
            .any(|&q| length(sub(p, q)) < MERGE)
    }
    fn push(&mut self, p: Point) {
        self.0.entry(Self::square(p)).or_default().push(p);
    }
}

/// One straight piece of a centreline.
struct Segment {
    start: Point,
    direction: Point,
    length: f64,
    curve: bool,
}

fn segments(points: &[Point]) -> Vec<Segment> {
    let mut out: Vec<Segment> = points
        .windows(2)
        .filter_map(|w| {
            let d = sub(w[1], w[0]);
            let l = length(d);
            (l > 1e-6).then(|| Segment {
                start: w[0],
                direction: [d[0] / l, d[1] / l],
                length: l,
                curve: false,
            })
        })
        .collect();
    let turns: Vec<bool> = out
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0].direction, w[1].direction);
            (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).abs() > CURVE_TURN
        })
        .collect();
    for (i, segment) in out.iter_mut().enumerate() {
        segment.curve = (i > 0 && turns[i - 1]) || turns.get(i).copied().unwrap_or(false);
    }
    out
}

/// Candidate edge-light positions along one side (`side` 1 left, -1 right) of a centreline,
/// `offset` metres out: every `EDGE_SPACING` on straight runs, every `CURVE_SPACING` round curves,
/// and at both ends.
fn edge_candidates(segments: &[Segment], side: f64, offset: f64) -> Vec<Point> {
    let mut out = Vec::new();
    let mut last: Option<f64> = None;
    let mut s0 = 0.0;
    let at = |segment: &Segment, t: f64| {
        let n = left(segment.direction);
        along(along(segment.start, segment.direction, t), n, side * offset)
    };
    for segment in segments {
        let spacing = if segment.curve { CURVE_SPACING } else { EDGE_SPACING };
        let mut next = last.map_or(s0, |l| (l + spacing).max(s0));
        while next <= s0 + segment.length {
            out.push(at(segment, next - s0));
            last = Some(next);
            next += spacing;
        }
        s0 += segment.length;
    }
    if let Some(end) = segments.last()
        && last.is_none_or(|l| s0 - l > EDGE_SPACING / 3.0)
    {
        out.push(at(end, end.length));
    }
    out
}

/// `t` split along its longest side until none is longer than [`PAVEMENT_EDGE`], into `out`.
fn subdivide(t: [Point; 3], out: &mut Vec<[Point; 3]>, depth: u32) {
    let (i, longest) = (0..3)
        .map(|i| (i, length(sub(t[(i + 1) % 3], t[i]))))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0, 0.0));
    if longest <= PAVEMENT_EDGE || depth >= 20 {
        out.push(t);
        return;
    }
    let (a, b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
    // The same bits from either end, so the two triangles either side of an edge that both split
    // it share its midpoint exactly (docs/design/m8-taxiway-seams.md).
    let m = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    subdivide([a, m, c], out, depth + 1);
    subdivide([m, b, c], out, depth + 1);
}

/// The asphalt of a taxiway through `points`, `width` across: a strip along each segment and a
/// round joint at each point, in the local plane.
fn taxiway_pavement(points: &[Point], width: f64, out: &mut Vec<[Point; 3]>) {
    let half = width / 2.0;
    for w in points.windows(2) {
        let (p, q) = (w[0], w[1]);
        let d = sub(q, p);
        let l = length(d);
        if l <= 0.0 {
            continue;
        }
        let n = left(d.map(|v| v / l)).map(|v| v * half);
        let (pl, pr, ql, qr) = (along(p, n, 1.0), along(p, n, -1.0), along(q, n, 1.0), along(q, n, -1.0));
        subdivide([pl, pr, qr], out, 0);
        subdivide([pl, qr, ql], out, 0);
    }
    for &p in points {
        for i in 0..JOINT_PIECES {
            let angle = |k: u32| std::f64::consts::TAU * f64::from(k) / f64::from(JOINT_PIECES);
            let at = |k: u32| along(p, [angle(k).cos(), angle(k).sin()], half);
            subdivide([p, at(i), at(i + 1)], out, 0);
        }
    }
}

/// The asphalt of an apron with `rings` (the outer ring, then holes, each closed by repeating its
/// first point), triangulated, in the local plane; none where it doesn't triangulate.
fn apron_pavement(rings: &[Vec<Point>], out: &mut Vec<[Point; 3]>) {
    let mut flat: Vec<f64> = Vec::new();
    let mut holes = Vec::new();
    let mut points: Vec<Point> = Vec::new();
    for (i, ring) in rings.iter().enumerate() {
        let open =
            if ring.len() > 1 && ring.first() == ring.last() { &ring[..ring.len() - 1] } else { &ring[..] };
        if i > 0 {
            holes.push(points.len());
        }
        for p in open {
            flat.extend(p);
            points.push(*p);
        }
    }
    let Ok(triangles) = earcutr::earcut(&flat, &holes, 2) else { return };
    for t in triangles.as_chunks::<3>().0 {
        subdivide(t.map(|i| points[i]), out, 0);
    }
}

/// The building kit's structures at `airport`, each a quad in the local plane, `margin` wider all
/// round; none at an airport without a kit.
fn structures(airport: &Airport, local: &Local, margin: f64) -> Vec<[Point; 4]> {
    if !airport.icao.eq_ignore_ascii_case("KJAC") {
        return Vec::new();
    }
    crate::kit::Layout::kjac()
        .and_then(|layout| layout.structure_footprints(airport, margin))
        .map(|footprints| footprints.iter().map(|f| f.corners.map(|(lat, lon)| local.to(lat, lon))).collect())
        .unwrap_or_default()
}

/// The building kit's tower and fire station at `airport`, in the local plane: its beacon head
/// and its footprint's corners.
fn tower(airport: &Airport, local: &Local) -> Option<(Point, [Point; 4])> {
    const ID: &str = "kjac_tower_arff";
    if !airport.icao.eq_ignore_ascii_case("KJAC") {
        return None;
    }
    let layout = crate::kit::Layout::kjac().ok()?;
    let spec = layout.structures.iter().find(|s| s.id == ID)?;
    let footprints = layout.structure_footprints(airport, 0.0).ok()?;
    let quad = footprints.iter().find(|f| f.id == ID)?.corners.map(|(lat, lon)| local.to(lat, lon));
    // The corners are the model's (-x, -z), (x, -z), (x, z) and (-x, z).
    let centre = quad.iter().fold([0.0, 0.0], |c, p| [c[0] + p[0] / 4.0, c[1] + p[1] / 4.0]);
    let along = |to: Point, from: Point, across: f64, m: f64| {
        [(to[0] - from[0]) / across * m, (to[1] - from[1]) / across * m]
    };
    let x = along(quad[1], quad[0], spec.footprint_x_m, BEACON_MODEL[0]);
    let z = along(quad[3], quad[0], spec.footprint_z_m, BEACON_MODEL[1]);
    Some(([centre[0] + x[0] + z[0], centre[1] + x[1] + z[1]], quad))
}

/// Whether `p` lies in the convex `quad`, whichever way it winds.
fn in_quad(p: Point, quad: &[Point; 4]) -> bool {
    let sides = (0..4).map(|i| {
        let (a, b) = (quad[i], quad[(i + 1) % 4]);
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    });
    let sides: Vec<f64> = sides.collect();
    sides.iter().all(|&s| s >= 0.0) || sides.iter().all(|&s| s <= 0.0)
}

/// Points every `spacing` metres along `segments`, straight or curved alike, `offset` to the
/// `side`.
fn spaced(segments: &[Segment], side: f64, offset: f64, spacing: f64) -> Vec<Point> {
    let mut out = Vec::new();
    let mut s0 = 0.0;
    let mut next = 0.0;
    for segment in segments {
        let n = left(segment.direction);
        while next <= s0 + segment.length {
            out.push(along(along(segment.start, segment.direction, next - s0), n, side * offset));
            next += spacing;
        }
        s0 += segment.length;
    }
    out
}

/// Twice the signed area of a closed ring: positive when it winds anticlockwise (east to north).
fn signed_area(ring: &[Point]) -> f64 {
    ring.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum()
}

/// Where an airport's taxiway paint and edge lights go, worked out once from its pavement bake:
/// all of it that does not depend on the surface they are laid on, so laying them again as tiles
/// stream only samples heights.
#[derive(Debug, Default)]
pub struct TaxiwayPlan {
    /// Each centreline paint quad's corners, geodetic latitude and longitude, radians: both
    /// sides of one end, then both sides of the other.
    quads: Vec<[(f64, f64); 4]>,
    /// Each blue edge light, geodetic latitude and longitude, radians.
    lights: Vec<(f64, f64)>,
    /// Each runway holding position marking quad, as `quads`, and whether it is a dash.
    holds: Vec<([(f64, f64); 4], bool)>,
    /// Each taxilane and lead-in line quad, as `quads`.
    guides: Vec<[(f64, f64); 4]>,
    /// Each apron floodlight mast's foot, as `lights`.
    masts: Vec<(f64, f64)>,
    /// Each floodlight on a building's face, the ground under it, as `lights`.
    facades: Vec<(f64, f64)>,
    /// The taxiways' and aprons' asphalt, each triangle's corners as `lights`.
    pavement: Vec<[(f64, f64); 3]>,
    /// The rotating beacon, where the airport's kit has a tower.
    beacon: Option<Beacon>,
}

/// What a plan draws beyond the asphalt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dressing {
    /// The bake's: paint and edge lights, and the airport's own masts, facades, beacon and
    /// mapped markings.
    Bake,
    /// A generated layout's centrelines and edge lights.
    PaintAndLights,
    /// A generated layout's asphalt alone.
    Asphalt,
}

/// Where the rotating beacon's head is, as `TaxiwayPlan::lights`, and the ground its tower stands
/// on: the footprint's corners and middle, its base the lowest of them.
#[derive(Debug)]
struct Beacon {
    head: (f64, f64),
    ground: [(f64, f64); 5],
}

impl TaxiwayPlan {
    /// Whether there is nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.quads.is_empty()
            && self.lights.is_empty()
            && self.holds.is_empty()
            && self.guides.is_empty()
            && self.masts.is_empty()
            && self.facades.is_empty()
            && self.pavement.is_empty()
            && self.beacon.is_none()
    }

    /// The plan for `airport`'s pavement bake; an airport without one has none. A bake that does
    /// not validate is drawn as none, and said so here, once per airport: the surface refuses the
    /// same bake, so the flight cannot start on it either.
    pub fn for_airport(airport: &Airport) -> Self {
        match PavementLayout::for_airport(airport) {
            Ok(Some(layout)) => Self::new(airport, &layout),
            Ok(None) => Self::default(),
            Err(error) => {
                log::warn!("{}: taxiways not drawn: {error}", airport.icao);
                Self::default()
            }
        }
    }

    /// Every point the plan lays on the ground, latitude and longitude, radians.
    pub(crate) fn points(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        let quads = self.quads.iter().chain(self.holds.iter().map(|(quad, _)| quad)).chain(&self.guides);
        quads
            .flatten()
            .chain(self.pavement.iter().flatten())
            .chain(&self.lights)
            .chain(&self.masts)
            .chain(&self.facades)
            .copied()
            .chain(self.beacon.iter().flat_map(|b| std::iter::once(b.head).chain(b.ground.iter().copied())))
    }

    /// The plan for a layout generated from the streamed tiles (`docs/design/m8-pavement.md`,
    /// "Drawing"): its asphalt and, with `paint_and_lights`, its yellow centrelines and blue edge
    /// lights, as at KJAC. Masts, facades, the beacon and mapped markings are KJAC's own, from its
    /// kit and extract, and aren't drawn here. An airport whose data gives it no lights gets no
    /// edge lights either.
    pub fn generated(airport: &Airport, layout: &PavementLayout, paint_and_lights: bool) -> Self {
        let dressing = if paint_and_lights { Dressing::PaintAndLights } else { Dressing::Asphalt };
        Self::dressed(airport, layout, dressing)
    }

    /// Yellow centrelines for every taxiway in `layout`, and blue edge lights along every
    /// taxiway and apron edge, with KJAC's masts, facades, beacon and markings.
    pub(super) fn new(airport: &Airport, layout: &PavementLayout) -> Self {
        Self::dressed(airport, layout, Dressing::Bake)
    }

    fn dressed(airport: &Airport, layout: &PavementLayout, dressing: Dressing) -> Self {
        let paint = dressing != Dressing::Asphalt;
        let bake = dressing == Dressing::Bake;
        let local = Local::new(airport);
        let runways = Runways::new(airport, &local);
        let mut plan = Self::default();
        let mut lights = Apart::default();
        // A blue edge light at `p`, unless the airport has no lights, or it would stand by a runway,
        // within `MERGE` of one already placed, or on pavement (last, since it takes the longest).
        let unlit = airport.unlit();
        let mut edge_light = |p: Point, plan: &mut Self| {
            if unlit || runways.near(p, RUNWAY_CLEARANCE) || lights.near(p) {
                return;
            }
            let (lat, lon) = local.geodetic(p);
            if layout.paved(lat, lon) {
                return;
            }
            lights.push(p);
            plan.lights.push((lat, lon));
        };
        let painted = if paint { layout.taxiways() } else { &[] };
        for taxiway in painted {
            let points: Vec<Point> = taxiway.points.iter().map(|p| local.to(p[0], p[1])).collect();
            let segments = segments(&points);
            for segment in &segments {
                let pieces = (segment.length / PAINT_SPACING).ceil().max(1.0) as u32;
                let half = left(segment.direction).map(|v| v * CENTRELINE_WIDTH / 2.0);
                for i in 0..pieces {
                    let t0 = segment.length * f64::from(i) / f64::from(pieces);
                    let t1 = segment.length * f64::from(i + 1) / f64::from(pieces);
                    let a = along(segment.start, segment.direction, t0);
                    let b = along(segment.start, segment.direction, t1);
                    // Half the line's width more, so that its corners keep the gap too.
                    let gap = PAINT_RUNWAY_GAP + CENTRELINE_WIDTH / 2.0;
                    let (a, b) = match (runways.near(a, gap), runways.near(b, gap)) {
                        (true, true) => continue,
                        (false, false) => (a, b),
                        (false, true) => (a, runways.edge(a, b, gap)),
                        (true, false) => (runways.edge(b, a, gap), b),
                    };
                    plan.quads.push(
                        [
                            along(a, half, 1.0),
                            along(a, half, -1.0),
                            along(b, half, 1.0),
                            along(b, half, -1.0),
                        ]
                        .map(|p| local.geodetic(p)),
                    );
                }
            }
            let offset = taxiway.width_m / 2.0 + EDGE_SETBACK;
            for side in [1.0, -1.0] {
                for p in edge_candidates(&segments, side, offset) {
                    edge_light(p, &mut plan);
                }
            }
        }
        // The asphalt under it all: each taxiway's strip, each apron's area.
        let mut pavement = Vec::new();
        for taxiway in layout.taxiways() {
            let points: Vec<Point> = taxiway.points.iter().map(|p| local.to(p[0], p[1])).collect();
            taxiway_pavement(&points, taxiway.width_m, &mut pavement);
        }
        for apron in layout.aprons() {
            let rings: Vec<Vec<Point>> =
                apron.rings.iter().map(|r| r.iter().map(|p| local.to(p[0], p[1])).collect()).collect();
            apron_pavement(&rings, &mut pavement);
        }
        plan.pavement = pavement.into_iter().map(|t| t.map(|p| local.geodetic(p))).collect();
        // Apron edges: each ring's off-pavement side is outside an outer ring and inside a hole,
        // which its winding gives. Floodlight masts stand along them too, where clear of the
        // runways and taxiways.
        let centrelines: Vec<Vec<Point>> = layout
            .taxiways()
            .iter()
            .map(|t| t.points.iter().map(|p| local.to(p[0], p[1])).collect())
            .collect();
        let off_taxiways = |p: Point| {
            centrelines
                .iter()
                .flat_map(|line| line.windows(2))
                .map(|w| segment_distance(p, w[0], w[1]))
                .fold(f64::INFINITY, f64::min)
        };
        let kept_clear = structures(airport, &local, MAST_STRUCTURE_CLEARANCE);
        let mut masts: Vec<Point> = Vec::new();
        for apron in layout.aprons() {
            for (index, ring) in apron.rings.iter().enumerate() {
                let points: Vec<Point> = ring.iter().map(|p| local.to(p[0], p[1])).collect();
                let anticlockwise = signed_area(&points) > 0.0;
                let side = if (index == 0) == anticlockwise { -1.0 } else { 1.0 };
                let segments = segments(&points);
                if paint {
                    for p in edge_candidates(&segments, side, EDGE_SETBACK) {
                        edge_light(p, &mut plan);
                    }
                }
                if !bake {
                    continue;
                }
                // Each place off the pavement, or where a building stands there, the same place on the
                // pavement just inside its edge, at the building's face, as terminals have theirs.
                let outside = spaced(&segments, side, MAST_SETBACK, MAST_SPACING);
                let inside = spaced(&segments, -side, MAST_SETBACK, MAST_SPACING);
                for (out, on) in outside.into_iter().zip(inside) {
                    let clear = |p: Point, paved: bool| {
                        let (lat, lon) = local.geodetic(p);
                        layout.paved(lat, lon) == paved
                            && runways.distance(p) >= MAST_RUNWAY_CLEARANCE
                            && off_taxiways(p) >= MAST_TAXIWAY_CLEARANCE
                            && !kept_clear.iter().any(|quad| in_quad(p, quad))
                            && !masts.iter().any(|&q| length(sub(p, q)) < 0.6 * MAST_SPACING)
                    };
                    let built = kept_clear.iter().any(|quad| in_quad(out, quad));
                    let Some(p) = [(out, false), (on, true)]
                        .into_iter()
                        .find(|&(p, paved)| (paved == built) && clear(p, paved))
                        .map(|(p, _)| p)
                    else {
                        continue;
                    };
                    masts.push(p);
                    plan.masts.push(local.geodetic(p));
                }
            }
        }
        if !bake {
            return plan;
        }
        // The rotating beacon, on the kit's tower.
        plan.beacon = tower(airport, &local).map(|(head, quad)| {
            let middle = quad.iter().fold([0.0, 0.0], |c, p| [c[0] + p[0] / 4.0, c[1] + p[1] / 4.0]);
            let ground = [quad[0], quad[1], quad[2], quad[3], middle].map(|p| local.geodetic(p));
            Beacon { head: local.geodetic(head), ground }
        });
        // Floodlights on the kit's larger buildings, along the face that looks most towards the
        // nearest runway.
        for quad in structures(airport, &local, 0.0) {
            let centre = quad.iter().fold([0.0, 0.0], |c, p| [c[0] + p[0] / 4.0, c[1] + p[1] / 4.0]);
            let area = 0.5
                * (0..4)
                    .map(|i| quad[i][0] * quad[(i + 1) % 4][1] - quad[(i + 1) % 4][0] * quad[i][1])
                    .sum::<f64>()
                    .abs();
            if area < FACADE_MIN_M2 {
                continue;
            }
            let towards = runways
                .0
                .iter()
                .map(|&(a, b, _)| {
                    let ab = sub(b, a);
                    let t = (((centre[0] - a[0]) * ab[0] + (centre[1] - a[1]) * ab[1])
                        / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-9))
                    .clamp(0.0, 1.0);
                    sub(along(a, ab, t), centre)
                })
                .min_by(|p, q| length(*p).total_cmp(&length(*q)));
            let Some(towards) = towards else { continue };
            let towards = towards.map(|v| v / length(towards).max(1e-9));
            let face = (0..4).map(|i| (quad[i], quad[(i + 1) % 4])).max_by(|&(a, b), &(c, d)| {
                let out = |a: Point, b: Point| {
                    let mid = along(a, sub(b, a), 0.5);
                    let o = sub(mid, centre);
                    (o[0] * towards[0] + o[1] * towards[1]) / length(o).max(1e-9)
                };
                out(a, b).total_cmp(&out(c, d))
            });
            let Some((a, b)) = face else { continue };
            let mid = along(a, sub(b, a), 0.5);
            let out = sub(mid, centre).map(|v| v / length(sub(mid, centre)).max(1e-9));
            let width = length(sub(b, a));
            let lamps = (width / FACADE_SPACING).floor().max(1.0);
            for i in 0..lamps as u32 {
                let t = (f64::from(i) + 0.5) / lamps;
                let p = along(along(a, sub(b, a), t), out, FACADE_OUT);
                plan.facades.push(local.geodetic(p));
            }
        }
        match super::markings::markings(&airport.icao) {
            Ok(markings) => {
                for line in &markings.holds {
                    let points: Vec<Point> = line.iter().map(|p| local.to(p[0], p[1])).collect();
                    plan.hold_marking(&points, &runways, layout, &local);
                }
                for line in &markings.guides {
                    let points: Vec<Point> = line.iter().map(|p| local.to(p[0], p[1])).collect();
                    plan.guide_line(&points, layout, &local);
                }
            }
            Err(error) => log::warn!("{}: mapped markings not drawn: {error}", airport.icao),
        }
        plan
    }

    /// A taxilane or a stand's lead-in line: one 6 in yellow line, like a taxiway centreline,
    /// painted only where it lies on pavement.
    fn guide_line(&mut self, line: &[Point], layout: &PavementLayout, local: &Local) {
        for segment in segments(line) {
            let half = left(segment.direction).map(|v| v * CENTRELINE_WIDTH / 2.0);
            let pieces = (segment.length / GUIDE_PIECE).ceil().max(1.0) as u32;
            for i in 0..pieces {
                let t0 = segment.length * f64::from(i) / f64::from(pieces);
                let t1 = segment.length * f64::from(i + 1) / f64::from(pieces);
                let (a, b) = (
                    along(segment.start, segment.direction, t0),
                    along(segment.start, segment.direction, t1),
                );
                let (lat, lon) = local.geodetic(along(a, sub(b, a), 0.5));
                if !layout.paved(lat, lon) {
                    continue;
                }
                self.guides.push(
                    [along(a, half, 1.0), along(a, half, -1.0), along(b, half, 1.0), along(b, half, -1.0)]
                        .map(|p| local.geodetic(p)),
                );
            }
        }
    }

    /// The FAA runway holding position marking along `line`: four 6 in yellow lines 6 in apart,
    /// the two solid ones on the holding side and the two dashed ones (3 ft dashes and gaps) on
    /// the runway's, centred on the line and painted only where it crosses pavement.
    fn hold_marking(&mut self, line: &[Point], runways: &Runways, layout: &PavementLayout, local: &Local) {
        let segments = segments(line);
        let Some(middle) = segments.get(segments.len() / 2) else { return };
        // Which side of the line the runway is on, from its middle segment.
        let centre = along(middle.start, middle.direction, 0.5 * middle.length);
        let n = left(middle.direction);
        let towards_runway =
            if runways.distance(along(centre, n, 1.0)) < runways.distance(along(centre, n, -1.0)) {
                1.0
            } else {
                -1.0
            };
        let mut s0 = 0.0;
        for segment in &segments {
            let n = left(segment.direction);
            let pieces = (segment.length / HOLD_DASH).ceil().max(1.0) as u32;
            for i in 0..pieces {
                let t0 = segment.length * f64::from(i) / f64::from(pieces);
                let t1 = segment.length * f64::from(i + 1) / f64::from(pieces);
                let (a, b) = (
                    along(segment.start, segment.direction, t0),
                    along(segment.start, segment.direction, t1),
                );
                let (lat, lon) = local.geodetic(along(a, sub(b, a), 0.5));
                if !layout.paved(lat, lon) {
                    continue;
                }
                let dash_on = ((s0 + 0.5 * (t0 + t1)) / HOLD_DASH).floor() as i64 % 2 == 0;
                for (offset, dashed) in HOLD_LINES {
                    if dashed && !dash_on {
                        continue;
                    }
                    let o = offset * if dashed { towards_runway } else { -towards_runway };
                    let corner =
                        |p: Point, side: f64| local.geodetic(along(p, n, o + side * CENTRELINE_WIDTH / 2.0));
                    self.holds
                        .push(([corner(a, 1.0), corner(a, -1.0), corner(b, 1.0), corner(b, -1.0)], dashed));
                }
            }
            s0 += segment.length;
        }
    }
}

impl Geometry {
    /// Lays `plan`'s paint and lights on `surface`, at `elevation` over the geoid where it has no
    /// height yet.
    pub(super) fn lay_taxiways(&mut self, plan: &TaxiwayPlan, surface: &dyn TerrainSampler, elevation: f64) {
        // The triangles share their corners, split from one another: each corner is laid once.
        let mut laid: HashMap<[u64; 2], (DVec3, DVec3)> = HashMap::new();
        for triangle in &plan.pavement {
            let [a, b, c] = triangle.map(|(lat, lon)| {
                *laid
                    .entry([lat.to_bits(), lon.to_bits()])
                    .or_insert_with(|| on_surface(surface, lat, lon, TAXIWAY_ASPHALT_LIFT, elevation))
            });
            let base = self.vertex(a, Paint::None);
            self.vertex(b, Paint::None);
            self.vertex(c, Paint::None);
            self.indices.extend([base, base + 1, base + 2]);
        }
        for quad in &plan.quads {
            let [a, b, c, d] = quad.map(|(lat, lon)| on_surface(surface, lat, lon, PAINT_LIFT, elevation));
            let base = self.vertex(a, Paint::Yellow);
            self.vertex(b, Paint::Yellow);
            self.vertex(c, Paint::Yellow);
            self.vertex(d, Paint::Yellow);
            self.indices.extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
        }
        for quad in plan.holds.iter().map(|(quad, _)| quad).chain(&plan.guides) {
            let [a, b, c, d] = quad.map(|(lat, lon)| on_surface(surface, lat, lon, PAINT_LIFT, elevation));
            let base = self.vertex(a, Paint::Yellow);
            self.vertex(b, Paint::Yellow);
            self.vertex(c, Paint::Yellow);
            self.vertex(d, Paint::Yellow);
            self.indices.extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
        }
        for &(lat, lon) in &plan.masts {
            let (foot, _) = on_surface(surface, lat, lon, 0.0, elevation);
            self.floods.push(super::FloodMast { foot, height: MAST_HEIGHT, lumens: MAST_LUMENS });
        }
        if let Some(Beacon { head: (lat, lon), ground }) = plan.beacon {
            // As the kit stands its structures: on the lowest ground under them.
            let base = ground
                .iter()
                .map(|&(lat, lon)| ground_height(surface, lat, lon, elevation))
                .fold(f64::INFINITY, f64::min);
            let ecef = DVec3::from(to_ecef(lat, lon, base + BEACON_HEIGHT));
            for (green, colour, intensity_cd) in
                [(false, super::WHITE, BEACON_WHITE_CD), (true, super::GREEN, BEACON_GREEN_CD)]
            {
                self.lights.push(Light {
                    ecef,
                    colour,
                    size: BEACON_LENS,
                    intensity_cd,
                    kind: LightKind::Beacon(green),
                    aim: None,
                    strip: None,
                });
            }
        }
        for &(lat, lon) in &plan.facades {
            let (foot, _) = on_surface(surface, lat, lon, 0.0, elevation);
            self.floods.push(super::FloodMast { foot, height: FACADE_HEIGHT, lumens: FACADE_LUMENS });
        }
        let (size, intensity_cd) = EDGE_LAMP;
        for &(lat, lon) in &plan.lights {
            let (ecef, _) = on_surface(surface, lat, lon, EDGE_LIFT, elevation);
            self.lights.push(Light {
                ecef,
                colour: BLUE,
                size,
                intensity_cd,
                kind: LightKind::TaxiwayEdge,
                aim: None,
                strip: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec3;
    use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSurface};
    use vfs_world::airports::find_airport;

    use super::*;

    /// Level ground everywhere, as the runway tests use.
    #[derive(Debug)]
    struct Flat;

    impl TerrainSampler for Flat {
        fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
            TerrainSample {
                height_ellipsoid: 1_950.0,
                height_msl: 1_950.0,
                normal: [0.0, 0.0, 1.0],
                friction: 0.42,
                surface: TerrainSurface::Grass,
                quality: TerrainQuality::Dem,
                tile_key: String::new(),
                patch_hash: String::new(),
            }
        }
        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }
        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            true
        }
    }

    struct Kjac {
        layout: PavementLayout,
        geometry: Geometry,
        local: Local,
        runways: Runways,
        /// Each taxiway's centreline in the local plane, and its width.
        centrelines: Vec<(Vec<Point>, f64)>,
        /// Every apron ring in the local plane: outer rings and holes.
        rings: Vec<Vec<Point>>,
    }

    fn kjac() -> Kjac {
        let airport = find_airport("KJAC").unwrap();
        let layout = PavementLayout::for_airport(&airport).unwrap().unwrap();
        let geometry = Geometry::build(&airport, Some("19"), &Flat);
        let local = Local::new(&airport);
        let runways = Runways::new(&airport, &local);
        let centrelines = layout
            .taxiways()
            .iter()
            .map(|t| (t.points.iter().map(|p| local.to(p[0], p[1])).collect(), t.width_m))
            .collect();
        let rings = layout
            .aprons()
            .iter()
            .flat_map(|a| &a.rings)
            .map(|r| r.iter().map(|p| local.to(p[0], p[1])).collect())
            .collect();
        Kjac { layout, geometry, local, runways, centrelines, rings }
    }

    impl Kjac {
        fn at(&self, ecef: DVec3) -> Point {
            let at = vfs_core::geodesy::from_ecef(ecef.to_array());
            self.local.to(at.lat, at.lon)
        }
        /// Distance from `p` to the nearest taxiway centreline.
        fn off_centreline(&self, p: Point) -> f64 {
            self.centrelines
                .iter()
                .flat_map(|(points, _)| points.windows(2).map(|s| segment_distance(p, s[0], s[1])))
                .fold(f64::INFINITY, f64::min)
        }
        /// How far `p` is outside the nearest taxiway's edge.
        fn outside_edge(&self, p: Point) -> f64 {
            self.centrelines
                .iter()
                .flat_map(|(points, width)| {
                    points.windows(2).map(move |s| segment_distance(p, s[0], s[1]) - width / 2.0)
                })
                .fold(f64::INFINITY, f64::min)
        }
        /// Distance from `p` to the nearest apron edge.
        fn off_apron_edge(&self, p: Point) -> f64 {
            self.rings
                .iter()
                .flat_map(|r| r.windows(2).map(move |s| segment_distance(p, s[0], s[1])))
                .fold(f64::INFINITY, f64::min)
        }
        fn edge_lights(&self) -> Vec<Point> {
            let edge = self.geometry.lights.iter().filter(|l| l.kind == LightKind::TaxiwayEdge);
            edge.map(|l| self.at(l.ecef)).collect()
        }
        fn paved(&self, p: Point) -> bool {
            let (lat, lon) = self.local.geodetic(p);
            self.layout.paved(lat, lon)
        }
        /// Distance from `p` to the nearest runway edge, negative on a runway.
        fn beyond_runway(&self, p: Point) -> f64 {
            self.runways
                .0
                .iter()
                .map(|&(a, b, half)| segment_distance(p, a, b) - half)
                .fold(f64::INFINITY, f64::min)
        }
    }

    /// Floodlight masts line the aprons' edges off the pavement, out of the runways' transitional
    /// surfaces and the taxiways' object free areas, about a spacing apart.
    #[test]
    fn floodlight_masts_line_the_aprons_clear_of_the_runway_and_taxiways() {
        let k = kjac();
        let masts: Vec<Point> =
            k.geometry.floods.iter().filter(|m| m.lumens == MAST_LUMENS).map(|m| k.at(m.foot)).collect();
        eprintln!("{} floodlight masts at KJAC", masts.len());
        assert!(masts.len() >= 4, "{} masts", masts.len());
        for &p in &masts {
            assert!(k.runways.distance(p) >= MAST_RUNWAY_CLEARANCE, "{p:?} by a runway");
            assert!(k.off_centreline(p) >= MAST_TAXIWAY_CLEARANCE, "{p:?} by a taxiway");
            assert!(k.off_apron_edge(p) <= MAST_SETBACK + 0.5, "{p:?} away from the aprons' edges");
        }
        for (i, &p) in masts.iter().enumerate() {
            for &q in &masts[i + 1..] {
                assert!(length(sub(p, q)) >= 0.6 * MAST_SPACING, "masts {p:?} and {q:?} too close");
            }
        }
        assert!(
            k.geometry.floods.iter().filter(|m| m.lumens == MAST_LUMENS).all(|m| m.height == MAST_HEIGHT)
        );
        // None stands in or within 5 m of one of the building kit's structures, which a mast 3 m
        // off the apron by the terminal did. Off the pavement, but where a building stands there:
        // then just inside the pavement, at its face, as the terminal's do.
        let airport = find_airport("KJAC").unwrap();
        let footprints = crate::kit::Layout::kjac().unwrap().structure_footprints(&airport, 5.0).unwrap();
        assert!(footprints.len() > 3);
        let quads: Vec<[Point; 4]> =
            footprints.iter().map(|f| f.corners.map(|(lat, lon)| k.local.to(lat, lon))).collect();
        let off_structures = |p: Point| {
            quads
                .iter()
                .flat_map(|q| (0..4).map(move |i| segment_distance(p, q[i], q[(i + 1) % 4])))
                .fold(f64::INFINITY, f64::min)
        };
        for &p in &masts {
            for (quad, f) in quads.iter().zip(&footprints) {
                assert!(!in_quad(p, quad), "mast {p:?} stands in {}", f.id);
            }
            if k.paved(p) {
                assert!(off_structures(p) < 15.0, "mast {p:?} on the pavement away from a building");
            }
        }
        assert!(masts.iter().any(|&p| k.paved(p)), "none at the terminal's face");
    }

    /// Asphalt lies under every taxiway's centreline and fills every apron, in triangles no longer
    /// than PAVEMENT_EDGE on a side, so it follows the ground.
    #[test]
    fn asphalt_covers_the_taxiways_and_fills_the_aprons() {
        let k = kjac();
        let airport = find_airport("KJAC").unwrap();
        let plan = TaxiwayPlan::for_airport(&airport);
        let triangles: Vec<[Point; 3]> =
            plan.pavement.iter().map(|t| t.map(|(lat, lon)| k.local.to(lat, lon))).collect();
        assert!(triangles.len() > 1000, "{} triangles", triangles.len());
        let edge = triangles
            .iter()
            .flat_map(|t| (0..3).map(move |i| length(sub(t[(i + 1) % 3], t[i]))))
            .fold(0.0_f64, f64::max);
        assert!(edge <= PAVEMENT_EDGE + 1e-6, "an edge {edge:.1} m long");
        let inside = |p: Point| {
            triangles.iter().any(|t| {
                let side = |a: Point, b: Point| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
                let s = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
                s.iter().all(|&v| v >= -1e-9) || s.iter().all(|&v| v <= 1e-9)
            })
        };
        let mut checked = 0;
        for (points, _) in &k.centrelines {
            for w in points.windows(2) {
                for t in [0.0, 0.25, 0.5, 0.75] {
                    assert!(inside(along(w[0], sub(w[1], w[0]), t)), "a centreline point off the asphalt");
                    checked += 1;
                }
            }
        }
        assert!(checked > 100);
        // Each apron's triangles add up to its area, its holes left out.
        let area = |t: &[Point; 3]| {
            0.5 * ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1]))
                .abs()
        };
        for apron in k.layout.aprons() {
            let rings: Vec<Vec<Point>> =
                apron.rings.iter().map(|r| r.iter().map(|p| k.local.to(p[0], p[1])).collect()).collect();
            let expected = 0.5 * signed_area(&rings[0]).abs()
                - rings[1..].iter().map(|r| 0.5 * signed_area(r).abs()).sum::<f64>();
            let mut own = Vec::new();
            apron_pavement(&rings, &mut own);
            let got: f64 = own.iter().map(area).sum();
            assert!((got - expected).abs() < 0.001 * expected, "{got:.0} m² against {expected:.0} m²");
        }
    }

    /// Each taxiway segment's strip of asphalt shares its seams: every edge of its triangles is
    /// shared by exactly two of them, with the same corners to the bit, or lies along one side of
    /// the strip's rim. Two triangles that split an edge from its two ends must put its midpoint
    /// on the same bits, or the trip through radians can open a sliver there, and where it lies
    /// depends on the maths library's last bits (docs/design/m8-taxiway-seams.md).
    #[test]
    fn taxiway_strips_share_their_seams() {
        let k = kjac();
        let key = |v: Point| [v[0].to_bits(), v[1].to_bits()];
        let (mut strips, mut open) = (0, Vec::new());
        for (taxiway, (points, width)) in k.centrelines.iter().enumerate() {
            for (segment, w) in points.windows(2).enumerate() {
                let (p, q) = (w[0], w[1]);
                let d = sub(q, p);
                let l = length(d);
                if l <= 0.0 {
                    continue;
                }
                strips += 1;
                let n = left(d.map(|v| v / l)).map(|v| v * width / 2.0);
                let rim = [along(p, n, 1.0), along(p, n, -1.0), along(q, n, -1.0), along(q, n, 1.0)];
                // The strip's triangles come first, then each end's round joint.
                let (mut all, mut ends) = (Vec::new(), Vec::new());
                taxiway_pavement(&[p, q], *width, &mut all);
                taxiway_pavement(&[p], *width, &mut ends);
                taxiway_pavement(&[q], *width, &mut ends);
                let strip = &all[..all.len() - ends.len()];
                let mut edges: HashMap<[[u64; 2]; 2], (u32, Point, Point)> = HashMap::new();
                for t in strip {
                    for i in 0..3 {
                        let (a, b) = (t[i], t[(i + 1) % 3]);
                        let (ka, kb) = (key(a), key(b));
                        edges.entry(if ka < kb { [ka, kb] } else { [kb, ka] }).or_insert((0, a, b)).0 += 1;
                    }
                }
                let on_rim = |a: Point, b: Point| {
                    (0..4).any(|i| {
                        let (r0, r1) = (rim[i], rim[(i + 1) % 4]);
                        segment_distance(a, r0, r1) < 1e-9 && segment_distance(b, r0, r1) < 1e-9
                    })
                };
                let unshared = edges
                    .values()
                    .filter(|&&(count, a, b)| count > 2 || (count == 1 && !on_rim(a, b)))
                    .count();
                if unshared > 0 {
                    open.push((taxiway, segment, unshared));
                }
            }
        }
        assert!(strips > 200, "{strips} strips");
        assert!(open.is_empty(), "{} of {strips} strips have unshared seams: {open:?}", open.len());
    }

    /// The rotating beacon's white and green lenses are on the kit's tower and fire station, at its
    /// model's beacon head: 17.05 m up, 2 m along its x and 13 m along its z from its middle.
    #[test]
    fn the_beacon_is_on_the_towers_head() {
        let k = kjac();
        let airport = find_airport("KJAC").unwrap();
        let beacons: Vec<&Light> =
            k.geometry.lights.iter().filter(|l| matches!(l.kind, LightKind::Beacon(_))).collect();
        assert_eq!(beacons.len(), 2);
        assert!(beacons[0].ecef == beacons[1].ecef);
        let quad = crate::kit::Layout::kjac()
            .unwrap()
            .structure_footprints(&airport, 0.0)
            .unwrap()
            .into_iter()
            .find(|f| f.id == "kjac_tower_arff")
            .unwrap()
            .corners
            .map(|(lat, lon)| k.local.to(lat, lon));
        let head = k.at(beacons[0].ecef);
        assert!(in_quad(head, &quad));
        let distance = |a: Point, b: Point| (a[0] - b[0]).hypot(a[1] - b[1]);
        let middle = quad.iter().fold([0.0, 0.0], |c, p| [c[0] + p[0] / 4.0, c[1] + p[1] / 4.0]);
        let off = distance(head, middle);
        assert!((off - 2f64.hypot(13.0)).abs() < 0.05, "{off}");
        // Nearer the footprint's +z end (corners 2 and 3) than its -z end.
        assert!(distance(head, quad[3]) < distance(head, quad[0]));
        assert!(distance(head, quad[2]) < distance(head, quad[3]), "on the +x side");
        let height = vfs_core::geodesy::from_ecef(beacons[0].ecef.to_array()).altitude;
        assert!((height - (1_950.0 + BEACON_HEIGHT)).abs() < 0.01, "{height}");
    }

    /// The kit's larger buildings carry floodlights on the face towards the runway: three along
    /// the terminal's 136 m, each 1.5 m off its wall and nearer the runway than its middle.
    #[test]
    fn the_terminal_and_hangars_light_the_apron_in_front_of_them() {
        let k = kjac();
        let airport = find_airport("KJAC").unwrap();
        let facades: Vec<Point> = k
            .geometry
            .floods
            .iter()
            .filter(|f| f.height == FACADE_HEIGHT && f.lumens == FACADE_LUMENS)
            .map(|f| k.at(f.foot))
            .collect();
        let footprints = crate::kit::Layout::kjac().unwrap().structure_footprints(&airport, 0.0).unwrap();
        let terminal = footprints.iter().find(|f| f.id == "kjac_terminal").unwrap();
        let quad = terminal.corners.map(|(lat, lon)| k.local.to(lat, lon));
        let centre = quad.iter().fold([0.0, 0.0], |c, p| [c[0] + p[0] / 4.0, c[1] + p[1] / 4.0]);
        let off_wall = |p: Point| {
            (0..4).map(|i| segment_distance(p, quad[i], quad[(i + 1) % 4])).fold(f64::INFINITY, f64::min)
        };
        let at_terminal: Vec<Point> = facades.iter().copied().filter(|&p| off_wall(p) < 3.0).collect();
        eprintln!("{} facade floodlights, {} on the terminal", facades.len(), at_terminal.len());
        assert_eq!(at_terminal.len(), 3, "{at_terminal:?}");
        for p in at_terminal {
            assert!((off_wall(p) - 1.5).abs() < 0.05, "{p:?} {} m off the wall", off_wall(p));
            assert!(!in_quad(p, &quad));
            assert!(k.runways.distance(p) < k.runways.distance(centre), "{p:?} on the terminal's far side");
        }
        assert!(facades.len() > 3);
    }

    /// Whether a light stands within `MERGE`, by squares and by looking at every one, over points close
    /// together on both sides of zero and exactly `MERGE` apart.
    #[test]
    fn lights_near_a_point_are_found_by_squares_as_by_looking_at_all() {
        let (mut squares, mut all, mut merged) = (Apart::default(), Vec::<Point>::new(), 0);
        for i in 0..6000_u32 {
            let v = |by: u32| f64::from(i.wrapping_mul(by) % 1601) / 4.0 - 200.0;
            let p = if i % 3 == 0 { [v(7919), v(104_729)] } else { [v(31) - v(31) % MERGE, v(577)] };
            let near = all.iter().any(|&q| length(sub(p, q)) < MERGE);
            assert_eq!(squares.near(p), near, "{p:?}");
            if near {
                merged += 1;
            } else {
                squares.push(p);
                all.push(p);
            }
        }
        assert!(all.len() > 500 && merged > 500, "{} kept, {merged} merged", all.len());
    }

    /// Blue lights stand just outside every taxiway's edge, never on pavement or by a runway, and
    /// every unpaved stretch of edge away from the runways has one within a spacing.
    #[test]
    fn blue_edge_lights_line_each_taxiway_off_the_pavement_and_clear_of_the_runway() {
        let k = kjac();
        let edge: Vec<&Light> =
            k.geometry.lights.iter().filter(|l| l.kind == LightKind::TaxiwayEdge).collect();
        assert!(edge.iter().all(|l| l.colour == BLUE));
        let lights: Vec<Point> = edge.iter().map(|l| k.at(l.ecef)).collect();
        assert!(lights.len() > 150, "{} taxiway edge lights", lights.len());
        for &p in &lights {
            assert!(!k.paved(p), "{p:?} is on pavement");
            assert!(k.beyond_runway(p) > RUNWAY_CLEARANCE - 1e-3, "{p:?} is by a runway");
            // Beside a taxiway's edge, or an apron's.
            let out = k.outside_edge(p);
            let apron = k.off_apron_edge(p);
            assert!(
                (out > 0.0 && out <= EDGE_SETBACK + 1e-3) || apron <= EDGE_SETBACK + 1e-3,
                "{p:?} is {out} m outside the nearest taxiway edge and {apron} m from an apron edge"
            );
        }
        for (i, &p) in lights.iter().enumerate() {
            assert!(lights[i + 1..].iter().all(|&q| length(sub(p, q)) >= MERGE));
        }
        let mut checked = 0;
        for (points, width) in &k.centrelines {
            for segment in segments(points) {
                let steps = (segment.length / 5.0).ceil().max(1.0) as u32;
                for side in [1.0, -1.0] {
                    for i in 0..=steps {
                        let t = segment.length * f64::from(i) / f64::from(steps);
                        let p = along(
                            along(segment.start, segment.direction, t),
                            left(segment.direction),
                            side * (width / 2.0 + EDGE_SETBACK),
                        );
                        if k.paved(p) || k.runways.near(p, RUNWAY_CLEARANCE) {
                            continue;
                        }
                        let gap = lights.iter().map(|&q| length(sub(p, q))).fold(f64::INFINITY, f64::min);
                        assert!(gap <= EDGE_SPACING + MERGE, "{p:?}: nearest light {gap} m away");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 1_000, "{checked} edge points checked");
    }

    /// Blue lights line the aprons' edges too: outside the main apron and the de-icing pad and
    /// inside the main apron's hole, every unpaved stretch away from the runways within a spacing
    /// of one.
    #[test]
    fn blue_edge_lights_also_line_the_apron_edges() {
        let k = kjac();
        let lights = k.edge_lights();
        let by_aprons = lights.iter().filter(|&&p| k.off_apron_edge(p) <= EDGE_SETBACK + 1e-3).count();
        assert!(by_aprons > 30, "{by_aprons} lights by the apron edges");
        let mut checked = 0;
        for ring in &k.rings {
            for segment in segments(ring) {
                let steps = (segment.length / 5.0).ceil().max(1.0) as u32;
                for side in [1.0, -1.0] {
                    for i in 0..=steps {
                        let t = segment.length * f64::from(i) / f64::from(steps);
                        let p = along(
                            along(segment.start, segment.direction, t),
                            left(segment.direction),
                            side * EDGE_SETBACK,
                        );
                        if k.paved(p) || k.runways.near(p, RUNWAY_CLEARANCE) {
                            continue;
                        }
                        let gap = lights.iter().map(|&q| length(sub(p, q))).fold(f64::INFINITY, f64::min);
                        assert!(gap <= EDGE_SPACING + MERGE, "{p:?}: nearest light {gap} m away");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 200, "{checked} apron edge points checked");
        // The hole in the main apron has its own ring of lights.
        let hole = &k.rings[1];
        let inside = |p: Point| {
            hole.windows(2).fold(false, |odd, e| {
                let (a, b) = (e[0], e[1]);
                odd != ((a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]))
            })
        };
        assert!(lights.iter().any(|&p| inside(p)), "no light inside the apron's hole");
    }

    /// The yellow centreline is 15 cm wide on each taxiway's centreline and stops a metre short
    /// of the runway, where the runway's own paint is.
    #[test]
    fn yellow_centrelines_follow_each_taxiway_and_stop_short_of_the_runway() {
        let k = kjac();
        let yellow: Vec<Point> = k
            .geometry
            .vertices
            .iter()
            .filter(|v| v.paint == Paint::Yellow.value())
            .map(|v| k.at(k.geometry.anchor + DVec3::from(v.position.map(f64::from))))
            .collect();
        assert!(yellow.len() > 1_000, "{} yellow vertices", yellow.len());
        // The holding position markings and apron guide lines are yellow too; this is about the
        // centrelines.
        let markings = super::super::markings::markings("KJAC").unwrap();
        let holds: Vec<Vec<Point>> = markings
            .holds
            .iter()
            .chain(&markings.guides)
            .map(|line| line.iter().map(|p| k.local.to(p[0], p[1])).collect())
            .collect();
        let on_hold =
            |p: Point| holds.iter().any(|h| h.windows(2).any(|s| segment_distance(p, s[0], s[1]) < 0.7));
        let yellow: Vec<Point> = yellow.into_iter().filter(|&p| !on_hold(p)).collect();
        for &p in &yellow {
            let off = k.off_centreline(p);
            assert!(off <= CENTRELINE_WIDTH / 2.0 + 1e-3, "{p:?} is {off} m off the centreline");
            assert!(k.beyond_runway(p) > PAINT_RUNWAY_GAP - 0.01, "{p:?} is on the runway");
        }
        // Centrelines that reach the runway end at the gap, not a whole paint piece short of it.
        let closest = yellow.iter().map(|&p| k.beyond_runway(p)).fold(f64::INFINITY, f64::min);
        assert!((closest - PAINT_RUNWAY_GAP).abs() < 0.1, "the nearest yellow is {closest} m from a runway");
    }

    /// Each of KJAC's four mapped holding positions gets the FAA marking across its taxiway: its
    /// dashed lines nearer the runway than its solid ones, all within half a metre of the mapped
    /// line, and only on pavement.
    #[test]
    fn runway_holding_positions_are_marked_dashed_side_towards_the_runway() {
        let airport = find_airport("KJAC").unwrap();
        let layout = PavementLayout::for_airport(&airport).unwrap().unwrap();
        let plan = TaxiwayPlan::new(&airport, &layout);
        let local = Local::new(&airport);
        let runways = Runways::new(&airport, &local);
        let lines: Vec<Vec<Point>> = super::super::markings::markings("KJAC")
            .unwrap()
            .holds
            .iter()
            .map(|line| line.iter().map(|p| local.to(p[0], p[1])).collect())
            .collect();
        let centre = |quad: &[(f64, f64); 4]| {
            let points = quad.map(|(lat, lon)| local.to(lat, lon));
            [0.25 * points.iter().map(|p| p[0]).sum::<f64>(), 0.25 * points.iter().map(|p| p[1]).sum::<f64>()]
        };
        for line in &lines {
            let off = |p: Point| {
                line.windows(2).map(|s| segment_distance(p, s[0], s[1])).fold(f64::INFINITY, f64::min)
            };
            let near: Vec<(Point, bool)> = plan
                .holds
                .iter()
                .map(|(q, dashed)| (centre(q), *dashed))
                .filter(|(c, _)| off(*c) < 0.6)
                .collect();
            let mean = |dashed: bool| {
                let d: Vec<f64> =
                    near.iter().filter(|(_, x)| *x == dashed).map(|(c, _)| runways.distance(*c)).collect();
                assert!(d.len() >= 10, "{} {} quads", d.len(), if dashed { "dashed" } else { "solid" });
                d.iter().sum::<f64>() / d.len() as f64
            };
            assert!(mean(true) < mean(false) - 0.3, "dashes not on the runway side");
        }
        for (quad, _) in &plan.holds {
            let c = centre(quad);
            let (lat, lon) = local.geodetic(c);
            assert!(lines.iter().any(|line| line.windows(2).any(|s| segment_distance(c, s[0], s[1]) < 0.6)));
            // On pavement, give or take the line's own half width at a corridor's edge.
            assert!(layout.paved(lat, lon) || k_edge(&layout, &local, c), "{c:?} is off the pavement");
        }
    }

    /// KJAC's two taxilanes and eleven stands' lead-in lines are painted, 15 cm wide on their mapped
    /// lines, on the apron.
    #[test]
    fn apron_taxilanes_and_lead_in_lines_are_painted_on_the_pavement() {
        let airport = find_airport("KJAC").unwrap();
        let layout = PavementLayout::for_airport(&airport).unwrap().unwrap();
        let plan = TaxiwayPlan::new(&airport, &layout);
        let local = Local::new(&airport);
        let guides: Vec<Vec<Point>> = super::super::markings::markings("KJAC")
            .unwrap()
            .guides
            .iter()
            .map(|line| line.iter().map(|p| local.to(p[0], p[1])).collect())
            .collect();
        let off = |p: Point, line: &[Point]| {
            line.windows(2).map(|s| segment_distance(p, s[0], s[1])).fold(f64::INFINITY, f64::min)
        };
        for line in &guides {
            let painted = plan
                .guides
                .iter()
                .filter(|q| q.iter().all(|&(lat, lon)| off(local.to(lat, lon), line) < CENTRELINE_WIDTH))
                .count();
            assert!(painted >= 10, "a guide line has only {painted} pieces painted");
        }
        for quad in &plan.guides {
            for &(lat, lon) in quad {
                let p = local.to(lat, lon);
                let nearest = guides.iter().map(|line| off(p, line)).fold(f64::INFINITY, f64::min);
                assert!(nearest <= CENTRELINE_WIDTH / 2.0 + 1e-3, "{p:?} is {nearest} m off its line");
            }
            let centre = quad.iter().fold([0.0, 0.0], |c, &(lat, lon)| {
                let p = local.to(lat, lon);
                [c[0] + 0.25 * p[0], c[1] + 0.25 * p[1]]
            });
            let (lat, lon) = local.geodetic(centre);
            assert!(layout.paved(lat, lon), "{centre:?} is off the pavement");
        }
    }

    /// Within a metre of paved ground: a quad at a corridor's edge has its centre on either side.
    fn k_edge(layout: &PavementLayout, local: &Local, c: Point) -> bool {
        (0..8).any(|i| {
            let a = f64::from(i) * std::f64::consts::FRAC_PI_4;
            let (lat, lon) = local.geodetic([c[0] + a.cos(), c[1] + a.sin()]);
            layout.paved(lat, lon)
        })
    }

    /// A generated layout's plan (docs/design/m8-pavement.md, "Drawing"), made here from KJAC's
    /// bake: with its paint and lights, the bake's centrelines, edge lights and asphalt, and none of
    /// KJAC's own masts, facades, beacon or mapped markings; without them, its asphalt alone.
    /// Ground that rolls a few metres, counting the heights asked of it.
    #[derive(Debug, Default)]
    struct Counted(std::sync::atomic::AtomicUsize);

    impl TerrainSampler for Counted {
        fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let height = 1_950.0 + 3.0 * (lat * 1e4).sin() + 2.0 * (lon * 1e4).cos();
            TerrainSample { height_ellipsoid: height, height_msl: height, ..Flat.sample(lat, lon) }
        }
        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }
        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            true
        }
    }

    /// The asphalt's triangles are split from one another and share their corners: each corner
    /// is laid once, where laying every triangle's own would put it.
    #[test]
    fn the_asphalt_s_shared_corners_are_laid_once_each_where_they_were() {
        let airport = find_airport("KJAC").unwrap();
        let layout = PavementLayout::for_airport(&airport).unwrap().unwrap();
        let plan = TaxiwayPlan::generated(&airport, &layout, false);
        let ground = Counted::default();
        let mut laid = Geometry::default();
        laid.lay_taxiways(&plan, &ground, airport.elevation);
        let mut each = Geometry::default();
        for triangle in &plan.pavement {
            let [a, b, c] = triangle.map(|(lat, lon)| {
                on_surface(&Counted::default(), lat, lon, TAXIWAY_ASPHALT_LIFT, airport.elevation)
            });
            let base = each.vertex(a, Paint::None);
            each.vertex(b, Paint::None);
            each.vertex(c, Paint::None);
            each.indices.extend([base, base + 1, base + 2]);
        }
        assert_eq!(laid.vertices, each.vertices);
        assert_eq!(laid.indices, each.indices);
        let corners: std::collections::HashSet<[u64; 2]> =
            plan.pavement.iter().flatten().map(|&(lat, lon)| [lat.to_bits(), lon.to_bits()]).collect();
        let asked = ground.0.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(asked, corners.len());
        assert!(2 * asked < plan.pavement.len() * 3, "{asked} heights for {} triangles", plan.pavement.len());
    }

    #[test]
    fn a_generated_layout_draws_its_asphalt_and_its_paint_and_lights_if_chosen() {
        let airport = find_airport("KJAC").unwrap();
        let layout = PavementLayout::for_airport(&airport).unwrap().unwrap();
        let bake = TaxiwayPlan::new(&airport, &layout);
        let kjac_s_own = |p: &TaxiwayPlan| {
            [
                !p.masts.is_empty(),
                !p.facades.is_empty(),
                p.beacon.is_some(),
                !p.holds.is_empty(),
                !p.guides.is_empty(),
            ]
        };
        assert_eq!(kjac_s_own(&bake), [true; 5]);
        let painted = TaxiwayPlan::generated(&airport, &layout, true);
        assert_eq!(painted.quads, bake.quads);
        assert_eq!(painted.lights, bake.lights);
        assert_eq!(painted.pavement, bake.pavement);
        assert_eq!(kjac_s_own(&painted), [false; 5]);
        let asphalt = TaxiwayPlan::generated(&airport, &layout, false);
        assert_eq!(asphalt.pavement, bake.pavement);
        assert!(asphalt.quads.is_empty() && asphalt.lights.is_empty());
        assert_eq!(kjac_s_own(&asphalt), [false; 5]);
        assert!(!asphalt.is_empty());
        // Laid, the asphalt-only plan has no yellow paint and no taxiway edge lights.
        let mut geometry = Geometry::default();
        geometry.lay_taxiways(&asphalt, &Flat, airport.elevation);
        assert!(!geometry.indices.is_empty());
        assert!(geometry.vertices.iter().all(|v| v.paint != Paint::Yellow.value()));
        assert!(geometry.lights.iter().all(|l| l.kind != LightKind::TaxiwayEdge));
    }

    /// An airport without a pavement bake gets no taxiway paint or lights.
    #[test]
    fn an_airport_without_a_bake_has_no_taxiways() {
        let mut airport = find_airport("KJAC").unwrap();
        airport.icao = "XXXX".into();
        let geometry = Geometry::build(&airport, Some("19"), &Flat);
        assert!(geometry.lights.iter().all(|l| l.kind != LightKind::TaxiwayEdge));
        assert!(geometry.vertices.iter().all(|v| v.paint != Paint::Yellow.value()));
    }
}
