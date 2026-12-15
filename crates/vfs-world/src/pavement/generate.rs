//! Pavement for an airport without a bake, generated from the aeroway layer of the z14 vector
//! tiles the app streams (`docs/design/m8-pavement.md`). Pure: decoded tiles in, a validated
//! schema 2 layout out, or the reason there is none. It performs no IO.
//!
//! The tiler cuts a feature at every tile edge it crosses, one piece a tile, each running into the
//! next tile's buffer. Every tile's grid is part of one z14 grid of `EXTENT` units a tile, so the
//! pieces go back together exactly: each is clipped to its own tile's square in rational
//! arithmetic, the stretches of tile line two pieces share cancel, and the rings are rebuilt from
//! the edges that remain. A line's pieces join where their clipped ends meet.
use super::{DataV2, FeatureV2, Geometry, Material, Pavement, Provenance, SourceV2, TileSource};
use crate::{
    airports::{Airport, metres_per_radian},
    error::WorldError,
    tiles::{TileKey, inverse_mercator_v, mercator_u, mercator_v},
    vector::{Geometry as TileGeometry, Point as TilePoint, VECTOR_ZOOM, VectorTile},
};
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};
use vfs_core::math::DEG;

type Result<T> = std::result::Result<T, WorldError>;

pub(super) const GENERATOR: &str = "vectorfs-pavement-generated-v1";
pub(super) const HEIGHT_RULE: &str = "runway-planes-v1";
/// The most tiles an airport's area may take: RJTT, the largest in the table, takes 30.
pub(super) const MAX_AREA_TILES: usize = 64;
const EXTENT: i64 = 4096;
/// Units across the world at z14: 2^14 tiles of `EXTENT`.
const WORLD: f64 = (1u64 << 26) as f64;
/// How far the area reaches past the runways' bounding box, m.
const MARGIN: f64 = 1500.0;
const WIDTH_M: f64 = 20.0;
const WIDTH_REASON: &str = "Generated default: the vector tiles carry no width. Inferred, not surveyed; KJAC's bake uses the same 20 m.";
const MATERIAL: &str = "asphalt";
const MATERIAL_REASON: &str =
    "Generated default: the vector tiles carry no surface tag. Inferred, not surveyed.";
const ATTRIBUTION: &str = "Airport pavement generated from vector tiles: © OpenStreetMap contributors (ODbL); OpenMapTiles; tiles by OpenFreeMap";
/// How near two clipped line ends on the same tile line may lie and still join, grid units.
const JOIN_TOLERANCE: f64 = 1.0;
/// How far from the line through its neighbours a vertex on a tile line may lie and still be
/// dropped as the place a cut was mended, grid units.
const COLLINEAR: f64 = 1e-6;

/// What the generator assumes where the tiles say nothing. The layout's provenance records it,
/// so the layout's hash changes with it (gate 9).
pub(super) struct Config {
    pub(super) width_m: f64,
    pub(super) material: &'static str,
}
const CONFIG: Config = Config { width_m: WIDTH_M, material: MATERIAL };

fn fail(reason: &'static str) -> WorldError {
    WorldError::Pavement(reason)
}

/// A generated layout, as schema 2 of the bake's JSON, and what generating it found.
#[derive(Debug, Clone)]
pub struct GeneratedPavement {
    json: String,
    report: GenerationReport,
}

impl GeneratedPavement {
    /// The layout, canonical: the same tiles give the same bytes.
    pub fn json(&self) -> &str {
        &self.json
    }
    /// The layout's identity: the SHA-256 of its bytes, as a bake's.
    pub fn hash(&self) -> String {
        format!("{:x}", Sha256::digest(self.json.as_bytes()))
    }
    pub fn report(&self) -> &GenerationReport {
        &self.report
    }
}

/// What generating a layout found, for the gates and the log.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GenerationReport {
    pub tiles: usize,
    /// Features in the layout: one per taxiway way, and one per apron outer ring.
    pub features: usize,
    pub vertices: usize,
    /// Whether the home aerodrome chose the features; else the whole area did.
    pub aerodrome: bool,
    /// Taxiway and apron features left out: no id, a node's id, or the wrong geometry.
    pub skipped: usize,
    /// Each apron's ring edge left lying on a tile line inside the area, where its pieces
    /// disagree, m, by feature (`relation/2793995` and the like). Only those with some.
    pub seam_edge_m: Vec<(String, f64)>,
    /// Taxiways whose pieces did not come back as one line, by feature.
    pub unjoined: Vec<String>,
    /// Stretches of tile line two pieces covered in the same direction.
    pub doubled: usize,
}

/// The z14 tiles an airport's pavement is generated from: those over its runways' bounding box
/// and `MARGIN` past it, sorted.
pub fn area(airport: &Airport) -> Result<Vec<TileKey>> {
    if airport.runways.is_empty() {
        return Err(fail("the airport has no runways"));
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for r in &airport.runways {
        for p in [[r.lat, r.lon], [r.end_lat, r.end_lon]] {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
    }
    let metres = metres_per_radian(airport.lat);
    let margin = [MARGIN / metres[0], MARGIN / metres[1]];
    let south_west = TileKey::at(lo[0] - margin[0], lo[1] - margin[1], VECTOR_ZOOM)?;
    let north_east = TileKey::at(hi[0] + margin[0], hi[1] + margin[1], VECTOR_ZOOM)?;
    if south_west.x > north_east.x || north_east.y > south_west.y {
        return Err(fail("the airport's area crosses the antimeridian"));
    }
    let count = (north_east.x - south_west.x + 1) as usize * (south_west.y - north_east.y + 1) as usize;
    if count > MAX_AREA_TILES {
        return Err(fail("the airport's area takes too many tiles"));
    }
    let mut keys = Vec::with_capacity(count);
    for x in south_west.x..=north_east.x {
        for y in north_east.y..=south_west.y {
            keys.push(TileKey::new(VECTOR_ZOOM, x, y)?);
        }
    }
    keys.sort();
    Ok(keys)
}

/// Generates `airport`'s layout from exactly its area's tiles (`area`), all of one generation.
/// The layout is validated as the surface will read it; a layout that wouldn't validate is an
/// error here, never a partial layout.
pub fn generate(airport: &Airport, tiles: &[&VectorTile]) -> Result<GeneratedPavement> {
    generate_with(airport, tiles, &CONFIG)
}

pub(super) fn generate_with(
    airport: &Airport,
    tiles: &[&VectorTile],
    config: &Config,
) -> Result<GeneratedPavement> {
    let keys = area(airport)?;
    let mut by_key: BTreeMap<TileKey, &VectorTile> = BTreeMap::new();
    for &tile in tiles {
        if by_key.insert(tile.key, tile).is_some() {
            return Err(fail("a tile was given twice"));
        }
    }
    if !by_key.keys().copied().eq(keys.iter().copied()) {
        return Err(fail("the tiles are not the airport's area"));
    }
    let generation = &by_key[&keys[0]].generation;
    if generation.is_empty() || by_key.values().any(|t| &t.generation != generation) {
        return Err(fail("the tiles are not of one generation"));
    }
    let x0 = keys.iter().map(|k| k.x).min().unwrap_or(0);
    let y0 = keys.iter().map(|k| k.y).min().unwrap_or(0);
    let size = [
        (i64::from(keys.iter().map(|k| k.x).max().unwrap_or(0) - x0) + 1) * EXTENT,
        (i64::from(keys.iter().map(|k| k.y).max().unwrap_or(0) - y0) + 1) * EXTENT,
    ];
    // Each tile's offset in the area's own grid, whose origin is the area's north-west corner.
    let offset = |k: TileKey| [i64::from(k.x - x0) * EXTENT, i64::from(k.y - y0) * EXTENT];

    let mut report = GenerationReport { tiles: keys.len(), ..Default::default() };
    // Every aerodrome polygon piece, with its feature's id: the tiler cuts an aerodrome as it does
    // an apron, so its pieces in the other tiles are the same aerodrome.
    let mut aerodromes: Vec<(Option<u64>, Rings)> = Vec::new();
    let mut pieces: BTreeMap<u64, Vec<Piece>> = BTreeMap::new();
    for (&key, tile) in &by_key {
        let at = offset(key);
        for f in &tile.aeroways {
            if f.extent != EXTENT as u32 {
                return Err(fail("an aeroway layer's extent is not 4096"));
            }
            let class = f.attributes.class.as_deref();
            match (class, &f.geometry) {
                (Some("aerodrome"), TileGeometry::Polygons(polygons)) => {
                    for polygon in polygons {
                        let rings = std::iter::once(&polygon.exterior)
                            .chain(&polygon.holes)
                            .map(|r| {
                                r.iter()
                                    .map(|p| [f64::from(p.x) + at[0] as f64, f64::from(p.y) + at[1] as f64])
                                    .collect()
                            })
                            .collect();
                        aerodromes.push((f.id, rings));
                    }
                }
                (Some(class @ ("taxiway" | "apron")), geometry) => {
                    let fits = matches!(
                        (class, geometry),
                        ("taxiway", TileGeometry::Lines(_)) | ("apron", TileGeometry::Polygons(_))
                    );
                    match f.id.filter(|id| fits && matches!(id % 10, 2 | 3) && id / 10 > 0) {
                        Some(id) => pieces.entry(id).or_default().push(Piece {
                            key,
                            apron: class == "apron",
                            reference: f.attributes.reference.clone().filter(|r| r.len() <= 1024),
                            geometry,
                        }),
                        None => report.skipped += 1,
                    }
                }
                _ => {}
            }
        }
    }

    // The home aerodrome: the aerodrome feature holding the most of the airport's runway ends, at
    // least one, all its pieces (a piece without an id stands alone). A tie, or no feature
    // holding an end, leaves the whole area (review a7f5e590).
    let grid = |lat: f64, lon: f64| {
        [
            mercator_u(lon) * WORLD - (i64::from(x0) * EXTENT) as f64,
            mercator_v(lat) * WORLD - (i64::from(y0) * EXTENT) as f64,
        ]
    };
    // Each end once: a runway listed from both ends gives the same two points.
    let ends: BTreeSet<[u64; 2]> = airport
        .runways
        .iter()
        .flat_map(|r| [[r.lat, r.lon], [r.end_lat, r.end_lon]])
        .map(|p| p.map(|v| (v + 0.0).to_bits()))
        .collect();
    let ends: Vec<[f64; 2]> =
        ends.into_iter().map(|p| grid(f64::from_bits(p[0]), f64::from_bits(p[1]))).collect();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, (id, _)) in aerodromes.iter().enumerate() {
        match groups.iter_mut().find(|g| id.is_some() && aerodromes[g[0]].0 == *id) {
            Some(g) => g.push(i),
            None => groups.push(vec![i]),
        }
    }
    let held: Vec<usize> = groups
        .iter()
        .map(|g| ends.iter().filter(|&&e| g.iter().any(|&i| inside_rings(e, &aerodromes[i].1))).count())
        .collect();
    let most = held.iter().copied().max().unwrap_or(0);
    let home: Vec<&Rings> = match held.iter().filter(|&&n| n == most).count() {
        1 if most > 0 => {
            let g = &groups[held.iter().position(|&n| n == most).unwrap_or(0)];
            g.iter().map(|&i| &aerodromes[i].1).collect()
        }
        _ => Vec::new(),
    };
    report.aerodrome = !home.is_empty();
    let chosen = |p: [f64; 2]| {
        if home.is_empty() {
            (0.0..=size[0] as f64).contains(&p[0]) && (0.0..=size[1] as f64).contains(&p[1])
        } else {
            home.iter().any(|rings| inside_rings(p, rings))
        }
    };

    let unit = metres_per_radian(airport.lat)[1] * std::f64::consts::TAU / WORLD;
    let mut features: BTreeMap<(String, u64, u32), FeatureV2> = BTreeMap::new();
    for (id, mut list) in pieces {
        list.sort_by_key(|p| (p.key, p.first()));
        let selected = list.iter().any(|piece| {
            let at = offset(piece.key);
            piece.vertices().any(|p| chosen([f64::from(p.x) + at[0] as f64, f64::from(p.y) + at[1] as f64]))
        });
        if !selected {
            continue;
        }
        let kind = if id % 10 == 2 { "way" } else { "relation" };
        let osm = id / 10;
        let name = format!("{kind}/{osm}");
        let apron = list[0].apron;
        if list.iter().any(|p| p.apron != apron) {
            return Err(fail("a feature is both a taxiway and an apron"));
        }
        let mut tags =
            BTreeMap::from([("aeroway".to_owned(), if apron { "apron" } else { "taxiway" }.to_owned())]);
        if let Some(reference) = list.iter().find_map(|p| p.reference.clone()) {
            tags.insert("ref".to_owned(), reference);
        }
        let geometries: Vec<Geometry> = if apron {
            let (polygons, seam, doubled) = union(&list, &offset, size)?;
            report.doubled += doubled;
            if seam > 0.0 {
                report.seam_edge_m.push((name.clone(), seam * unit));
            }
            polygons
                .into_iter()
                .map(|rings| Geometry::Polygon {
                    rings: rings
                        .iter()
                        .map(|r| r.iter().chain(r.first()).map(|&p| geodetic(p, x0, y0)).collect())
                        .collect(),
                })
                .collect()
        } else {
            let lines = join(&list, &offset)?;
            if lines.len() > 1 {
                report.unjoined.push(name.clone());
            }
            lines
                .into_iter()
                .map(|line| Geometry::Corridor {
                    points: line.iter().map(|&p| geodetic(p, x0, y0)).collect(),
                    width_m: config.width_m,
                    width_inferred: true,
                    width_reason: WIDTH_REASON.to_owned(),
                })
                .collect()
        };
        for (part, geometry) in geometries.into_iter().enumerate() {
            report.vertices += match &geometry {
                Geometry::Corridor { points, .. } => points.len(),
                Geometry::Polygon { rings } => rings.iter().map(Vec::len).sum(),
            };
            let part = u32::try_from(part).map_err(|_| fail("too many parts"))?;
            let feature = FeatureV2 {
                source: SourceV2 { kind: kind.to_owned(), id: osm, part, tags: tags.clone() },
                material: Material {
                    name: config.material.to_owned(),
                    inferred: true,
                    reason: MATERIAL_REASON.to_owned(),
                },
                geometry,
            };
            features.insert((kind.to_owned(), osm, part), feature);
        }
    }
    if features.is_empty() {
        return Err(fail("the tiles hold no taxiway or apron for the airport"));
    }
    report.features = features.len();
    let data = DataV2 {
        schema: 2,
        airport: airport.icao.clone(),
        origin: [airport.lat / DEG, airport.lon / DEG],
        height: HEIGHT_RULE.to_owned(),
        license: "ODbL-1.0".to_owned(),
        attribution: ATTRIBUTION.to_owned(),
        provenance: Provenance {
            generator: GENERATOR.to_owned(),
            generation: generation.clone(),
            tiles: by_key
                .values()
                .map(|t| TileSource { z: t.key.z, x: t.key.x, y: t.key.y, sha256: t.content_hash.clone() })
                .collect(),
            width_m: config.width_m,
            width_reason: WIDTH_REASON.to_owned(),
            material: config.material.to_owned(),
            material_reason: MATERIAL_REASON.to_owned(),
        },
        features: features.into_values().collect(),
    };
    let json = serde_json::to_string(&data)?;
    Pavement::parse(&json, airport)?;
    Ok(GeneratedPavement { json, report })
}

/// One tile's piece of a taxiway or apron.
struct Piece<'a> {
    key: TileKey,
    apron: bool,
    reference: Option<String>,
    geometry: &'a TileGeometry,
}

impl Piece<'_> {
    fn vertices(&self) -> Box<dyn Iterator<Item = &TilePoint> + '_> {
        match self.geometry {
            TileGeometry::Lines(lines) => Box::new(lines.iter().flatten()),
            TileGeometry::Polygons(polygons) => {
                Box::new(polygons.iter().flat_map(|p| std::iter::once(&p.exterior).chain(&p.holes).flatten()))
            }
            TileGeometry::Points(points) => Box::new(points.iter()),
        }
    }
    /// The first vertex, to order a tile's pieces of one feature whatever order the tile has them.
    fn first(&self) -> Option<(i32, i32)> {
        self.vertices().next().map(|p| (p.x, p.y))
    }
}

/// Even-odd containment over a polygon's rings (exterior and holes, each implicitly closed).
fn inside_rings(p: [f64; 2], rings: &[Vec<[f64; 2]>]) -> bool {
    let mut yes = false;
    for ring in rings {
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) {
                yes = !yes;
            }
        }
    }
    yes
}

/// A point of the area's grid, `[latitude, longitude]` in degrees, as the bake's JSON has them.
fn geodetic(p: QPoint, x0: u32, y0: u32) -> [f64; 2] {
    let u = p[0].plus(i64::from(x0) * EXTENT).to_f64() / WORLD;
    let v = p[1].plus(i64::from(y0) * EXTENT).to_f64() / WORLD;
    [inverse_mercator_v(v) / DEG, (u * std::f64::consts::TAU - std::f64::consts::PI) / DEG]
}

/// An exact rational: `n / d`, `d` positive, in lowest terms, so equal values compare equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Q {
    n: i128,
    d: i128,
}
type QPoint = [Q; 2];
/// A polygon, its exterior ring first, then its holes.
type QPolygon = Vec<Vec<QPoint>>;
/// A polygon's rings in the area's grid, floating point, for the containment tests.
type Rings = Vec<Vec<[f64; 2]>>;
/// The edges lying on each tile line, by (axis, coordinate): where they start and end along the
/// line, and which way they run.
type LineEdges = BTreeMap<(usize, Q), Vec<(Q, Q, i32)>>;

fn checked(v: Option<i128>) -> Result<i128> {
    v.ok_or_else(|| fail("pavement arithmetic overflowed"))
}
fn gcd(mut a: i128, mut b: i128) -> i128 {
    (a, b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Q {
    fn int(v: i64) -> Self {
        Self { n: i128::from(v), d: 1 }
    }
    fn new(n: i128, d: i128) -> Result<Self> {
        if d == 0 {
            return Err(fail("pavement arithmetic divided by zero"));
        }
        let g = gcd(n, d).max(1);
        let (n, d) = (n / g, d / g);
        Ok(if d < 0 { Self { n: -n, d: -d } } else { Self { n, d } })
    }
    fn add(self, o: Self) -> Result<Self> {
        let n = checked(checked(self.n.checked_mul(o.d))?.checked_add(checked(o.n.checked_mul(self.d))?))?;
        Self::new(n, checked(self.d.checked_mul(o.d))?)
    }
    fn sub(self, o: Self) -> Result<Self> {
        self.add(Self { n: -o.n, d: o.d })
    }
    fn mul(self, o: Self) -> Result<Self> {
        Self::new(checked(self.n.checked_mul(o.n))?, checked(self.d.checked_mul(o.d))?)
    }
    fn div(self, o: Self) -> Result<Self> {
        Self::new(checked(self.n.checked_mul(o.d))?, checked(self.d.checked_mul(o.n))?)
    }
    /// `self + v` for an integer `v`, which cannot overflow for the grid's magnitudes.
    fn plus(self, v: i64) -> Self {
        Self { n: self.n + i128::from(v) * self.d, d: self.d }
    }
    fn to_f64(self) -> f64 {
        self.n as f64 / self.d as f64
    }
    /// Whether this is a whole multiple of `EXTENT`: a coordinate of a tile line.
    fn on_tile_line(self) -> bool {
        self.d == 1 && self.n.rem_euclid(i128::from(EXTENT)) == 0
    }
}

impl Ord for Q {
    fn cmp(&self, o: &Self) -> Ordering {
        match (self.n.checked_mul(o.d), o.n.checked_mul(self.d)) {
            (Some(a), Some(b)) => a.cmp(&b),
            _ => self.to_f64().total_cmp(&o.to_f64()),
        }
    }
}
impl PartialOrd for Q {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

fn qpoint(p: &TilePoint, at: [i64; 2]) -> QPoint {
    [Q::int(i64::from(p.x) + at[0]), Q::int(i64::from(p.y) + at[1])]
}
/// Where the segment `a`→`b` crosses the line `axis = c`; `a` and `b` lie on either side of it.
fn crossing(a: QPoint, b: QPoint, axis: usize, c: Q) -> Result<QPoint> {
    let t = c.sub(a[axis])?.div(b[axis].sub(a[axis])?)?;
    let other = 1 - axis;
    let mut p = [c, c];
    p[other] = a[other].add(b[other].sub(a[other])?.mul(t)?)?;
    Ok(p)
}

/// Sutherland–Hodgman: the ring (implicitly closed) clipped to a tile's square, `lo` and `hi`
/// its corners in the area's grid. The result may run along the square's edges.
fn clip_ring(ring: Vec<QPoint>, lo: [Q; 2], hi: [Q; 2]) -> Result<Vec<QPoint>> {
    let mut ring = ring;
    for (axis, c, keep_above) in [(0, lo[0], true), (0, hi[0], false), (1, lo[1], true), (1, hi[1], false)] {
        let inside = |p: &QPoint| if keep_above { p[axis] >= c } else { p[axis] <= c };
        let mut out = Vec::with_capacity(ring.len() + 4);
        for i in 0..ring.len() {
            let (s, e) = (ring[(i + ring.len() - 1) % ring.len()], ring[i]);
            match (inside(&s), inside(&e)) {
                (true, true) => out.push(e),
                (true, false) => out.push(crossing(s, e, axis, c)?),
                (false, true) => {
                    out.push(crossing(s, e, axis, c)?);
                    out.push(e);
                }
                (false, false) => {}
            }
        }
        out.dedup();
        while out.len() > 1 && out.first() == out.last() {
            out.pop();
        }
        ring = out;
        if ring.len() < 3 {
            return Ok(Vec::new());
        }
    }
    Ok(ring)
}

/// A tile's square in the area's grid.
fn square(at: [i64; 2]) -> ([Q; 2], [Q; 2]) {
    ([Q::int(at[0]), Q::int(at[1])], [Q::int(at[0] + EXTENT), Q::int(at[1] + EXTENT)])
}

/// The tile line an edge lies along, as (axis held fixed, its value), if it lies along one.
fn tile_line(a: QPoint, b: QPoint) -> Option<(usize, Q)> {
    (0..2).find(|&axis| a[axis] == b[axis] && a[axis].on_tile_line()).map(|axis| (axis, a[axis]))
}

/// An apron's pieces put back together: its polygons (exterior ring first, then its holes, each
/// implicitly closed and starting at its least vertex, in order), the length of ring edge left on
/// tile lines inside the area, grid units, and the stretches of tile line covered twice.
fn union(
    pieces: &[Piece],
    offset: &dyn Fn(TileKey) -> [i64; 2],
    size: [i64; 2],
) -> Result<(Vec<QPolygon>, f64, usize)> {
    let mut edges: Vec<(QPoint, QPoint)> = Vec::new();
    let mut lines: LineEdges = BTreeMap::new();
    for piece in pieces {
        let TileGeometry::Polygons(polygons) = piece.geometry else { continue };
        let at = offset(piece.key);
        let (lo, hi) = square(at);
        for polygon in polygons {
            for ring in std::iter::once(&polygon.exterior).chain(&polygon.holes) {
                let ring = clip_ring(ring.iter().map(|p| qpoint(p, at)).collect(), lo, hi)?;
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    match tile_line(a, b) {
                        Some((axis, c)) => {
                            let along = 1 - axis;
                            let sign = if b[along] > a[along] { 1 } else { -1 };
                            lines.entry((axis, c)).or_default().push((
                                a[along].min(b[along]),
                                a[along].max(b[along]),
                                sign,
                            ));
                        }
                        None => edges.push((a, b)),
                    }
                }
            }
        }
    }
    // Along each tile line, what the pieces' edges there come to: where two pieces meet they run
    // opposite ways and cancel; where only one reaches, its edge stays.
    let mut doubled = 0;
    let mut seam = 0.0;
    for ((axis, c), spans) in &lines {
        let mut cuts: Vec<Q> = spans.iter().flat_map(|&(lo, hi, _)| [lo, hi]).collect();
        cuts.sort();
        cuts.dedup();
        let mut run: Option<(Q, Q, i32)> = None;
        let mut emit = |run: Option<(Q, Q, i32)>, edges: &mut Vec<(QPoint, QPoint)>| {
            if let Some((lo, hi, sign)) = run {
                let at = |v: Q| if *axis == 0 { [*c, v] } else { [v, *c] };
                let (a, b) = if sign > 0 { (at(lo), at(hi)) } else { (at(hi), at(lo)) };
                edges.push((a, b));
                let interior = c.n > 0 && c.n < i128::from(size[*axis]);
                if interior {
                    seam += hi.to_f64() - lo.to_f64();
                }
            }
        };
        for w in cuts.windows(2) {
            let net: i32 = spans.iter().filter(|&&(lo, hi, _)| lo <= w[0] && hi >= w[1]).map(|s| s.2).sum();
            if net.abs() > 1 {
                doubled += 1;
            }
            let sign = net.signum();
            match run {
                Some((lo, hi, s)) if s == sign && hi == w[0] => run = Some((lo, w[1], s)),
                _ => {
                    emit(run.take(), &mut edges);
                    run = (sign != 0).then_some((w[0], w[1], sign));
                }
            }
        }
        emit(run, &mut edges);
    }
    let rings = rings(edges)?;
    // Exteriors run one way (positive area, as the tiles have them), holes the other.
    let area = |r: &Vec<QPoint>| -> f64 {
        (0..r.len())
            .map(|i| {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                a[0].to_f64() * b[1].to_f64() - b[0].to_f64() * a[1].to_f64()
            })
            .sum::<f64>()
            / 2.0
    };
    let (mut exteriors, mut holes) = (Vec::new(), Vec::new());
    for ring in rings {
        let a = area(&ring);
        if a > 0.0 {
            exteriors.push((a, ring, Vec::new()));
        } else if a < 0.0 {
            holes.push(ring);
        }
    }
    // A hole's test point is a vertex no outer ring has: where a hole touches its ring, the vertex
    // they share is on both.
    let corners: std::collections::BTreeSet<QPoint> =
        exteriors.iter().flat_map(|(_, ring, _)| ring.iter().copied()).collect();
    for hole in holes {
        let v = hole.iter().find(|&v| !corners.contains(v)).unwrap_or(&hole[0]);
        let p = [v[0].to_f64(), v[1].to_f64()];
        let owner = exteriors
            .iter_mut()
            .filter(|(_, ring, _)| {
                let ring: Vec<[f64; 2]> = ring.iter().map(|q| [q[0].to_f64(), q[1].to_f64()]).collect();
                inside_rings(p, &[ring])
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .ok_or_else(|| fail("an apron hole lies in no exterior"))?;
        owner.2.push(hole);
    }
    let mut polygons: Vec<QPolygon> = exteriors
        .into_iter()
        .map(|(_, exterior, mut holes)| {
            holes.sort_by(|a, b| a[0].cmp(&b[0]));
            std::iter::once(exterior).chain(holes).collect()
        })
        .collect();
    polygons.sort_by(|a, b| a[0][0].cmp(&b[0][0]));
    Ok((polygons, seam, doubled))
}

/// Rings rebuilt from directed edges, each implicitly closed, with the vertices that mend a cut
/// dropped, and starting at its least vertex. Where several edges leave one vertex, the walk takes
/// the leftmost turn, which keeps outer rings that touch there apart; a hole touching its ring
/// there is walked into and back out of, and `split` takes it apart again.
fn rings(edges: Vec<(QPoint, QPoint)>) -> Result<Vec<Vec<QPoint>>> {
    let mut out: BTreeMap<QPoint, Vec<QPoint>> = BTreeMap::new();
    for (a, b) in edges {
        if a != b {
            out.entry(a).or_default().push(b);
        }
    }
    for ends in out.values_mut() {
        ends.sort();
    }
    let f = |p: QPoint| [p[0].to_f64(), p[1].to_f64()];
    let mut rings = Vec::new();
    while let Some((&start, _)) = out.iter().find(|(_, ends)| !ends.is_empty()) {
        let mut ring = vec![start];
        let mut prev = start;
        let mut cur = out.get_mut(&start).unwrap().remove(0);
        let mut steps = 0;
        while cur != start {
            steps += 1;
            if steps > 1 << 20 {
                return Err(fail("an apron ring does not close"));
            }
            ring.push(cur);
            let ends =
                out.get_mut(&cur).filter(|e| !e.is_empty()).ok_or_else(|| fail("an apron ring is open"))?;
            let pick = if ends.len() == 1 {
                0
            } else {
                let (p, c) = (f(prev), f(cur));
                let d1 = [c[0] - p[0], c[1] - p[1]];
                // A pseudo-angle of each turn, monotone in its angle from -pi to pi: leftmost last.
                let turn = |e: &QPoint| {
                    let e = f(*e);
                    let d2 = [e[0] - c[0], e[1] - c[1]];
                    let cross = d1[0] * d2[1] - d1[1] * d2[0];
                    let dot = d1[0] * d2[0] + d1[1] * d2[1];
                    let r = 1.0 - dot / (cross.abs() + dot.abs());
                    if cross >= 0.0 { r } else { -r }
                };
                (0..ends.len()).max_by(|&a, &b| turn(&ends[a]).total_cmp(&turn(&ends[b]))).unwrap()
            };
            prev = cur;
            cur = ends.remove(pick);
        }
        for ring in split(ring) {
            let ring = mend(ring);
            if ring.len() >= 3 {
                rings.push(ring);
            }
        }
    }
    Ok(rings)
}

/// A closed walk taken apart where it passes a vertex twice: each loop between the two visits is
/// a ring of its own (a hole that touches its ring at the vertex), and so is what is left.
fn split(walk: Vec<QPoint>) -> Vec<Vec<QPoint>> {
    let mut loops = Vec::new();
    let mut stack: Vec<QPoint> = Vec::with_capacity(walk.len());
    let mut at: BTreeMap<QPoint, usize> = BTreeMap::new();
    for v in walk {
        if let Some(&k) = at.get(&v) {
            for u in &stack[k + 1..] {
                at.remove(u);
            }
            loops.push(stack.drain(k..).collect());
        }
        at.insert(v, stack.len());
        stack.push(v);
    }
    loops.push(stack);
    loops
}

/// A closed ring without the vertices on tile lines that lie on the line through their
/// neighbours, rotated to start at its least vertex.
fn mend(mut ring: Vec<QPoint>) -> Vec<QPoint> {
    let mut i = 0;
    while ring.len() > 3 && i < ring.len() {
        let n = ring.len();
        let (a, v, b) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        if (v[0].on_tile_line() || v[1].on_tile_line()) && collinear(a, v, b) {
            ring.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    let least = (0..ring.len()).min_by(|&a, &b| ring[a].cmp(&ring[b])).unwrap_or(0);
    ring.rotate_left(least);
    ring
}

/// Whether `v` lies between `a` and `b`, within `COLLINEAR` of the line through them.
fn collinear(a: QPoint, v: QPoint, b: QPoint) -> bool {
    let [a, v, b] = [a, v, b].map(|p| [p[0].to_f64(), p[1].to_f64()]);
    let ab = [b[0] - a[0], b[1] - a[1]];
    let av = [v[0] - a[0], v[1] - a[1]];
    let length = (ab[0] * ab[0] + ab[1] * ab[1]).sqrt();
    let t = av[0] * ab[0] + av[1] * ab[1];
    length > 0.0
        && (ab[0] * av[1] - ab[1] * av[0]).abs() <= COLLINEAR * length
        && t > 0.0
        && t < length * length
}

/// Liang–Barsky: the part of the segment `a`→`b` inside the square, if any.
fn clip_segment(a: QPoint, b: QPoint, lo: [Q; 2], hi: [Q; 2]) -> Result<Option<(QPoint, QPoint)>> {
    let (mut t0, mut t1) = (Q::int(0), Q::int(1));
    for axis in 0..2 {
        let d = b[axis].sub(a[axis])?;
        for (p, q) in [(Q { n: -d.n, d: d.d }, a[axis].sub(lo[axis])?), (d, hi[axis].sub(a[axis])?)] {
            if p.n == 0 {
                if q.n < 0 {
                    return Ok(None);
                }
                continue;
            }
            let r = q.div(p)?;
            if p.n < 0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    if t0 > t1 {
        return Ok(None);
    }
    let at = |t: Q| -> Result<QPoint> {
        Ok([a[0].add(b[0].sub(a[0])?.mul(t)?)?, a[1].add(b[1].sub(a[1])?.mul(t)?)?])
    };
    Ok(Some((at(t0)?, at(t1)?)))
}

/// A taxiway's pieces put back together: each clipped to its tile's square, then joined end to
/// start where the ends meet, exactly or within `JOIN_TOLERANCE` on one tile line. Lines are in
/// order of their first vertex; more than one means a seam didn't join.
fn join(pieces: &[Piece], offset: &dyn Fn(TileKey) -> [i64; 2]) -> Result<Vec<Vec<QPoint>>> {
    let mut lines: Vec<Vec<QPoint>> = Vec::new();
    for piece in pieces {
        let TileGeometry::Lines(parts) = piece.geometry else { continue };
        let at = offset(piece.key);
        let (lo, hi) = square(at);
        for part in parts {
            let mut current: Vec<QPoint> = Vec::new();
            for w in part.windows(2) {
                match clip_segment(qpoint(&w[0], at), qpoint(&w[1], at), lo, hi)? {
                    Some((a, b)) if a != b => {
                        if current.last() != Some(&a) {
                            if current.len() >= 2 {
                                lines.push(std::mem::take(&mut current));
                            }
                            current = vec![a];
                        }
                        current.push(b);
                    }
                    _ => {
                        if current.len() >= 2 {
                            lines.push(std::mem::take(&mut current));
                        }
                        current.clear();
                    }
                }
            }
            if current.len() >= 2 {
                lines.push(current);
            }
        }
    }
    lines.sort_by(|a, b| a[0].cmp(&b[0]).then_with(|| a.len().cmp(&b.len())));
    let near = |a: QPoint, b: QPoint| {
        let same_line = (0..2).any(|axis| a[axis] == b[axis] && a[axis].on_tile_line());
        let (a, b) = ([a[0].to_f64(), a[1].to_f64()], [b[0].to_f64(), b[1].to_f64()]);
        same_line && ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt() <= JOIN_TOLERANCE
    };
    for exact in [true, false] {
        'join: loop {
            for i in 0..lines.len() {
                for j in 0..lines.len() {
                    let (end, start) = (*lines[i].last().unwrap(), lines[j][0]);
                    if i != j && (end == start || !exact && near(end, start)) {
                        let tail = lines.remove(j);
                        let i = if j < i { i - 1 } else { i };
                        lines[i].extend_from_slice(&tail[1..]);
                        continue 'join;
                    }
                }
            }
            break;
        }
    }
    Ok(lines
        .into_iter()
        .map(|line| {
            let mut out: Vec<QPoint> = Vec::with_capacity(line.len());
            for (k, &v) in line.iter().enumerate() {
                let mended = k > 0
                    && k + 1 < line.len()
                    && (v[0].on_tile_line() || v[1].on_tile_line())
                    && collinear(*out.last().unwrap(), v, line[k + 1]);
                if !mended {
                    out.push(v);
                }
            }
            out
        })
        .collect())
}

#[cfg(test)]
mod tests;
