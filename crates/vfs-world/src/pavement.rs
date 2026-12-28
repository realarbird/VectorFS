//! Offline, separately licensed airport pavement shared by terrain and contact sampling.
use crate::{
    airports::{Airport, Runway, metres_per_radian},
    error::WorldError,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use vfs_core::{
    flight_model::GroundMaterial,
    math::{DEG, clamp, hypot, smoothstep},
};

pub const ATTRIBUTION: &str =
    "Airport pavement: © OpenStreetMap contributors (ODbL); openstreetmap.org/copyright";
const BLEND: f64 = 10.0;
/// Beside the pavement the ground takes whichever lies nearer the pavement's plane: the blend
/// (`BLEND`), or a shoulder that lets it fall away from the plane no faster than this grade
/// (`shoulder`). Where the shoulder reaches past the DEM it doesn't bind, and the blend holds, bit
/// for bit: everywhere for a step under about 0.1 m, and out from where the shoulder meets the
/// DEM for a larger one.
const BANK_GRADE: f64 = 0.05;
/// The shoulder starts level at the edge and reaches its grade over this distance, m.
const SHOULDER_START: f64 = 8.0;
/// The knee where the shoulder meets the DEM, as a fraction of the shoulder's reach.
const SHOULDER_KNEE: f64 = 0.25;
/// The farthest the shoulder reaches from the pavement, m. Steps over
/// `(1 - SHOULDER_KNEE) * BANK_GRADE * (SHOULDER_REACH - SHOULDER_START / 2)`, about 2.85 m, take a
/// steeper grade so as to meet the DEM within it.
const SHOULDER_REACH: f64 = 80.0;
mod edges;
#[cfg(test)]
mod gates;
mod generate;
#[cfg(test)]
mod touches;
use edges::Line;
pub use generate::{GeneratedPavement, GenerationReport, area, generate};

/// Whether `airport` has a bake (KJAC). An airport with one keeps it; the generator runs only for
/// the others (`docs/design/m8-pavement.md`, "KJAC is unchanged").
pub fn has_bake(airport: &Airport) -> bool {
    Pavement::has_bake(airport)
}

type Point = [f64; 2];
type Result<T> = std::result::Result<T, WorldError>;
fn invalid() -> WorldError {
    WorldError::Pavement("invalid offline pavement data")
}
fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Just the schema number, read first to choose the schema's own strict reader.
#[derive(Deserialize)]
struct Head {
    schema: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    schema: u32,
    airport: String,
    origin: Point,
    reference_runway: String,
    license: String,
    attribution: String,
    source_sha256: String,
    config_sha256: String,
    features: Vec<Feature>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feature {
    source: Source,
    material: Material,
    geometry: Geometry,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    #[serde(rename = "type")]
    kind: String,
    id: u64,
    version: u64,
    timestamp: String,
    tags: BTreeMap<String, String>,
}
/// Schema 2: a layout generated from the vector tiles (`generate`), one feature per OSM id and
/// outer ring. The tiles carry no version, timestamp, width or surface; `provenance` records what
/// the layout came from, and the layout's hash covers it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DataV2 {
    schema: u32,
    airport: String,
    origin: Point,
    height: String,
    license: String,
    attribution: String,
    provenance: Provenance,
    features: Vec<FeatureV2>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Provenance {
    generator: String,
    generation: String,
    tiles: Vec<TileSource>,
    width_m: f64,
    width_reason: String,
    material: String,
    material_reason: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TileSource {
    z: u8,
    x: u32,
    y: u32,
    sha256: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FeatureV2 {
    source: SourceV2,
    material: Material,
    geometry: Geometry,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceV2 {
    #[serde(rename = "type")]
    kind: String,
    id: u64,
    part: u32,
    tags: BTreeMap<String, String>,
}
/// A feature as both schemas validate it, after each schema's own checks.
struct Common {
    kind: String,
    id: u64,
    part: u32,
    tags: BTreeMap<String, String>,
    material: Material,
    geometry: Geometry,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Material {
    name: String,
    inferred: bool,
    reason: String,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Geometry {
    Corridor { points: Vec<Point>, width_m: f64, width_inferred: bool, width_reason: String },
    Polygon { rings: Vec<Vec<Point>> },
}
#[derive(Clone, Copy, Debug)]
struct Bounds {
    lo: Point,
    hi: Point,
}
impl Bounds {
    fn of(points: impl Iterator<Item = Point>, margin: f64) -> Self {
        let mut out = Self { lo: [f64::INFINITY; 2], hi: [f64::NEG_INFINITY; 2] };
        for p in points {
            for (i, v) in p.into_iter().enumerate() {
                out.lo[i] = out.lo[i].min(v - margin);
                out.hi[i] = out.hi[i].max(v + margin);
            }
        }
        out
    }
    fn contains(self, p: Point) -> bool {
        (0..2).all(|i| p[i] >= self.lo[i] && p[i] <= self.hi[i])
    }
}
#[derive(Debug)]
enum Shape {
    Corridor { line: Line, radius: f64, bounds: Bounds },
    Polygon { rings: Vec<Line>, bounds: Bounds },
}
fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    let length2 = x * x + y * y;
    let t =
        if length2 == 0.0 { 0.0 } else { clamp(((p[0] - a[0]) * x + (p[1] - a[1]) * y) / length2, 0.0, 1.0) };
    hypot(&[p[0] - a[0] - t * x, p[1] - a[1] - t * y])
}
fn inside(p: Point, ring: &[Point]) -> bool {
    let mut yes = false;
    for edge in ring.windows(2) {
        let (a, b) = (edge[0], edge[1]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) {
            yes = !yes;
        }
    }
    yes
}
fn cross(a: Point, b: Point, p: Point) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}
fn intersects(a: Point, b: Point, c: Point, d: Point) -> bool {
    let (ab_c, ab_d, cd_a, cd_b) = (cross(a, b, c), cross(a, b, d), cross(c, d, a), cross(c, d, b));
    let spans = |x: f64, y: f64| (x <= 0.0 && y >= 0.0) || (x >= 0.0 && y <= 0.0);
    spans(ab_c, ab_d)
        && spans(cd_a, cd_b)
        && (0..2).all(|i| a[i].min(b[i]) <= c[i].max(d[i]) && c[i].min(d[i]) <= a[i].max(b[i]))
}
fn ring_valid(ring: &[Point]) -> bool {
    if ring.len() < 4 || ring.first() != ring.last() {
        return false;
    }
    let area: f64 = ring.windows(2).map(|p| p[0][0] * p[1][1] - p[1][0] * p[0][1]).sum();
    if area == 0.0 {
        return false;
    }
    let n = ring.len() - 1;
    for i in 0..n {
        for j in i + 1..n {
            if j == i + 1 || i == 0 && j == n - 1 {
                continue;
            }
            if intersects(ring[i], ring[i + 1], ring[j], ring[j + 1]) {
                return false;
            }
        }
    }
    true
}
/// A schema 2 polygon: its rings may touch at a vertex (review a7f5e590), and each hole lies
/// inside the outer ring, judged at a vertex the outer ring hasn't, since the one they may share
/// is on its boundary.
fn polygon_valid_v2(rings: &[Vec<Point>]) -> bool {
    rings.iter().all(|r| ring_valid(r))
        && rings_touch_validly(rings)
        && rings[1..]
            .iter()
            .all(|r| r.iter().find(|v| !rings[0].contains(*v)).is_some_and(|&v| inside(v, &rings[0])))
}
/// Schema 2's rings of one polygon, each already `ring_valid`, may touch, as simple features
/// allow: only at a vertex both have, at most once between two rings, and never so that the
/// touches close a loop of rings, which would cut the interior in two. No edge may cross
/// another ring's, meet one inside it, or run along one.
fn rings_touch_validly(rings: &[Vec<Point>]) -> bool {
    // The rings each vertex lies on; `+ 0.0` makes -0 and 0 one vertex, as `==` has them.
    let key = |p: Point| [(p[0] + 0.0).to_bits(), (p[1] + 0.0).to_bits()];
    let mut on: BTreeMap<[u64; 2], Vec<usize>> = BTreeMap::new();
    for (i, ring) in rings.iter().enumerate() {
        for &p in &ring[..ring.len() - 1] {
            let list = on.entry(key(p)).or_default();
            if !list.contains(&i) {
                list.push(i);
            }
        }
    }
    // Rings and their shared vertices make a graph that must have no loop: two rings sharing two
    // vertices are the smallest one.
    let mut parent: Vec<usize> = (0..rings.len()).collect();
    let root = |parent: &[usize], mut i: usize| {
        while parent[i] != i {
            i = parent[i];
        }
        i
    };
    for list in on.values().filter(|list| list.len() > 1) {
        let first = root(&parent, list[0]);
        for &other in &list[1..] {
            let r = root(&parent, other);
            if r == first {
                return false;
            }
            parent[r] = first;
        }
    }
    // Edges of two rings may meet only at an end both have. That refuses an edge along another's
    // too: the shorter one's far end lies inside the longer, where its ring's next edge meets it,
    // or the rings share both ends, a loop.
    let share_an_end = |e: &[Point], f: &[Point]| e.iter().any(|p| f.contains(p));
    for a in 0..rings.len() {
        for b in a + 1..rings.len() {
            for e in rings[a].windows(2) {
                for f in rings[b].windows(2) {
                    if intersects(e[0], e[1], f[0], f[1]) && !share_an_end(e, f) {
                        return false;
                    }
                }
            }
        }
    }
    true
}
impl Shape {
    fn bounds(&self) -> Bounds {
        let (Self::Corridor { bounds, .. } | Self::Polygon { bounds, .. }) = self;
        *bounds
    }
    /// The signed distance within the shape's bounds, which hold every point the shoulder reaches.
    /// The reference for `within` and `on`, which measure only the edges that can matter.
    #[cfg_attr(not(test), allow(dead_code))]
    fn distance(&self, p: Point) -> Option<f64> {
        self.bounds().contains(p).then(|| self.signed_distance(p))
    }
    /// The signed distance to the shape's edge, negative on it, wherever `p` lies.
    fn signed_distance(&self, p: Point) -> f64 {
        match self {
            Self::Corridor { line, radius, .. } => line
                .points
                .windows(2)
                .map(|e| segment_distance(p, e[0], e[1]) - radius)
                .fold(f64::INFINITY, f64::min),
            Self::Polygon { rings, .. } => {
                let distance = rings
                    .iter()
                    .flat_map(|r| r.points.windows(2))
                    .map(|e| segment_distance(p, e[0], e[1]))
                    .fold(f64::INFINITY, f64::min);
                let paved = inside(p, &rings[0].points) && !rings[1..].iter().any(|r| inside(p, &r.points));
                if paved { -distance } else { distance }
            }
        }
    }
}
#[derive(Debug)]
struct Plane {
    lat: f64,
    lon: f64,
    metres: [f64; 2],
    along: Point,
    length: f64,
    h0: f64,
    h1: f64,
}
impl Plane {
    fn new(r: &Runway) -> Self {
        let metres = metres_per_radian((r.lat + r.end_lat) / 2.0);
        let delta = [(r.end_lon - r.lon) * metres[1], (r.end_lat - r.lat) * metres[0]];
        let length = hypot(&delta);
        Self {
            lat: r.lat,
            lon: r.lon,
            metres,
            along: [delta[0] / length, delta[1] / length],
            length,
            h0: r.elevation,
            h1: r.end_elevation,
        }
    }
    fn height(&self, lat: f64, lon: f64) -> f64 {
        let along = (lon - self.lon) * self.metres[1] * self.along[0]
            + (lat - self.lat) * self.metres[0] * self.along[1];
        self.h0 + (self.h1 - self.h0) * clamp(along / self.length, 0.0, 1.0)
    }
    /// The clamped plane's height, and the distance to the runway's centreline segment, m.
    fn height_distance(&self, lat: f64, lon: f64) -> (f64, f64) {
        let east = (lon - self.lon) * self.metres[1];
        let north = (lat - self.lat) * self.metres[0];
        let along = east * self.along[0] + north * self.along[1];
        let across = east * self.along[1] - north * self.along[0];
        let beyond = (-along).max(along - self.length).max(0.0);
        let height = self.h0 + (self.h1 - self.h0) * clamp(along / self.length, 0.0, 1.0);
        (height, hypot(&[beyond, across]))
    }
    fn valid(&self) -> bool {
        self.length.is_finite() && self.length > 0.0 && [self.h0, self.h1].into_iter().all(f64::is_finite)
    }
}
/// Where the weights of a generated layout's runway planes stop rising toward a runway: its
/// half-width plus the patch's own shoulder (`surface.rs`), m.
const PLANE_REACH_PAST_HALF_WIDTH: f64 = 10.0;
/// The distance that keeps the weights finite on a runway, m (`docs/design/m8-pavement.md`).
const PLANE_WEIGHT_FLOOR: f64 = 100.0;
/// The pavement's height: a bake's reference runway plane, or for a generated layout at an
/// airport with several runways, a blend of their planes.
#[derive(Debug)]
enum Heights {
    One(Plane),
    /// Each physical runway's plane and where its weight stops rising, m.
    Blend(Vec<(Plane, f64)>),
}
impl Heights {
    /// A generated layout's heights from the airport's runways: one plane per physical runway (a
    /// reciprocal pair counts once, by its lower id), blended where there are several.
    fn of_runways(runways: &[Runway]) -> Result<Self> {
        let mut sorted: Vec<&Runway> = runways.iter().collect();
        sorted.sort_by(|a, b| a.id.cmp(&b.id));
        let mut physical: Vec<&Runway> = Vec::new();
        for r in sorted {
            let reciprocal = |o: &&Runway| {
                o.lat == r.end_lat && o.lon == r.end_lon && o.end_lat == r.lat && o.end_lon == r.lon
            };
            if !physical.iter().any(reciprocal) {
                physical.push(r);
            }
        }
        let planes: Vec<(Plane, f64)> =
            physical.iter().map(|r| (Plane::new(r), r.width / 2.0 + PLANE_REACH_PAST_HALF_WIDTH)).collect();
        if planes.is_empty()
            || !planes.iter().all(|(p, reach)| p.valid() && reach.is_finite() && *reach >= 0.0)
        {
            return Err(invalid());
        }
        Ok(if planes.len() == 1 {
            Self::One(planes.into_iter().next().unwrap().0)
        } else {
            Self::Blend(planes)
        })
    }
    fn height(&self, lat: f64, lon: f64) -> f64 {
        match self {
            Self::One(plane) => plane.height(lat, lon),
            Self::Blend(planes) => {
                let (mut sum, mut total) = (0.0, 0.0);
                for (plane, reach) in planes {
                    let (height, d) = plane.height_distance(lat, lon);
                    let w = 1.0 / ((d - reach).max(0.0) + PLANE_WEIGHT_FLOOR).powi(2);
                    sum += w * height;
                    total += w;
                }
                sum / total
            }
        }
    }
}
/// Cell size of the shapes' index, m, doubled until the grid has at most `MAX_CELLS` cells.
const INDEX_CELL: f64 = 128.0;
const MAX_CELLS: usize = 1 << 20;
/// A uniform grid over the pavement's bounds, each cell listing, in order, the shapes whose bounds
/// overlap it. A shape left out of a point's cell has bounds without the point, so its `distance`
/// there is None: every query over a cell's list gives the same bits as one over every shape.
#[derive(Debug)]
struct Index {
    lo: Point,
    cell: f64,
    n: [usize; 2],
    cells: Vec<Vec<u32>>,
}
impl Index {
    fn new(bounds: Bounds, shapes: &[Shape]) -> Self {
        let span = [bounds.hi[0] - bounds.lo[0], bounds.hi[1] - bounds.lo[1]];
        let mut cell = INDEX_CELL;
        let count = |cell: f64| span.map(|s| (s / cell).floor().max(0.0) as usize + 1);
        while count(cell)[0].saturating_mul(count(cell)[1]) > MAX_CELLS {
            cell *= 2.0;
        }
        let mut index = Self { lo: bounds.lo, cell, n: count(cell), cells: Vec::new() };
        index.cells = vec![Vec::new(); index.n[0] * index.n[1]];
        for (i, shape) in shapes.iter().enumerate() {
            let b = shape.bounds();
            for y in index.at(b.lo[1], 1)..=index.at(b.hi[1], 1) {
                for x in index.at(b.lo[0], 0)..=index.at(b.hi[0], 0) {
                    index.cells[y * index.n[0] + x].push(i as u32);
                }
            }
        }
        index
    }
    fn at(&self, v: f64, axis: usize) -> usize {
        (((v - self.lo[axis]) / self.cell).floor().max(0.0) as usize).min(self.n[axis] - 1)
    }
    /// The shapes that may hold `p`, ascending; `p` must lie within the pavement's bounds.
    fn candidates(&self, p: Point) -> &[u32] {
        &self.cells[self.at(p[1], 1) * self.n[0] + self.at(p[0], 0)]
    }
}
#[derive(Debug)]
pub(crate) struct Pavement {
    hash: String,
    origin: Point,
    metres: [f64; 2],
    bounds: Bounds,
    shapes: Vec<Shape>,
    /// Each shape's material where its source's `surface` tag names it; None where inferred.
    explicit: Vec<Option<GroundMaterial>>,
    /// The pavement's height: its reference runway's plane, or a blend of the runways' planes.
    plane: Heights,
    index: Index,
}
/// What a query measures: the shapes of the index's cell and the edges that can matter, or every edge
/// of every shape, the reference for the gates that neither changes a bit.
#[derive(Clone, Copy, Debug)]
enum Scan {
    Index,
    #[cfg_attr(not(test), allow(dead_code))]
    All,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Influence {
    pub height: f64,
    pub weight: f64,
    pub paved: bool,
}
/// Validates a local bake against its airport height reference; performs no IO.
pub fn validate(data: &str, airport: &Airport) -> std::result::Result<(), WorldError> {
    Pavement::parse(data, airport).map(|_| ())
}

/// One taxiway centreline of an airport's offline pavement, for drawing its paint and lights.
#[derive(Debug, Clone, PartialEq)]
pub struct Taxiway {
    /// The OSM `ref` tag, such as `A2`, where the way has one.
    pub name: Option<String>,
    /// Centreline vertices: geodetic latitude and longitude, radians.
    pub points: Vec<[f64; 2]>,
    /// The configured corridor width, metres. Inferred from configuration, not surveyed.
    pub width_m: f64,
}

/// One apron of an airport's offline pavement, for drawing its edge lights.
#[derive(Debug, Clone, PartialEq)]
pub struct Apron {
    /// The OSM `ref` tag, such as `De-icing pad`, where the relation has one.
    pub name: Option<String>,
    /// The outer ring first, then any holes; each closed, geodetic latitude and longitude, radians.
    pub rings: Vec<Vec<[f64; 2]>>,
}

/// What can be drawn of an airport's offline pavement: its taxiway centrelines, and whether a
/// point is paved. It is the same validated bake the surface takes heights and friction from, read
/// without changing them; runways are not part of the bake.
#[derive(Debug)]
pub struct PavementLayout {
    pavement: Pavement,
    taxiways: Vec<Taxiway>,
    aprons: Vec<Apron>,
}

impl PavementLayout {
    /// The layout of `airport`'s bake, or `None` for an airport without one. Performs no IO.
    pub fn for_airport(airport: &Airport) -> Result<Option<Self>> {
        if !Pavement::has_bake(airport) {
            return Ok(None);
        }
        let (pavement, taxiways, aprons) = Pavement::parse_layout(Pavement::KJAC, airport)?;
        Ok(Some(Self { pavement, taxiways, aprons }))
    }

    /// The layout of `generated`, made for `airport` from the streamed tiles (`generate`): the
    /// same validated layout `SurfaceSnapshot::set_airport_generated` installs. Performs no IO.
    pub fn generated(airport: &Airport, generated: &GeneratedPavement) -> Result<Self> {
        let (pavement, taxiways, aprons) = Pavement::parse_layout(generated.json(), airport)?;
        Ok(Self { pavement, taxiways, aprons })
    }

    pub fn taxiways(&self) -> &[Taxiway] {
        &self.taxiways
    }

    pub fn aprons(&self) -> &[Apron] {
        &self.aprons
    }

    /// Whether the point is on taxiway or apron pavement: the footprint that also carries the
    /// paved friction class.
    pub fn paved(&self, lat: f64, lon: f64) -> bool {
        self.pavement.paved(lat, lon)
    }
}

impl Pavement {
    const KJAC: &str = include_str!("../data/pavement/KJAC/pavement.json");

    fn has_bake(airport: &Airport) -> bool {
        airport.icao == "KJAC" && !airport.runways.is_empty()
    }
    pub(crate) fn for_airport(airport: &Airport) -> Result<Option<Self>> {
        if !Self::has_bake(airport) {
            return Ok(None);
        }
        Self::parse(Self::KJAC, airport).map(Some)
    }
    pub(crate) fn parse(bytes: &str, airport: &Airport) -> Result<Self> {
        Self::parse_layout(bytes, airport).map(|(pavement, _, _)| pavement)
    }
    /// Parses and validates a bake (schema 1) or a generated layout (schema 2), also returning its
    /// taxiway centrelines and aprons for drawing.
    fn parse_layout(bytes: &str, airport: &Airport) -> Result<(Self, Vec<Taxiway>, Vec<Apron>)> {
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(invalid());
        }
        let head: Head = serde_json::from_str(bytes)?;
        // Per schema: the most features, vertices in all and rings in a polygon.
        let (origin, heights, features, limits) = match head.schema {
            1 => {
                let data: Data = serde_json::from_str(bytes)?;
                if data.schema != 1
                    || data.airport != airport.icao
                    || data.license != "ODbL-1.0"
                    || !data.attribution.contains("OpenStreetMap contributors")
                    || !digest(&data.source_sha256)
                    || !digest(&data.config_sha256)
                    || data.features.is_empty()
                    || data.features.len() > 512
                {
                    return Err(invalid());
                }
                let reference =
                    airport.runways.iter().find(|r| r.id == data.reference_runway).ok_or_else(invalid)?;
                let mut features = Vec::with_capacity(data.features.len());
                for f in data.features {
                    let s = f.source;
                    if s.version == 0 || s.timestamp.is_empty() || s.timestamp.len() > 128 {
                        return Err(invalid());
                    }
                    features.push(Common {
                        kind: s.kind,
                        id: s.id,
                        part: 0,
                        tags: s.tags,
                        material: f.material,
                        geometry: f.geometry,
                    });
                }
                (data.origin, (reference, None), features, (65536, 64))
            }
            2 => {
                let data: DataV2 = serde_json::from_str(bytes)?;
                let p = &data.provenance;
                if data.airport != airport.icao
                    || data.height != generate::HEIGHT_RULE
                    || data.license != "ODbL-1.0"
                    || !data.attribution.contains("OpenStreetMap contributors")
                    || p.generator != generate::GENERATOR
                    || p.generation.is_empty()
                    || p.generation.len() > 256
                    || p.tiles.is_empty()
                    || p.tiles.len() > generate::MAX_AREA_TILES
                    || !p.tiles.iter().all(|t| t.z == crate::vector::VECTOR_ZOOM && digest(&t.sha256))
                    || !(p.width_m.is_finite() && p.width_m > 0.0 && p.width_m <= 100.0)
                    || p.width_reason.is_empty()
                    || p.width_reason.len() > 1024
                    || !["asphalt", "concrete"].contains(&p.material.as_str())
                    || p.material_reason.is_empty()
                    || p.material_reason.len() > 1024
                    || data.features.is_empty()
                    || data.features.len() > 4096
                {
                    return Err(invalid());
                }
                let reference = airport.runways.first().ok_or_else(invalid)?;
                let heights = Heights::of_runways(&airport.runways)?;
                let features = data
                    .features
                    .into_iter()
                    .map(|f| Common {
                        kind: f.source.kind,
                        id: f.source.id,
                        part: f.source.part,
                        tags: f.source.tags,
                        material: f.material,
                        geometry: f.geometry,
                    })
                    .collect();
                (data.origin, (reference, Some(heights)), features, (262_144, 256))
            }
            _ => return Err(invalid()),
        };
        let (max_points, max_rings) = limits;
        let valid_geo =
            |p: Point| p.into_iter().all(f64::is_finite) && p[0].abs() <= 85.0 && p[1].abs() <= 180.0;
        if !valid_geo(origin) {
            return Err(invalid());
        }
        let origin = [origin[0] * DEG, origin[1] * DEG];
        let metres = metres_per_radian(origin[0]);
        let project = |p: Point| -> Result<Point> {
            if !valid_geo(p) {
                return Err(invalid());
            }
            let out = [(p[1] * DEG - origin[1]) * metres[1], (p[0] * DEG - origin[0]) * metres[0]];
            if hypot(&out) > 20_000.0 {
                return Err(invalid());
            }
            Ok(out)
        };
        let (reference, generated) = heights;
        let heights = match generated {
            // A bake keeps its reference runway's plane, which must lie within reach.
            None => {
                project([reference.lat / DEG, reference.lon / DEG])?;
                project([reference.end_lat / DEG, reference.end_lon / DEG])?;
                let plane = Plane::new(reference);
                if !plane.valid() {
                    return Err(invalid());
                }
                Heights::One(plane)
            }
            Some(heights) => {
                for r in &airport.runways {
                    project([r.lat / DEG, r.lon / DEG])?;
                    project([r.end_lat / DEG, r.end_lon / DEG])?;
                }
                heights
            }
        };
        let mut shapes = Vec::new();
        let mut explicit = Vec::new();
        let mut taxiways = Vec::new();
        let mut aprons = Vec::new();
        let mut seen = BTreeSet::new();
        let mut count = 0;
        for feature in features {
            let Common { kind, id, part, tags, material: m, geometry } = feature;
            if !["way", "relation"].contains(&kind.as_str())
                || id == 0
                || !seen.insert((kind, id, part))
                || tags.len() > 16
                || tags.iter().any(|(k, v)| k.len() > 64 || v.len() > 1024)
                || !tags.get("aeroway").is_some_and(|v| v == "taxiway" || v == "apron")
            {
                return Err(invalid());
            }
            if !["asphalt", "concrete"].contains(&m.name.as_str())
                || m.reason.is_empty()
                || m.reason.len() > 1024
                || !m.inferred && tags.get("surface") != Some(&m.name)
            {
                return Err(invalid());
            }
            explicit.push(match (m.inferred, m.name.as_str()) {
                (true, _) => None,
                (false, "concrete") => Some(GroundMaterial::Concrete),
                (false, _) => Some(GroundMaterial::Asphalt),
            });
            let mut points = |input: Vec<Point>| -> Result<Vec<Point>> {
                count += input.len();
                if input.len() > 8192 || count > max_points {
                    return Err(invalid());
                }
                input.into_iter().map(project).collect()
            };
            shapes.push(match geometry {
                Geometry::Corridor { points: input, width_m, width_inferred, width_reason } => {
                    if !width_m.is_finite()
                        || width_m <= 0.0
                        || width_m > 100.0
                        || !width_inferred
                        || width_reason.is_empty()
                        || width_reason.len() > 1024
                    {
                        return Err(invalid());
                    }
                    let geodetic = input.iter().map(|p| [p[0] * DEG, p[1] * DEG]).collect();
                    let points = points(input)?;
                    if points.len() < 2 || !points.windows(2).any(|p| p[0] != p[1]) {
                        return Err(invalid());
                    }
                    if tags.get("aeroway").is_some_and(|v| v == "taxiway") {
                        taxiways.push(Taxiway { name: tags.get("ref").cloned(), points: geodetic, width_m });
                    }
                    let radius = width_m / 2.0;
                    let bounds = Bounds::of(points.iter().copied(), radius + SHOULDER_REACH);
                    Shape::Corridor { line: Line::new(points), radius, bounds }
                }
                Geometry::Polygon { rings: input } => {
                    if input.is_empty() || input.len() > max_rings {
                        return Err(invalid());
                    }
                    let geodetic = input
                        .iter()
                        .map(|ring| ring.iter().map(|p| [p[0] * DEG, p[1] * DEG]).collect())
                        .collect();
                    let rings: Vec<_> = input.into_iter().map(&mut points).collect::<Result<_>>()?;
                    if head.schema == 2 {
                        if !polygon_valid_v2(&rings) {
                            return Err(invalid());
                        }
                    } else {
                        if !rings.iter().all(|r| ring_valid(r))
                            || rings[1..].iter().any(|r| !inside(r[0], &rings[0]))
                        {
                            return Err(invalid());
                        }
                        // Holes cannot cross any other boundary.
                        for a in 0..rings.len() {
                            for b in a + 1..rings.len() {
                                if rings[a]
                                    .windows(2)
                                    .any(|e| rings[b].windows(2).any(|f| intersects(e[0], e[1], f[0], f[1])))
                                {
                                    return Err(invalid());
                                }
                            }
                        }
                    }
                    let bounds = Bounds::of(rings[0].iter().copied(), SHOULDER_REACH);
                    if tags.get("aeroway").is_some_and(|v| v == "apron") {
                        aprons.push(Apron { name: tags.get("ref").cloned(), rings: geodetic });
                    }
                    Shape::Polygon { rings: rings.into_iter().map(Line::new).collect(), bounds }
                }
            });
        }
        let bounds = Bounds::of(
            shapes.iter().flat_map(|s| {
                let b = s.bounds();
                [b.lo, b.hi]
            }),
            0.0,
        );
        let index = Index::new(bounds, &shapes);
        let pavement = Self {
            hash: format!("{:x}", Sha256::digest(bytes.as_bytes())),
            origin,
            metres,
            bounds,
            shapes,
            explicit,
            plane: heights,
            index,
        };
        Ok((pavement, taxiways, aprons))
    }
    pub(crate) fn hash(&self) -> &str {
        &self.hash
    }
    /// Whether the point is on pavement. Drawing only: `influence` answers for the surface.
    fn paved(&self, lat: f64, lon: f64) -> bool {
        let p = [(lon - self.origin[1]) * self.metres[1], (lat - self.origin[0]) * self.metres[0]];
        self.bounds.contains(p) && self.shapes(p, Scan::Index).any(|(_, s)| s.on(p))
    }
    /// Signed distance to the nearest pavement edge, negative on pavement; `None` far from any.
    #[cfg(test)]
    fn distance(&self, lat: f64, lon: f64) -> Option<f64> {
        self.distance_over(lat, lon, Scan::Index)
    }
    #[cfg(test)]
    fn distance_over(&self, lat: f64, lon: f64, scan: Scan) -> Option<f64> {
        let p = [(lon - self.origin[1]) * self.metres[1], (lat - self.origin[0]) * self.metres[0]];
        if !self.bounds.contains(p) {
            return None;
        }
        self.shapes(p, scan).filter_map(|(_, s)| s.distance(p)).reduce(f64::min)
    }
    /// The shapes that may hold `p`, with their indices, in order: the index's cell, or all of
    /// them (`Scan::All`, for the gate that the index changes no bits).
    fn shapes(&self, p: Point, scan: Scan) -> impl Iterator<Item = (usize, &Shape)> {
        let cell = match scan {
            Scan::Index => self.index.candidates(p),
            Scan::All => &[],
        };
        let all = matches!(scan, Scan::All).then_some(0..self.shapes.len());
        cell.iter().map(|&i| i as usize).chain(all.into_iter().flatten()).map(|i| (i, &self.shapes[i]))
    }
    /// `dem` is the unblended terrain height at the point (NaN where there is none).
    pub(crate) fn influence(&self, lat: f64, lon: f64, dem: f64) -> Option<Influence> {
        self.influence_over(lat, lon, dem, Scan::Index)
    }
    fn influence_over(&self, lat: f64, lon: f64, dem: f64, scan: Scan) -> Option<Influence> {
        let p = [(lon - self.origin[1]) * self.metres[1], (lat - self.origin[0]) * self.metres[0]];
        if !self.bounds.contains(p) {
            return None;
        }
        let d = match scan {
            // Beyond the shoulder's reach the answer is None, and on the pavement the same for every
            // distance of zero or less, so neither is measured any closer.
            Scan::Index => {
                let mut d = SHOULDER_REACH;
                for (_, shape) in self.shapes(p, scan).filter(|(_, s)| s.bounds().contains(p)) {
                    d = d.min(shape.within(p, d));
                    if d <= 0.0 {
                        break;
                    }
                }
                d
            }
            Scan::All => {
                self.shapes(p, scan).filter_map(|(_, s)| s.distance(p)).fold(f64::INFINITY, f64::min)
            }
        };
        if d >= SHOULDER_REACH {
            return None;
        }
        let height = self.plane.height(lat, lon);
        let paved = d <= 0.0;
        let today = if d >= BLEND { 0.0 } else { 1.0 - smoothstep(0.0, BLEND, d.max(0.0)) };
        // The blend as it was, Some exactly within `BLEND` (its weight can round to zero there).
        let blend = (d < BLEND).then_some(Influence { height, weight: today, paved });
        let step = dem - height;
        if dem.is_nan() || step == 0.0 || paved {
            return blend;
        }
        // The blend leaves the ground `step * (1 - today)` off the plane; the shoulder lets it lie
        // at most `off` off, through a knee where it meets the DEM. Whichever is nearer the plane
        // holds. Where the shoulder reaches past the DEM, the blend holds exactly.
        let reach = shoulder(d, step.abs());
        let a = step.abs() / reach;
        if a <= 1.0 - SHOULDER_KNEE {
            return blend;
        }
        let off = reach * knee(a);
        if (step * (1.0 - today)).abs() <= off {
            return blend;
        }
        // Nearer the plane than the blend leaves it, so above `today`'s weight and above zero.
        Some(Influence { height, weight: 1.0 - off / step.abs(), paved })
    }
    /// The material every feature paving the point names by its `surface` tag, where they all
    /// carry one and agree; None where no feature paves it, or any paving feature is inferred,
    /// or two disagree. Paving is `influence`'s test, a signed distance of at most zero.
    pub(crate) fn explicit_material(&self, lat: f64, lon: f64) -> Option<GroundMaterial> {
        self.explicit_material_over(lat, lon, Scan::Index)
    }
    fn explicit_material_over(&self, lat: f64, lon: f64, scan: Scan) -> Option<GroundMaterial> {
        let p = [(lon - self.origin[1]) * self.metres[1], (lat - self.origin[0]) * self.metres[0]];
        if !self.bounds.contains(p) {
            return None;
        }
        let mut answer = None;
        for (i, shape) in self.shapes(p, scan) {
            let on = match scan {
                Scan::Index => shape.on(p),
                Scan::All => shape.distance(p).is_some_and(|d| d <= 0.0),
            };
            if on {
                let material = self.explicit[i]?;
                if answer.is_some_and(|a| a != material) {
                    return None;
                }
                answer = Some(material);
            }
        }
        answer
    }
}

/// How far the shoulder lets the ground lie off the plane at `d` m from the pavement: level at
/// the edge, then `BANK_GRADE`, steeper only for a step it couldn't otherwise close in its reach.
fn shoulder(d: f64, step: f64) -> f64 {
    let room = (1.0 - SHOULDER_KNEE) * (SHOULDER_REACH - SHOULDER_START / 2.0);
    let grade = BANK_GRADE.max(step / room);
    if d < SHOULDER_START {
        grade * d * d / (2.0 * SHOULDER_START)
    } else {
        grade * (d - SHOULDER_START / 2.0)
    }
}
/// How far off the plane the ground lies, as a fraction of the shoulder's reach, for a step of
/// `a` reaches past `1 - SHOULDER_KNEE`: `a` there, rising smoothly to one by `1 + SHOULDER_KNEE`.
fn knee(a: f64) -> f64 {
    let k = SHOULDER_KNEE;
    if a >= 1.0 + k { 1.0 } else { a - (a - (1.0 - k)).powi(2) / (4.0 * k) }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        SurfaceSnapshot, WorldTerrain,
        airports::find_airport,
        geoid::Geoid,
        tiles::{CONTACT_ZOOM, TILE_SIZE, TerrainTile, TileKey},
    };
    use std::sync::{Arc, OnceLock};
    use vfs_core::types::{TerrainSampler, TerrainSurface};
    fn geoid() -> Arc<Geoid> {
        static GEOID: OnceLock<Arc<Geoid>> = OnceLock::new();
        Arc::clone(GEOID.get_or_init(|| {
            Arc::new(Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).unwrap())
        }))
    }
    fn surface(height: f32) -> SurfaceSnapshot {
        let mut s = SurfaceSnapshot::new(geoid());
        s.insert_tile(Arc::new(
            TerrainTile::from_heights(TileKey::new(0, 0, 0).unwrap(), vec![height; TILE_SIZE * TILE_SIZE])
                .unwrap(),
        ))
        .unwrap();
        s
    }
    #[test]
    fn actual_kjac_taxiway_and_apron_flatten_with_paved_friction_beside_grass() {
        let mut a = find_airport("KJAC").unwrap();
        // Actual OSM geometry, with a controlled horizontal runway datum for an independent height assertion.
        for r in &mut a.runways {
            r.elevation = 2000.0;
            r.end_elevation = 2000.0;
        }
        let mut s = surface(2007.0);
        s.set_runways(&a.runways).unwrap();
        let taxiway = [43.6044128 * DEG, -110.7375686 * DEG]; // OSM way 847573416, taxiway A.
        assert_eq!(
            s.sample(taxiway[0], taxiway[1]).surface,
            TerrainSurface::Grass,
            "probe must be outside the runway"
        );
        s.set_airport(&a).unwrap();
        for p in [taxiway, [43.61345 * DEG, -110.73235 * DEG]] {
            // The second point is in the de-icing apron.
            let t = s.sample(p[0], p[1]);
            assert_eq!(t.surface, TerrainSurface::Asphalt, "{p:?}: {t:?}");
            assert_eq!(t.friction, 0.78);
            assert!((t.height_msl - 2000.0).abs() < 1e-9, "{t:?}");
            assert!(s.ready(p[0], p[1]));
        }
        let grass = s.sample(43.6100 * DEG, -110.7410 * DEG);
        assert_eq!(grass.surface, TerrainSurface::Grass);
        assert_eq!(grass.friction, 0.42);
    }
    /// The drawable layout is the surface's own bake: every taxiway way with its OSM ref, and a
    /// paved test that agrees with the surface's friction class on a grid across the airport.
    #[test]
    fn the_drawn_layout_is_paved_exactly_where_the_surface_has_paved_friction() {
        let a = find_airport("KJAC").unwrap();
        let layout = PavementLayout::for_airport(&a).unwrap().unwrap();
        let taxiways = layout.taxiways();
        assert_eq!(taxiways.len(), 31);
        assert!(taxiways.iter().all(|t| t.points.len() >= 2 && t.width_m == 20.0));
        let named = |name: &str| taxiways.iter().filter(|t| t.name.as_deref() == Some(name)).count();
        assert_eq!((named("A"), named("A2"), named("A3"), named("B"), named("D")), (1, 5, 5, 1, 2));
        // Every centreline vertex is paved.
        assert!(taxiways.iter().flat_map(|t| &t.points).all(|p| layout.paved(p[0], p[1])));
        // The main apron with its hole, and the de-icing pad.
        let aprons = layout.aprons();
        assert_eq!(aprons.iter().map(|a| a.rings.len()).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(aprons[1].name.as_deref(), Some("De-icing pad"));
        assert!(aprons.iter().flat_map(|a| &a.rings).all(|r| r.len() >= 4 && r.first() == r.last()));

        let mut s = surface(2007.0);
        s.set_airport(&a).unwrap();
        // The surface also paves the runways, which the bake leaves out.
        let mut runways = surface(2007.0);
        runways.set_runways(&a.runways).unwrap();
        let mut runway = 0;
        let (mut paved, mut open) = (0, 0);
        for i in 0..120 {
            for j in 0..80 {
                let lat = (43.596 + 0.0002 * f64::from(i)) * DEG;
                let lon = (-110.746 + 0.0002 * f64::from(j)) * DEG;
                if runways.sample(lat, lon).surface == TerrainSurface::Asphalt {
                    runway += 1;
                    continue;
                }
                let on_surface = s.sample(lat, lon).surface == TerrainSurface::Asphalt;
                assert_eq!(layout.paved(lat, lon), on_surface, "{} {}", lat / DEG, lon / DEG);
                if on_surface { paved += 1 } else { open += 1 }
            }
        }
        assert!(paved > 100 && open > 5_000 && runway > 50, "{paved} paved, {open} open, {runway} runway");
        assert!(PavementLayout::for_airport(&find_airport("KBOS").unwrap()).unwrap().is_none());
    }

    #[test]
    fn round_caps_and_joins_have_no_rectangular_grass_gaps_and_holes_remain_open() {
        let points = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]];
        let bounds = Bounds::of(points.iter().copied(), 20.0);
        let shape = Shape::Corridor { line: Line::new(points), radius: 10.0, bounds };
        assert!(shape.distance([-9.0, 0.0]).unwrap() < 0.0);
        assert!(shape.distance([-11.0, 0.0]).unwrap() > 0.0);
        assert!(shape.distance([106.0, -6.0]).unwrap() < 0.0);
        assert!(shape.distance([108.0, -8.0]).unwrap() > 0.0);
        let rings = vec![
            vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0], [0.0, 0.0]],
            vec![[40.0, 40.0], [60.0, 40.0], [60.0, 60.0], [40.0, 60.0], [40.0, 40.0]],
        ];
        let bounds = Bounds::of(rings[0].iter().copied(), BLEND);
        let polygon = Shape::Polygon { rings: rings.into_iter().map(Line::new).collect(), bounds };
        assert!(polygon.distance([10.0, 10.0]).unwrap() < 0.0);
        assert!(polygon.distance([50.0, 50.0]).unwrap() > 0.0);
        assert!(polygon.distance([105.0, 50.0]).unwrap() > 0.0);
    }
    #[test]
    fn existing_runway_samples_keep_their_exact_height_normal_and_friction() {
        let a = find_airport("KJAC").unwrap();
        let mut old = surface(1970.0);
        old.set_runways(&a.runways).unwrap();
        let mut new = old.clone();
        new.set_airport(&a).unwrap();
        assert_ne!(old.patch_hash(), new.patch_hash());
        for r in &a.runways {
            for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let (lat, lon) = (r.lat + (r.end_lat - r.lat) * t, r.lon + (r.end_lon - r.lon) * t);
                let (x, y) = (old.sample(lat, lon), new.sample(lat, lon));
                assert_eq!(x.height_msl.to_bits(), y.height_msl.to_bits());
                assert_eq!(x.normal.map(f64::to_bits), y.normal.map(f64::to_bits));
                assert_eq!(x.surface, y.surface);
                assert_eq!(x.friction.to_bits(), y.friction.to_bits());
            }
        }
    }
    #[test]
    fn airport_replacement_is_atomic_clears_pavement_and_keeps_pinned_readers() {
        let a = find_airport("KJAC").unwrap();
        let mut s = surface(1960.0);
        s.set_airport(&a).unwrap();
        assert!(s.has_pavement());
        let (hash, rev) = (s.patch_hash().to_owned(), s.revision);
        let mut invalid = a.clone();
        for r in &mut invalid.runways {
            r.id = "missing-reference".into();
        }
        assert!(s.set_airport(&invalid).is_err());
        assert_eq!(s.patch_hash(), hash);
        assert_eq!(s.revision, rev);
        let world = WorldTerrain::new(s.clone());
        let pinned = world.snapshot();
        let b = find_airport("KBOS").unwrap();
        s.set_airport(&b).unwrap();
        assert!(!s.has_pavement());
        let mut legacy = surface(1960.0);
        legacy.set_runways(&b.runways).unwrap();
        assert_eq!(s.patch_hash(), legacy.patch_hash());
        world.publish(s.clone());
        assert!(pinned.has_pavement());
        assert!(!world.snapshot().has_pavement());
        s.set_airport(&a).unwrap();
        s.set_runways(&a.runways).unwrap();
        assert!(!s.has_pavement());
        let mut empty = a;
        empty.runways.clear();
        s.set_airport(&empty).unwrap();
        assert_eq!(s.patch_hash(), "");
        assert_eq!(s.tiles().len(), 1);
    }
    #[test]
    fn geometry_configuration_and_replay_identities_include_pavement() {
        let a = find_airport("KJAC").unwrap();
        let mut old = surface(1960.0);
        old.set_runways(&a.runways).unwrap();
        let k = TileKey::at(a.lat, a.lon, CONTACT_ZOOM).unwrap();
        let n = 1_i64 << CONTACT_ZOOM;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let key = TileKey::new(
                    CONTACT_ZOOM,
                    (i64::from(k.x) + dx).rem_euclid(n) as u32,
                    (i64::from(k.y) + dy) as u32,
                )
                .unwrap();
                old.insert_tile(Arc::new(
                    TerrainTile::from_heights(key, vec![1960.0; TILE_SIZE * TILE_SIZE]).unwrap(),
                ))
                .unwrap();
            }
        }
        let mut new = old.clone();
        new.set_airport(&a).unwrap();
        assert_ne!(old.replay_identity(a.lat, a.lon), new.replay_identity(a.lat, a.lon));
        assert!(new.replay_identity(a.lat, a.lon).is_some());
        let hash = new.patch_hash().to_owned();
        new.insert_tile(Arc::new(TerrainTile::from_heights(k, vec![1961.0; TILE_SIZE * TILE_SIZE]).unwrap()))
            .unwrap();
        assert_eq!(new.patch_hash(), hash);
        assert!(new.has_pavement());
        let input = include_str!("../data/pavement/KJAC/pavement.json");
        let p = Pavement::parse(input, &a).unwrap();
        let mut data: serde_json::Value = serde_json::from_str(input).unwrap();
        let f = data["features"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|f| f["geometry"]["kind"] == "corridor")
            .unwrap();
        f["geometry"]["width_m"] = serde_json::json!(18.0);
        let changed = Pavement::parse(&serde_json::to_string(&data).unwrap(), &a).unwrap();
        assert_ne!(p.hash(), changed.hash());
        data["reference_runway"] = serde_json::json!("absent");
        assert!(Pavement::parse(&data.to_string(), &a).is_err());
    }
    #[test]
    fn the_real_apron_hole_is_not_classified_as_pavement() {
        let a = find_airport("KJAC").unwrap();
        let p = Pavement::for_airport(&a).unwrap().unwrap();
        let (lat, lon) = (43.60005 * DEG, -110.73789 * DEG);
        assert!(
            !p.influence(lat, lon, f64::NAN).is_some_and(|q| q.paved),
            "the terminal exclusion must remain a hole"
        );
        let mut s = surface(1960.0);
        s.set_airport(&a).unwrap();
        assert_eq!(s.sample(lat, lon).surface, TerrainSurface::Grass);
    }
    /// Walks 300 m out from KJAC's worst apron edge (west across the grass strip, north along the
    /// apron, east and south-east across it) with the DEM a constant `step` off the pavement's plane:
    /// each point's distance from the pavement, how far off the plane the ground lies there as the
    /// surface computes it, and its influence. The distance ignores the bounds, which must hold
    /// every point within the shoulder's reach.
    fn walk(p: &Pavement, step: f64) -> Vec<(f64, f64, Option<Influence>, [f64; 2])> {
        let (lat0, lon0) = (43.599285 * DEG, -110.739477 * DEG);
        let m = crate::airports::metres_per_radian(lat0);
        let mut out = Vec::new();
        for (east, north) in [(-1.0, 0.0), (0.0, 1.0), (1.0, 0.0), (0.6, -0.8)] {
            for i in 0..=1200 {
                let r = f64::from(i) * 0.25;
                let (lat, lon) = (lat0 + north * r / m[0], lon0 + east * r / m[1]);
                let local = [(lon - p.origin[1]) * p.metres[1], (lat - p.origin[0]) * p.metres[0]];
                let d = p.shapes.iter().map(|s| s.signed_distance(local)).fold(f64::INFINITY, f64::min);
                if d < SHOULDER_REACH {
                    assert_eq!(p.distance(lat, lon).map(f64::to_bits), Some(d.to_bits()), "{r} m: bounds");
                }
                let height = p.plane.height(lat, lon);
                let dem = height + step;
                let q = p.influence(lat, lon, dem);
                let ground = q.map_or(dem, |q| dem + (q.height - dem) * q.weight);
                out.push((d, ground - height, q, [lat, lon]));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }
    #[test]
    fn the_shoulder_bounds_the_bank_and_never_folds() {
        let p = Pavement::for_airport(&find_airport("KJAC").unwrap()).unwrap().unwrap();
        let room = (1.0 - SHOULDER_KNEE) * (SHOULDER_REACH - SHOULDER_START / 2.0);
        for step in [0.2_f64, 1.3, 2.0, 5.0, -2.0] {
            let grade = BANK_GRADE.max(step.abs() / room);
            let walk = walk(&p, step);
            let (near, far) = (
                walk.iter().filter(|w| w.0 > 0.0 && w.0 < SHOULDER_REACH).count(),
                walk.iter().filter(|w| w.0 >= SHOULDER_REACH).count(),
            );
            assert!(near > 1_000 && far > 100, "{step}: {near} samples beside the pavement, {far} beyond");
            for pair in walk.windows(2).filter(|w| w[0].0 > 0.0) {
                let (a, b) = (&pair[0], &pair[1]);
                let (off_a, off_b) = (a.1 * step.signum(), b.1 * step.signum());
                // Off the plane on the DEM's side, never past the DEM, and further only outward.
                assert!(off_a >= -1e-9 && off_a <= step.abs() + 1e-9, "{step}: {a:?}");
                assert!(off_b >= off_a - 1e-9, "{step}: folds between {a:?} and {b:?}");
                assert!(
                    off_b - off_a <= grade * (b.0 - a.0) + 1e-9,
                    "{step}: steeper than {grade} between {a:?} and {b:?}"
                );
            }
            // Past the shoulder's reach, and wherever it has met the DEM beyond the blend, the
            // ground is the DEM's exactly.
            assert!(walk.iter().filter(|w| w.0 >= SHOULDER_REACH).all(|w| w.2.is_none()), "{step}");
        }
        // A 2 m step meets the DEM by 58 m; a step past the room meets it within the reach.
        let two = walk(&p, 2.0);
        assert!(two.iter().filter(|w| (58.0..SHOULDER_REACH).contains(&w.0)).count() > 50);
        assert!(two.iter().filter(|w| w.0 >= 58.0).all(|w| w.2.is_none()));
        assert!(walk(&p, 5.0).iter().filter(|w| w.0 > 0.0 && w.0 < 79.0).all(|w| w.2.is_some()));
    }
    #[test]
    fn small_steps_and_the_pavement_keep_todays_blend_bit_for_bit() {
        let p = Pavement::for_airport(&find_airport("KJAC").unwrap()).unwrap().unwrap();
        let today = |w: &(f64, f64, Option<Influence>, [f64; 2])| {
            p.influence(w.3[0], w.3[1], f64::NAN).map(|q| (q.weight.to_bits(), q.height.to_bits(), q.paved))
        };
        let bits = |q: Option<Influence>| q.map(|q| (q.weight.to_bits(), q.height.to_bits(), q.paved));
        // Under about 0.1 m the blend lies nearer the plane than the shoulder everywhere.
        for step in [0.1, -0.1, 0.03] {
            for w in walk(&p, step) {
                assert_eq!(bits(w.2), today(&w), "{step}: {w:?}");
            }
        }
        // On the pavement, whatever the step.
        for step in [0.5, 2.0, -5.0] {
            let walk = walk(&p, step);
            assert!(walk.iter().any(|w| w.0 <= 0.0));
            for w in walk.iter().filter(|w| w.0 <= 0.0) {
                assert_eq!(bits(w.2), today(w), "{step}: {w:?}");
                assert!(w.1.abs() < 1e-9, "{step}: {w:?}");
            }
        }
        // Without a DEM there is no step to close: the blend as it was.
        for w in walk(&p, 1.0) {
            let q = p.influence(w.3[0], w.3[1], f64::NAN);
            if w.0 >= BLEND {
                assert!(q.is_none(), "{w:?}");
            } else {
                assert_eq!(
                    q.map(|q| q.weight.to_bits()),
                    Some((1.0 - smoothstep(0.0, BLEND, w.0.max(0.0))).to_bits())
                );
            }
        }
    }
    /// Within `BLEND` the blend's weight rounds to zero over the last few hundredths of a micrometre;
    /// there the influence stays Some, as it was, wherever the blend holds.
    #[test]
    fn the_blend_holds_as_it_was_where_its_weight_rounds_to_zero() {
        let p = Pavement::for_airport(&find_airport("KJAC").unwrap()).unwrap().unwrap();
        let (lat0, lon0) = (43.599285 * DEG, -110.739477 * DEG);
        let m = crate::airports::metres_per_radian(lat0);
        let at = |r: f64| (lat0, lon0 - r / m[1]);
        let d = |r: f64| {
            let (lat, lon) = at(r);
            p.distance(lat, lon).unwrap()
        };
        // West from the apron's edge, bisect to the last point short of `BLEND`.
        let mut hi = 0.25;
        while d(hi) < BLEND {
            hi += 0.25;
        }
        let mut lo = hi - 0.25;
        assert!(d(lo) < BLEND);
        for _ in 0..200 {
            let mid = (lo + hi) / 2.0;
            if d(mid) < BLEND { lo = mid } else { hi = mid }
        }
        let (lat, lon) = at(lo);
        assert!(d(lo) < BLEND && d(lo) > BLEND - 1e-6, "{}", d(lo));
        let plane = p.plane.height(lat, lon);
        for dem in [f64::NAN, plane + 0.05, plane - 0.05] {
            let q = p.influence(lat, lon, dem).expect("Some within BLEND, as it was");
            assert_eq!(
                (q.weight.to_bits(), q.height.to_bits(), q.paved),
                (0.0_f64.to_bits(), plane.to_bits(), false)
            );
        }
    }
    /// The surface hands `influence` the DEM: with a flat DEM 2 m above the pavement's plane at the
    /// worst apron edge, the world's ground 15 to 40 m off it is the shoulder's, not the DEM's.
    #[test]
    fn the_surface_samples_the_shoulder() {
        let a = find_airport("KJAC").unwrap();
        let p = Pavement::for_airport(&a).unwrap().unwrap();
        let (lat0, lon0) = (43.599285 * DEG, -110.739477 * DEG);
        let level = (p.plane.height(lat0, lon0) + 2.0) as f32;
        let bare = surface(level);
        let mut runways = bare.clone();
        runways.set_runways(&a.runways).unwrap();
        let mut s = runways.clone();
        s.set_airport(&a).unwrap();
        let mut checked = 0;
        for w in walk(&p, 2.0).iter().filter(|w| (15.0..=40.0).contains(&w.0)) {
            let [lat, lon] = w.3;
            let dem = bare.sample(lat, lon).height_msl;
            // Clear of the runways' own blend.
            if runways.sample(lat, lon).height_msl.to_bits() != dem.to_bits() {
                continue;
            }
            // Past `BLEND` the blend alone leaves the DEM; the shoulder binds and pulls the ground
            // toward the plane, below the DEM. The flat DEM isn't parallel to the sloping plane, so
            // the step, and how far the shoulder pulls, varies along the walk.
            assert!(p.influence(lat, lon, f64::NAN).is_none(), "{w:?}");
            let q = p.influence(lat, lon, dem).expect("the shoulder binds");
            assert!(q.weight > 0.0 && q.height < dem, "{w:?}: {q:?}");
            let shoulder = dem + (q.height - dem) * q.weight;
            let t = s.sample(lat, lon);
            assert_eq!(t.height_msl.to_bits(), shoulder.to_bits(), "{w:?}: {t:?}");
            assert!(t.height_msl < dem, "{w:?}: {t:?}");
            assert_eq!(t.surface, TerrainSurface::Grass);
            checked += 1;
        }
        assert!(checked > 100, "{checked}");
    }
}
