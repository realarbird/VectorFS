//! Offline, separately licensed airport pavement shared by terrain and contact sampling.
use crate::{
    airports::{Airport, Runway, metres_per_radian},
    error::WorldError,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use vfs_core::{
    flight_model::GroundMaterial,
    math::{DEG, clamp, hypot, smoothstep},
};

pub const ATTRIBUTION: &str =
    "Airport pavement: © OpenStreetMap contributors (ODbL); openstreetmap.org/copyright";
const BLEND: f64 = 10.0;
type Point = [f64; 2];
type Result<T> = std::result::Result<T, WorldError>;
fn invalid() -> WorldError {
    WorldError::Pavement("invalid offline pavement data")
}
fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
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
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Material {
    name: String,
    inferred: bool,
    reason: String,
}
#[derive(Deserialize)]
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
    Corridor { points: Vec<Point>, radius: f64, bounds: Bounds },
    Polygon { rings: Vec<Vec<Point>>, bounds: Bounds },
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
impl Shape {
    fn distance(&self, p: Point) -> Option<f64> {
        match self {
            Self::Corridor { points, radius, bounds } if bounds.contains(p) => Some(
                points
                    .windows(2)
                    .map(|e| segment_distance(p, e[0], e[1]) - radius)
                    .fold(f64::INFINITY, f64::min),
            ),
            Self::Polygon { rings, bounds } if bounds.contains(p) => {
                let distance = rings
                    .iter()
                    .flat_map(|r| r.windows(2))
                    .map(|e| segment_distance(p, e[0], e[1]))
                    .fold(f64::INFINITY, f64::min);
                let paved = inside(p, &rings[0]) && !rings[1..].iter().any(|r| inside(p, r));
                Some(if paved { -distance } else { distance })
            }
            _ => None,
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
    plane: Plane,
}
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

    pub fn taxiways(&self) -> &[Taxiway] {
        &self.taxiways
    }

    pub fn aprons(&self) -> &[Apron] {
        &self.aprons
    }

    /// Whether the point is on taxiway or apron pavement: the footprint that also carries the
    /// paved friction class.
    pub fn paved(&self, lat: f64, lon: f64) -> bool {
        self.pavement.distance(lat, lon).is_some_and(|d| d <= 0.0)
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
    /// Parses and validates a bake, also returning its taxiway centrelines and aprons for drawing.
    fn parse_layout(bytes: &str, airport: &Airport) -> Result<(Self, Vec<Taxiway>, Vec<Apron>)> {
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(invalid());
        }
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
        let valid_geo =
            |p: Point| p.into_iter().all(f64::is_finite) && p[0].abs() <= 85.0 && p[1].abs() <= 180.0;
        if !valid_geo(data.origin) {
            return Err(invalid());
        }
        let origin = [data.origin[0] * DEG, data.origin[1] * DEG];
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
        let reference = airport.runways.iter().find(|r| r.id == data.reference_runway).ok_or_else(invalid)?;
        project([reference.lat / DEG, reference.lon / DEG])?;
        project([reference.end_lat / DEG, reference.end_lon / DEG])?;
        let plane = Plane::new(reference);
        if !plane.length.is_finite()
            || plane.length <= 0.0
            || ![plane.h0, plane.h1].into_iter().all(f64::is_finite)
        {
            return Err(invalid());
        }
        let mut shapes = Vec::new();
        let mut explicit = Vec::new();
        let mut taxiways = Vec::new();
        let mut aprons = Vec::new();
        let mut seen = BTreeSet::new();
        let mut count = 0;
        for feature in data.features {
            let s = feature.source;
            if !["way", "relation"].contains(&s.kind.as_str())
                || s.id == 0
                || !seen.insert((s.kind, s.id))
                || s.version == 0
                || s.timestamp.is_empty()
                || s.timestamp.len() > 128
                || s.tags.len() > 16
                || s.tags.iter().any(|(k, v)| k.len() > 64 || v.len() > 1024)
                || !s.tags.get("aeroway").is_some_and(|v| v == "taxiway" || v == "apron")
            {
                return Err(invalid());
            }
            let m = feature.material;
            if !["asphalt", "concrete"].contains(&m.name.as_str())
                || m.reason.is_empty()
                || m.reason.len() > 1024
                || !m.inferred && s.tags.get("surface") != Some(&m.name)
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
                if input.len() > 8192 || count > 65536 {
                    return Err(invalid());
                }
                input.into_iter().map(project).collect()
            };
            shapes.push(match feature.geometry {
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
                    if s.tags.get("aeroway").is_some_and(|v| v == "taxiway") {
                        taxiways.push(Taxiway {
                            name: s.tags.get("ref").cloned(),
                            points: geodetic,
                            width_m,
                        });
                    }
                    let radius = width_m / 2.0;
                    let bounds = Bounds::of(points.iter().copied(), radius + BLEND);
                    Shape::Corridor { points, radius, bounds }
                }
                Geometry::Polygon { rings: input } => {
                    if input.is_empty() || input.len() > 64 {
                        return Err(invalid());
                    }
                    let geodetic = input
                        .iter()
                        .map(|ring| ring.iter().map(|p| [p[0] * DEG, p[1] * DEG]).collect())
                        .collect();
                    let rings: Vec<_> = input.into_iter().map(&mut points).collect::<Result<_>>()?;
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
                    let bounds = Bounds::of(rings[0].iter().copied(), BLEND);
                    if s.tags.get("aeroway").is_some_and(|v| v == "apron") {
                        aprons.push(Apron { name: s.tags.get("ref").cloned(), rings: geodetic });
                    }
                    Shape::Polygon { rings, bounds }
                }
            });
        }
        let bounds = Bounds::of(
            shapes.iter().flat_map(|s| {
                let b = match s {
                    Shape::Corridor { bounds, .. } | Shape::Polygon { bounds, .. } => bounds,
                };
                [b.lo, b.hi]
            }),
            0.0,
        );
        let pavement = Self {
            hash: format!("{:x}", Sha256::digest(bytes.as_bytes())),
            origin,
            metres,
            bounds,
            shapes,
            explicit,
            plane,
        };
        Ok((pavement, taxiways, aprons))
    }
    pub(crate) fn hash(&self) -> &str {
        &self.hash
    }
    /// Signed distance to the nearest pavement edge, negative on pavement; `None` far from any.
    /// Drawing only: `influence` keeps its own arithmetic so the surface's bits cannot move.
    fn distance(&self, lat: f64, lon: f64) -> Option<f64> {
        let p = [(lon - self.origin[1]) * self.metres[1], (lat - self.origin[0]) * self.metres[0]];
        if !self.bounds.contains(p) {
            return None;
        }
        self.shapes.iter().filter_map(|s| s.distance(p)).reduce(f64::min)
    }
    pub(crate) fn influence(&self, lat: f64, lon: f64) -> Option<Influence> {
        let p = [(lon - self.origin[1]) * self.metres[1], (lat - self.origin[0]) * self.metres[0]];
        if !self.bounds.contains(p) {
            return None;
        }
        let d = self.shapes.iter().filter_map(|s| s.distance(p)).fold(f64::INFINITY, f64::min);
        if d >= BLEND {
            return None;
        }
        Some(Influence {
            height: self.plane.height(lat, lon),
            weight: 1.0 - smoothstep(0.0, BLEND, d.max(0.0)),
            paved: d <= 0.0,
        })
    }
    /// The material every feature paving the point names by its `surface` tag, where they all
    /// carry one and agree; None where no feature paves it, or any paving feature is inferred,
    /// or two disagree. Paving is `influence`'s test, a signed distance of at most zero.
    pub(crate) fn explicit_material(&self, lat: f64, lon: f64) -> Option<GroundMaterial> {
        let p = [(lon - self.origin[1]) * self.metres[1], (lat - self.origin[0]) * self.metres[0]];
        if !self.bounds.contains(p) {
            return None;
        }
        let mut answer = None;
        for (shape, material) in self.shapes.iter().zip(&self.explicit) {
            if shape.distance(p).is_some_and(|d| d <= 0.0) {
                let material = (*material)?;
                if answer.is_some_and(|a| a != material) {
                    return None;
                }
                answer = Some(material);
            }
        }
        answer
    }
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
        let shape = Shape::Corridor { points, radius: 10.0, bounds };
        assert!(shape.distance([-9.0, 0.0]).unwrap() < 0.0);
        assert!(shape.distance([-11.0, 0.0]).unwrap() > 0.0);
        assert!(shape.distance([106.0, -6.0]).unwrap() < 0.0);
        assert!(shape.distance([108.0, -8.0]).unwrap() > 0.0);
        let rings = vec![
            vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0], [0.0, 0.0]],
            vec![[40.0, 40.0], [60.0, 40.0], [60.0, 60.0], [40.0, 60.0], [40.0, 40.0]],
        ];
        let bounds = Bounds::of(rings[0].iter().copied(), BLEND);
        let polygon = Shape::Polygon { rings, bounds };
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
        assert!(!p.influence(lat, lon).is_some_and(|q| q.paved), "the terminal exclusion must remain a hole");
        let mut s = surface(1960.0);
        s.set_airport(&a).unwrap();
        assert_eq!(s.sample(lat, lon).surface, TerrainSurface::Grass);
    }
}
