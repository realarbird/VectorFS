//! Taxiway paint and lights, from the centrelines of the airport's offline pavement bake.
//!
//! The centrelines are OpenStreetMap ways and the widths are the bake's configured corridor
//! widths, inferred rather than surveyed (`crates/vfs-world/data/pavement/KJAC/README.md`).
//! Hold-short markings are not drawn: the bake does not say where they are.

use vfs_core::types::TerrainSampler;
use vfs_world::airports::{Airport, metres_per_radian};
use vfs_world::pavement::PavementLayout;

use super::{Geometry, Light, LightKind, PAINT_LIFT, PAINT_SPACING, Paint, on_surface, strips};

/// FAA taxiway centreline marking: a continuous 6 in (15 cm) yellow line (AC 150/5340-1).
const CENTRELINE_WIDTH: f64 = 0.15;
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

/// Twice the signed area of a closed ring: positive when it winds anticlockwise (east to north).
fn signed_area(ring: &[Point]) -> f64 {
    ring.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum()
}

/// Where an airport's taxiway paint and edge lights go, worked out once from its pavement bake:
/// all of it that does not depend on the surface they are laid on, so laying them again as tiles
/// stream only samples heights.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TaxiwayPlan {
    /// Each centreline paint quad's corners, geodetic latitude and longitude, radians: both
    /// sides of one end, then both sides of the other.
    quads: Vec<[(f64, f64); 4]>,
    /// Each blue edge light, geodetic latitude and longitude, radians.
    lights: Vec<(f64, f64)>,
}

impl TaxiwayPlan {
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

    /// Yellow centrelines for every taxiway in `layout`, and blue edge lights along every
    /// taxiway and apron edge.
    pub(super) fn new(airport: &Airport, layout: &PavementLayout) -> Self {
        let local = Local::new(airport);
        let runways = Runways::new(airport, &local);
        let mut plan = Self::default();
        let mut lights: Vec<Point> = Vec::new();
        // A blue edge light at `p`, unless it would stand on pavement, by a runway, or within
        // `MERGE` of one already placed.
        let mut edge_light = |p: Point, plan: &mut Self| {
            let (lat, lon) = local.geodetic(p);
            if layout.paved(lat, lon)
                || runways.near(p, RUNWAY_CLEARANCE)
                || lights.iter().any(|&q| length(sub(p, q)) < MERGE)
            {
                return;
            }
            lights.push(p);
            plan.lights.push((lat, lon));
        };
        for taxiway in layout.taxiways() {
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
        // Apron edges: each ring's off-pavement side is outside an outer ring and inside a hole,
        // which its winding gives.
        for apron in layout.aprons() {
            for (index, ring) in apron.rings.iter().enumerate() {
                let points: Vec<Point> = ring.iter().map(|p| local.to(p[0], p[1])).collect();
                let anticlockwise = signed_area(&points) > 0.0;
                let side = if (index == 0) == anticlockwise { -1.0 } else { 1.0 };
                for p in edge_candidates(&segments(&points), side, EDGE_SETBACK) {
                    edge_light(p, &mut plan);
                }
            }
        }
        plan
    }
}

impl Geometry {
    /// Lays `plan`'s paint and lights on `surface`, at `elevation` over the geoid where it has no
    /// height yet.
    pub(super) fn lay_taxiways(&mut self, plan: &TaxiwayPlan, surface: &dyn TerrainSampler, elevation: f64) {
        for quad in &plan.quads {
            let [a, b, c, d] = quad.map(|(lat, lon)| on_surface(surface, lat, lon, PAINT_LIFT, elevation));
            let base = self.vertex(a, Paint::Yellow);
            self.vertex(b, Paint::Yellow);
            self.vertex(c, Paint::Yellow);
            self.vertex(d, Paint::Yellow);
            self.indices.extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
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
        for &p in &yellow {
            let off = k.off_centreline(p);
            assert!(off <= CENTRELINE_WIDTH / 2.0 + 1e-3, "{p:?} is {off} m off the centreline");
            assert!(k.beyond_runway(p) > PAINT_RUNWAY_GAP - 0.01, "{p:?} is on the runway");
        }
        // Centrelines that reach the runway end at the gap, not a whole paint piece short of it.
        let closest = yellow.iter().map(|&p| k.beyond_runway(p)).fold(f64::INFINITY, f64::min);
        assert!((closest - PAINT_RUNWAY_GAP).abs() < 0.1, "the nearest yellow is {closest} m from a runway");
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
