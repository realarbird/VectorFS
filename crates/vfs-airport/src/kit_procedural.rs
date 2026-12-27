//! Tier 2 procedural airport fixture placement (`procedural_kit`) and exact 2D polygon/strip
//! clearance geometry shared with `kit`'s placement tests.
//!
//! For airports with no curated `layout.toml`, places the windsocks that OpenStreetMap has there
//! (docs/design/m8-real-windsocks.md), from the shared common kit's `common_windsock.glb`, once
//! pavement and building footprints settle. An airport with none has one at a deterministic place
//! by its longest runway, and a lit one a rotating beacon (`common_beacon_tower.glb`). Neither is
//! at the featured table airports, so each changes once in its own reviewed Step 6c.

use std::cell::OnceCell;
use std::ops::Range;

use vfs_core::math::DEG;
use vfs_world::airports::{Airport, metres_per_radian};
use vfs_world::pavement::{Apron, PavementLayout, Taxiway};
use vfs_world::windsocks::{Windsock, windsocks_at};

use crate::geometry::strips;
use crate::kit::{EmissionProfile, Layout, RunwayFrame, RunwaySpec, StructureSpec, footprint_corners_at};

/// Featured table airports where nothing is placed by a guess, so each changes only in its own
/// Step 6c with dedicated user sign-off.
pub const FEATURED_AIRPORT_ICAOS: &[&str] = &["KJAC", "KBOS", "KJFK", "KLAX", "EGLL", "RJTT"];

/// Runway paved shoulder width outside the painted strip edge, in metres (`geometry::EDGE_LIGHT_SETBACK`).
pub const RUNWAY_SHOULDER_M: f64 = 3.0;
/// Minimum clearance from the windsock footprint to every runway strip edge (including shoulder), metres.
pub const WINDSOCK_RUNWAY_CLEARANCE_M: f64 = 20.0;
/// Minimum clearance from the windsock footprint to every settled pavement polygon/taxiway edge, metres.
pub const WINDSOCK_PAVEMENT_CLEARANCE_M: f64 = 20.0;
/// Minimum clearance from the windsock footprint to every settled OSM building footprint, metres.
pub const WINDSOCK_BUILDING_CLEARANCE_M: f64 = 10.0;
/// Minimum clearance from the beacon tower footprint to every runway centerline (ICAO Annex 14 / FAA C/D-III), metres.
pub const BEACON_CENTERLINE_CLEARANCE_M: f64 = 150.0;
/// Minimum clearance from the beacon tower footprint to every settled pavement polygon/taxiway edge, metres.
pub const BEACON_PAVEMENT_CLEARANCE_M: f64 = 25.0;
/// Minimum clearance from the beacon tower footprint to every settled OSM building footprint, metres.
pub const BEACON_BUILDING_CLEARANCE_M: f64 = 10.0;
/// How far the footprint of a fixture placed by a guess is from water at least, metres.
pub const FIXTURE_WATER_CLEARANCE_M: f64 = 10.0;
/// Minimum separation between procedurally placed fixtures so they never crowd each other, metres.
const FIXTURE_PAIR_CLEARANCE_M: f64 = 20.0;

const WINDSOCK_FOOTPRINT_X_M: f64 = 6.0;
const WINDSOCK_FOOTPRINT_Z_M: f64 = 4.2;
const WINDSOCK_HEIGHT_Y_M: f64 = 6.8;
/// How wide a square the foot of a windsock's mast takes, metres.
const MAST_FOOT_M: f64 = 1.0;
/// What the id of a windsock that OpenStreetMap has starts with, before its node's number.
pub const MAPPED_WINDSOCK: &str = "osm_windsock_";

const BEACON_FOOTPRINT_X_M: f64 = 6.0;
const BEACON_FOOTPRINT_Z_M: f64 = 6.0;
const BEACON_HEIGHT_Y_M: f64 = 18.0;

/// Returns `true` if `icao` is one of the six featured table airports, where nothing is guessed.
pub fn is_featured_airport(icao: &str) -> bool {
    FEATURED_AIRPORT_ICAOS.iter().any(|featured| icao.eq_ignore_ascii_case(featured))
}

/// Horizontal geodetic polygon footprint (`[(lat_rad, lon_rad), ...]`) of a settled OSM building.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildingFootprint {
    /// Geodetic vertices `(lat_rad, lon_rad)` in ring order (open or closed).
    pub ring: Vec<(f64, f64)>,
}

/// A settled piece of OSM water: its outline, then the outlines of the land in it, as
/// `(lat_rad, lon_rad)`. An airport's whole island is such a piece of land.
#[derive(Debug, Clone, PartialEq)]
pub struct WaterOutline {
    pub rings: Vec<Vec<(f64, f64)>>,
}

/// The box round some outlines: its least and its greatest latitude and longitude, radians.
#[derive(Debug, Clone, Copy, PartialEq)]
struct GeoBox {
    low: (f64, f64),
    high: (f64, f64),
}

impl GeoBox {
    /// A coordinate that's no number is in no box: comparing leaves it out by itself, and is quicker than
    /// `f64::min`. A tile has thousands of corners.
    fn round<'a>(rings: impl Iterator<Item = &'a Vec<(f64, f64)>>) -> Self {
        let (mut low, mut high) = ((f64::INFINITY, f64::INFINITY), (f64::NEG_INFINITY, f64::NEG_INFINITY));
        for ring in rings {
            for &(lat, lon) in ring {
                low = (if lat < low.0 { lat } else { low.0 }, if lon < low.1 { lon } else { low.1 });
                high = (if lat > high.0 { lat } else { high.0 }, if lon > high.1 { lon } else { high.1 });
            }
        }
        Self { low, high }
    }

    fn of_buildings(buildings: &[BuildingFootprint]) -> Self {
        Self::round(buildings.iter().map(|b| &b.ring))
    }

    fn of_water<'a>(water: impl Iterator<Item = &'a WaterOutline>) -> Self {
        Self::round(water.flat_map(|w| &w.rings))
    }
}

/// What one map tile has near an airport, with the box round its buildings and the one round its water.
/// They're made as the tile comes, so that the frame that starts a flight only looks at the tiles near
/// the places it tries (docs/design/m8-start-frame.md).
#[derive(Debug, Clone, PartialEq)]
pub struct NearTile {
    buildings: Vec<BuildingFootprint>,
    water: Vec<WaterOutline>,
    built: GeoBox,
    wet: GeoBox,
}

impl NearTile {
    pub fn new(buildings: Vec<BuildingFootprint>, water: Vec<WaterOutline>) -> Self {
        let (built, wet) = (GeoBox::of_buildings(&buildings), GeoBox::of_water(water.iter()));
        Self { buildings, water, built, wet }
    }

    pub fn buildings(&self) -> &[BuildingFootprint] {
        &self.buildings
    }

    pub fn water(&self) -> &[WaterOutline] {
        &self.water
    }
}

/// What the airport's settled tiles have near it besides its pavement: whole tiles, or outlines by
/// themselves.
#[derive(Debug, Clone, Copy, Default)]
pub struct Near<'a> {
    pub buildings: &'a [BuildingFootprint],
    pub water: &'a [&'a WaterOutline],
    pub tiles: &'a [&'a NearTile],
}

impl<'a> Near<'a> {
    /// Buildings, and no water known.
    pub fn buildings(buildings: &'a [BuildingFootprint]) -> Self {
        Self { buildings, ..Self::default() }
    }

    pub fn tiles(tiles: &'a [&'a NearTile]) -> Self {
        Self { tiles, ..Self::default() }
    }
}

/// Borrowed view of settled taxiway corridors and apron polygons used for procedural clearance checks.
#[derive(Debug, Clone, Copy, Default)]
pub struct PavementObstacles<'a> {
    pub taxiways: &'a [Taxiway],
    pub aprons: &'a [Apron],
}

impl<'a> From<&'a PavementLayout> for PavementObstacles<'a> {
    fn from(layout: &'a PavementLayout) -> Self {
        Self { taxiways: layout.taxiways(), aprons: layout.aprons() }
    }
}

/// Computes a deterministic Tier 2 procedural layout (its mapped windsocks or else one, and a
/// rotating beacon tower, from `airports/common/kit/`) for an airport once pavement and building
/// footprints have settled.
///
/// Returns an empty schema-2 [`Layout`] (zero structures) when:
/// - `settled` is `false` (fixtures are placed once per flight from settled data only),
/// - `airport` has no valid catalogue runway strips,
/// - `airport` is one of the six [`FEATURED_AIRPORT_ICAOS`] and has no windsock mapped, or
/// - no candidate spot satisfies every runway, pavement, building and water clearance bound.
///
/// When `pavement` is `None` (offline or refused pavement), clears runway strips and what's `near`
/// only.
pub fn procedural_kit(
    airport: &Airport,
    pavement: Option<&PavementLayout>,
    near: Near<'_>,
    settled: bool,
) -> Layout {
    procedural_kit_with_obstacles(airport, pavement.map(PavementObstacles::from), near, settled)
}

/// Same as [`procedural_kit`], accepting borrowed [`PavementObstacles`] directly (for synthetic
/// tests or callers holding taxiway/apron slices outside [`PavementLayout`]).
pub fn procedural_kit_with_obstacles(
    airport: &Airport,
    pavement: Option<PavementObstacles<'_>>,
    near: Near<'_>,
    settled: bool,
) -> Layout {
    let mut layout = empty_schema2_layout(airport);
    if !settled {
        return layout;
    }
    let Some((primary_frame, obstacles)) = ProjectedObstacles::build(airport, pavement, near) else {
        return layout;
    };

    // 1. The windsocks where they really are. The map has some twice, a few metres apart: the first
    // stands for both.
    let mut windsocks = Vec::new();
    let mut masts: Vec<[f64; 2]> = Vec::new();
    for sock in windsocks_at(airport) {
        let (lat, lon) = sock.position();
        let [x, z] = obstacles.project(lat, lon);
        if masts.iter().any(|mast| (mast[0] - x).hypot(mast[1] - z) < WINDSOCK_FOOTPRINT_X_M) {
            continue;
        }
        if let Some(stands) = stand(&sock, &obstacles) {
            windsocks.push(stands);
            masts.push([x, z]);
        }
    }
    // Where there's none, one near the primary (longest) runway's touchdown zone (~300 m from primary threshold).
    let guess = !is_featured_airport(&airport.icao);
    if windsocks.is_empty() && guess {
        windsocks.extend(place_windsock(&primary_frame, &obstacles));
    }
    let mut quads = Vec::with_capacity(windsocks.len());
    for (mut spec, quad) in windsocks {
        // An airport whose data gives it no light of any kind has none here either.
        if airport.unlit() {
            spec.emission_profile = Some(EmissionProfile::None);
        }
        layout.structures.push(spec);
        quads.push(quad);
    }

    // 2. Rotating aerodrome beacon outside the 150 m centerline strip and pavement/building setbacks.
    if guess
        && airport.has_beacon()
        && let Some(spec) = place_beacon(&primary_frame, &obstacles, &quads)
    {
        layout.structures.push(spec);
    }

    layout
}

fn empty_schema2_layout(airport: &Airport) -> Layout {
    let primary = primary_runway_frame(airport);
    let (datum_lat_deg, datum_lon_deg, heading_deg, runway) = match primary {
        Some((frame, id_primary, id_reciprocal)) => (
            frame.mid_lat_rad / DEG,
            frame.mid_lon_rad / DEG,
            frame.heading_rad / DEG,
            RunwaySpec { id_primary, id_reciprocal, length_m: frame.length_m, width_m: frame.width_m },
        ),
        None => (
            airport.lat / DEG,
            airport.lon / DEG,
            0.0,
            RunwaySpec {
                id_primary: String::new(),
                id_reciprocal: String::new(),
                length_m: 1.0,
                width_m: 1.0,
            },
        ),
    };
    Layout {
        schema_version: 2,
        icao: airport.icao.clone(),
        name: airport.name.clone(),
        region: String::new(),
        datum_lat_deg,
        datum_lon_deg,
        datum_elevation_m: airport.elevation,
        runway_true_heading_deg: heading_deg,
        runway,
        structures: Vec::new(),
    }
}

/// Picks the longest valid catalogue runway strip deterministically (tie-breaking by designator).
fn primary_runway_frame(airport: &Airport) -> Option<(RunwayFrame, String, String)> {
    let mut best: Option<(RunwayFrame, String, String)> = None;
    for strip in strips(&airport.runways) {
        let Ok(frame) = RunwayFrame::from_ends(&strip.near, &strip.far) else {
            continue;
        };
        let replace = match &best {
            None => true,
            Some((best_frame, best_p, best_r)) => {
                if (frame.length_m - best_frame.length_m).abs() > 1e-6 {
                    frame.length_m > best_frame.length_m
                } else {
                    (&strip.near.id, &strip.far.id) < (best_p, best_r)
                }
            }
        };
        if replace {
            best = Some((frame, strip.near.id.clone(), strip.far.id.clone()));
        }
    }
    best
}

/// A circle round some points: how near they could be, without working out how near they are.
struct Bounds {
    centre: [f64; 2],
    radius: f64,
}

impl Bounds {
    fn of<'a>(points: impl Iterator<Item = &'a [f64; 2]> + Clone) -> Self {
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for p in points.clone() {
            for axis in 0..2 {
                low[axis] = low[axis].min(p[axis]);
                high[axis] = high[axis].max(p[axis]);
            }
        }
        let centre = [0, 1].map(|axis| 0.5 * (low[axis] + high[axis]));
        let squared = |p: &[f64; 2]| (p[0] - centre[0]).powi(2) + (p[1] - centre[1]).powi(2);
        let radius = points.map(squared).fold(0.0, f64::max).sqrt();
        Self { centre, radius }
    }

    fn between_centres(&self, other: &Self) -> f64 {
        (self.centre[0] - other.centre[0]).hypot(self.centre[1] - other.centre[1])
    }

    /// Whether nothing in this circle, widened by `margin`, is as near to anything in `other` as `d`.
    /// Rounding is a millionth of the millimetre allowed for it.
    fn farther_than(&self, other: &Self, margin: f64, d: f64) -> bool {
        self.between_centres(other) - self.radius - other.radius - margin > d + 1e-3
    }

    /// No less than how far what's in this circle is from what's in `other`.
    fn at_most_from(&self, other: &Self) -> f64 {
        self.between_centres(other) + self.radius + other.radius
    }
}

struct ProjectedRunway {
    center_a: [f64; 2],
    center_b: [f64; 2],
    strip_quad: [[f64; 2]; 4],
}

struct ProjectedCorridor {
    points: Vec<[f64; 2]>,
    bounds: Bounds,
    half_width_m: f64,
}

/// Outlines that came together, and the box round them on the plane. They're projected when a place near
/// them is first asked about: a city's airport has tens of thousands, and most are near none.
struct Group<S, P> {
    low: [f64; 2],
    high: [f64; 2],
    source: S,
    projected: OnceCell<P>,
}

impl<S, P> Group<S, P> {
    /// No more than how far anything in it is from anything in `around`, metres.
    fn apart(&self, around: &Bounds) -> f64 {
        let [x, z] = [0, 1].map(|axis| {
            let at = around.centre[axis];
            (self.low[axis] - at).max(at - self.high[axis]).max(0.0)
        });
        x.hypot(z) - around.radius
    }
}

/// Buildings' closed rings, one after another, with the circle round each. A list for each ring would take
/// longer to make and to free than all that's done with it.
#[derive(Default)]
struct Buildings {
    corners: Vec<[f64; 2]>,
    rings: Vec<(Bounds, Range<usize>)>,
}

impl Buildings {
    fn iter(&self) -> impl Iterator<Item = (&Bounds, &[[f64; 2]])> {
        self.rings.iter().map(|(bounds, ring)| (bounds, &self.corners[ring.clone()]))
    }
}

struct ProjectedObstacles<'a> {
    origin_lat_rad: f64,
    origin_lon_rad: f64,
    metres_lat: f64,
    metres_lon: f64,
    runways: Vec<ProjectedRunway>,
    corridors: Vec<ProjectedCorridor>,
    aprons: Vec<(Bounds, Vec<Vec<[f64; 2]>>)>,
    buildings: Vec<Group<&'a [BuildingFootprint], Buildings>>,
    /// Each piece of water is the shores round it and round the land in it.
    water: Vec<Group<Vec<&'a WaterOutline>, Vec<Vec<Shore>>>>,
}

/// A few edges of a shore in a row, and the box round them. The sea has thousands, and each place a fixture
/// might go is tried against them.
struct Shore {
    low: [f64; 2],
    high: [f64; 2],
    points: Vec<[f64; 2]>,
}

impl Shore {
    const EDGES: usize = 16;

    /// The whole of a closed ring, in order.
    fn along(ring: &[[f64; 2]]) -> impl Iterator<Item = Self> {
        (0..ring.len().saturating_sub(1)).step_by(Self::EDGES).map(|from| {
            let points = ring[from..ring.len().min(from + Self::EDGES + 1)].to_vec();
            let most = |of: fn(f64, f64) -> f64| {
                points[1..].iter().fold(points[0], |so_far, p| [of(so_far[0], p[0]), of(so_far[1], p[1])])
            };
            Self { low: most(f64::min), high: most(f64::max), points }
        })
    }
}

impl<'a> ProjectedObstacles<'a> {
    fn build(
        airport: &Airport,
        pavement: Option<PavementObstacles<'_>>,
        near: Near<'a>,
    ) -> Option<(RunwayFrame, Self)> {
        let (primary_frame, _, _) = primary_runway_frame(airport)?;
        let origin_lat_rad = primary_frame.mid_lat_rad;
        let origin_lon_rad = primary_frame.mid_lon_rad;
        let [metres_lat, metres_lon] = metres_per_radian(origin_lat_rad);
        let project = |lat_rad: f64, lon_rad: f64| -> [f64; 2] {
            [(lon_rad - origin_lon_rad) * metres_lon, (lat_rad - origin_lat_rad) * metres_lat]
        };

        let mut runways = Vec::new();
        for strip in strips(&airport.runways) {
            let rf = RunwayFrame::from_ends(&strip.near, &strip.far).ok()?;
            if !rf.width_m.is_finite() || rf.width_m < 0.0 {
                return None;
            }
            let center_a = project(rf.start_lat_rad, rf.start_lon_rad);
            let center_b = project(rf.end_lat_rad, rf.end_lon_rad);
            let half_l = 0.5 * rf.length_m;
            let half_w = 0.5 * rf.width_m + RUNWAY_SHOULDER_M;
            let strip_corners = [
                rf.geodetic_at(-half_l, -half_w),
                rf.geodetic_at(half_l, -half_w),
                rf.geodetic_at(half_l, half_w),
                rf.geodetic_at(-half_l, half_w),
            ];
            let strip_quad = strip_corners.map(|(lat, lon)| project(lat, lon));
            runways.push(ProjectedRunway { center_a, center_b, strip_quad });
        }
        if runways.is_empty() {
            return None;
        }

        let mut corridors = Vec::new();
        let mut aprons = Vec::new();
        if let Some(pav) = pavement {
            for twy in pav.taxiways {
                if twy.points.len() >= 2 && twy.width_m.is_finite() && twy.width_m > 0.0 {
                    let points: Vec<_> = twy.points.iter().map(|pt| project(pt[0], pt[1])).collect();
                    let bounds = Bounds::of(points.iter());
                    corridors.push(ProjectedCorridor { points, bounds, half_width_m: 0.5 * twy.width_m });
                }
            }
            for apron in pav.aprons {
                if apron.rings.is_empty() {
                    continue;
                }
                let mut rings = Vec::with_capacity(apron.rings.len());
                for ring in &apron.rings {
                    let closed = close_ring_projected(ring.iter().map(|pt| project(pt[0], pt[1])));
                    if closed.len() >= 4 {
                        rings.push(closed);
                    }
                }
                if !rings.is_empty() {
                    aprons.push((Bounds::of(rings.iter().flatten()), rings));
                }
            }
        }

        let mut obstacles = Self {
            origin_lat_rad,
            origin_lon_rad,
            metres_lat,
            metres_lon,
            runways,
            corridors,
            aprons,
            buildings: Vec::new(),
            water: Vec::new(),
        };
        let tiles = near.tiles.iter();
        let built = tiles.clone().map(|tile| (tile.buildings(), tile.built));
        let loose = (near.buildings, GeoBox::of_buildings(near.buildings));
        let built = built.chain([loose]).filter(|(buildings, _)| !buildings.is_empty());
        obstacles.buildings = built.map(|(buildings, round)| obstacles.group(buildings, round)).collect();
        let wet = tiles.map(|tile| (tile.water().iter().collect::<Vec<_>>(), tile.wet));
        let loose = (near.water.to_vec(), GeoBox::of_water(near.water.iter().copied()));
        let wet = wet.chain([loose]).filter(|(water, _)| !water.is_empty());
        obstacles.water = wet.map(|(water, round)| obstacles.group(water, round)).collect();
        Some((primary_frame, obstacles))
    }

    /// Projecting keeps the order of two latitudes or longitudes, so the box round what's projected is
    /// the box projected.
    fn group<S, P>(&self, source: S, round: GeoBox) -> Group<S, P> {
        let [low, high] = [round.low, round.high].map(|(lat, lon)| self.project(lat, lon));
        Group { low, high, source, projected: OnceCell::new() }
    }

    fn closed(&self, ring: &[(f64, f64)]) -> Vec<[f64; 2]> {
        close_ring_projected(ring.iter().map(|&(lat, lon)| self.project(lat, lon)))
    }

    fn buildings_in<'g>(&self, group: &'g Group<&[BuildingFootprint], Buildings>) -> &'g Buildings {
        group.projected.get_or_init(|| {
            let mut made = Buildings::default();
            for building in group.source {
                let ring = building.ring.iter().map(|&(lat, lon)| self.project(lat, lon));
                let ring = close_ring_onto(&mut made.corners, ring);
                if ring.len() >= 4 {
                    made.rings.push((Bounds::of(made.corners[ring.clone()].iter()), ring));
                }
            }
            made
        })
    }

    fn water_in<'g>(&self, group: &'g Group<Vec<&WaterOutline>, Vec<Vec<Shore>>>) -> &'g [Vec<Shore>] {
        group.projected.get_or_init(|| {
            let shores = |piece: &&WaterOutline| {
                let mut rings = piece.rings.iter().map(|ring| self.closed(ring));
                let outline = rings.next().filter(|outline| !outline.is_empty())?;
                let shores = std::iter::once(outline).chain(rings);
                Some(shores.flat_map(|ring| Shore::along(&ring).collect::<Vec<_>>()).collect())
            };
            group.source.iter().filter_map(shores).collect()
        })
    }

    fn project(&self, lat_rad: f64, lon_rad: f64) -> [f64; 2] {
        [(lon_rad - self.origin_lon_rad) * self.metres_lon, (lat_rad - self.origin_lat_rad) * self.metres_lat]
    }

    fn candidate_quad(
        &self,
        lat_rad: f64,
        lon_rad: f64,
        heading_rad: f64,
        footprint_x_m: f64,
        footprint_z_m: f64,
    ) -> [[f64; 2]; 4] {
        let corners =
            footprint_corners_at(lat_rad, lon_rad, heading_rad, 0.5 * footprint_x_m, 0.5 * footprint_z_m);
        corners.map(|(lat, lon)| self.project(lat, lon))
    }

    fn min_runway_strip_clearance(&self, quad: &[[f64; 2]; 4]) -> f64 {
        self.runways.iter().map(|r| quad_to_quad_distance(quad, &r.strip_quad)).fold(f64::INFINITY, f64::min)
    }

    fn min_runway_centerline_clearance(&self, quad: &[[f64; 2]; 4]) -> f64 {
        self.runways
            .iter()
            .map(|r| segment_to_quad_distance(r.center_a, r.center_b, quad))
            .fold(f64::INFINITY, f64::min)
    }

    fn min_pavement_clearance(&self, quad: &[[f64; 2]; 4]) -> f64 {
        let around = Bounds::of(quad.iter());
        let mut min_d = f64::INFINITY;
        for corridor in &self.corridors {
            if corridor.bounds.farther_than(&around, corridor.half_width_m, min_d) {
                continue;
            }
            for seg in corridor.points.windows(2) {
                let d = (segment_to_quad_distance(seg[0], seg[1], quad) - corridor.half_width_m).max(0.0);
                min_d = min_d.min(d);
            }
        }
        for (bounds, rings) in &self.aprons {
            if !bounds.farther_than(&around, 0.0, min_d) {
                min_d = min_d.min(quad_to_multipolygon_clearance(quad, rings));
            }
        }
        min_d
    }

    fn min_building_clearance(&self, quad: &[[f64; 2]; 4]) -> f64 {
        let around = Bounds::of(quad.iter());
        let mut groups: Vec<_> = self.buildings.iter().map(|group| (group.apart(&around), group)).collect();
        groups.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut min_d = f64::INFINITY;
        for (apart, group) in groups {
            // As `farther_than` allows for rounding. The groups after this one are farther still.
            if apart > min_d + 1e-3 {
                break;
            }
            let buildings = self.buildings_in(group);
            // The nearest is no farther than this, so whatever's farther needn't be measured to.
            let enough = buildings.iter().map(|(b, _)| b.at_most_from(&around)).fold(min_d, f64::min);
            for (bounds, ring) in buildings.iter() {
                if !bounds.farther_than(&around, 0.0, min_d.min(enough)) {
                    min_d = min_d.min(quad_to_polygon_clearance(quad, ring));
                }
            }
        }
        min_d
    }

    /// Whether `quad` is on land, and `FIXTURE_WATER_CLEARANCE_M` from any water.
    fn is_dry(&self, quad: &[[f64; 2]; 4]) -> bool {
        let around = Bounds::of(quad.iter());
        let reach = around.radius + FIXTURE_WATER_CLEARANCE_M;
        let [west, south] = around.centre.map(|c| c - reach);
        let [east, north] = around.centre.map(|c| c + reach);
        // Water whose box ends short of here is neither near nor round it.
        let near = |group: &&Group<_, _>| {
            group.low[0] <= east && group.high[0] >= west && group.low[1] <= north && group.high[1] >= south
        };
        !self.water.iter().filter(near).flat_map(|group| self.water_in(group)).any(|piece| {
            // With no shore near, all of the footprint is in this water or none of it is: as many shores
            // cross the line east from its middle as say so. One north, south or west of it can't.
            let mut inside = false;
            for shore in piece {
                if shore.low[1] > north || shore.high[1] < south || shore.high[0] < west {
                    continue;
                }
                let near =
                    |e: &[[f64; 2]]| segment_to_quad_distance(e[0], e[1], quad) < FIXTURE_WATER_CLEARANCE_M;
                if shore.low[0] <= east && shore.points.windows(2).any(near) {
                    return true;
                }
                inside ^= point_in_ring_2d(around.centre, &shore.points);
            }
            inside
        })
    }
}

fn close_ring_projected(iter: impl Iterator<Item = [f64; 2]>) -> Vec<[f64; 2]> {
    let mut ring = Vec::new();
    close_ring_onto(&mut ring, iter);
    ring
}

/// Puts a ring's points after those in `points`, closed, and returns where they are. Under three make none.
fn close_ring_onto(points: &mut Vec<[f64; 2]>, iter: impl Iterator<Item = [f64; 2]>) -> Range<usize> {
    let from = points.len();
    points.extend(iter.filter(|p| p[0].is_finite() && p[1].is_finite()));
    if points.len() < from + 3 {
        points.truncate(from);
    } else if points[from] != points[points.len() - 1] {
        points.push(points[from]);
    }
    from..points.len()
}

/// A mapped windsock where it stands, or `None` where that's on a runway or its shoulder, on a
/// taxiway or an apron, or in a building, as they're drawn. The wind turns the sock, so its heading
/// is only its mast's.
fn stand(sock: &Windsock, obstacles: &ProjectedObstacles) -> Option<(StructureSpec, [[f64; 2]; 4])> {
    let (lat, lon) = sock.position();
    let foot = obstacles.candidate_quad(lat, lon, 0.0, MAST_FOOT_M, MAST_FOOT_M);
    let clear = obstacles.min_runway_strip_clearance(&foot) > 0.0
        && obstacles.min_pavement_clearance(&foot) > 0.0
        && obstacles.min_building_clearance(&foot) > 0.0;
    let lit = sock.lit != Some(false);
    clear.then(|| {
        let spec = StructureSpec::geodetic(
            format!("{MAPPED_WINDSOCK}{}", sock.node),
            "common/kit/common_windsock.glb",
            format!("Windsock (OpenStreetMap node {})", sock.node),
            lat / DEG,
            lon / DEG,
            0.0,
            WINDSOCK_FOOTPRINT_X_M,
            WINDSOCK_FOOTPRINT_Z_M,
            WINDSOCK_HEIGHT_Y_M,
            Some(if lit { EmissionProfile::Windsock } else { EmissionProfile::None }),
        );
        (spec, obstacles.candidate_quad(lat, lon, 0.0, WINDSOCK_FOOTPRINT_X_M, WINDSOCK_FOOTPRINT_Z_M))
    })
}

fn place_windsock(
    primary: &RunwayFrame,
    obstacles: &ProjectedObstacles,
) -> Option<(StructureSpec, [[f64; 2]; 4])> {
    let half_l = 0.5 * primary.length_m;
    let clamp_l = (0.45 * primary.length_m).max(0.0);
    let tdz_inset = 300.0_f64.min(0.35 * primary.length_m);
    let start_disp =
        if primary.start_displaced_m.is_finite() { primary.start_displaced_m.max(0.0) } else { 0.0 };
    let end_disp = if primary.end_displaced_m.is_finite() { primary.end_displaced_m.max(0.0) } else { 0.0 };
    let primary_tdz = (-half_l + start_disp + tdz_inset).clamp(-clamp_l, clamp_l);
    let recip_tdz = (half_l - end_disp - tdz_inset).clamp(-clamp_l, clamp_l);

    let mut along_candidates = Vec::new();
    for delta in [0.0, 60.0, -60.0, 120.0, -120.0, 200.0, -180.0, 300.0] {
        along_candidates.push((primary_tdz + delta).clamp(-clamp_l, clamp_l));
    }
    for delta in [0.0, -60.0, 60.0, -120.0, 120.0] {
        along_candidates.push((recip_tdz + delta).clamp(-clamp_l, clamp_l));
    }

    let base_cross = (0.5 * primary.width_m + 45.0).max(65.0);
    let cross_deltas = [0.0, 20.0, 45.0, 75.0, 110.0, 150.0];
    let heading_rad = primary.heading_rad;

    for along_m in along_candidates {
        for delta_cross in cross_deltas {
            let abs_cross = base_cross + delta_cross;
            let mut best_side: Option<(f64, f64, f64, [[f64; 2]; 4])> = None;
            for sign in [1.0_f64, -1.0_f64] {
                let (lat_rad, lon_rad) = primary.geodetic_at(along_m, sign * abs_cross);
                let quad = obstacles.candidate_quad(
                    lat_rad,
                    lon_rad,
                    heading_rad,
                    WINDSOCK_FOOTPRINT_X_M,
                    WINDSOCK_FOOTPRINT_Z_M,
                );
                let rwy_d = obstacles.min_runway_strip_clearance(&quad);
                if rwy_d < WINDSOCK_RUNWAY_CLEARANCE_M || !obstacles.is_dry(&quad) {
                    continue;
                }
                let pav_d = obstacles.min_pavement_clearance(&quad);
                if pav_d < WINDSOCK_PAVEMENT_CLEARANCE_M {
                    continue;
                }
                let bld_d = obstacles.min_building_clearance(&quad);
                if bld_d < WINDSOCK_BUILDING_CLEARANCE_M {
                    continue;
                }
                let score = rwy_d.min(pav_d).min(bld_d);
                if best_side.as_ref().is_none_or(|(best_score, ..)| score > *best_score + 1e-6) {
                    best_side = Some((score, lat_rad, lon_rad, quad));
                }
            }
            if let Some((_, lat_rad, lon_rad, quad)) = best_side {
                return Some((
                    StructureSpec::geodetic(
                        "procedural_windsock",
                        "common/kit/common_windsock.glb",
                        "Procedural Airfield Windsock",
                        lat_rad / DEG,
                        lon_rad / DEG,
                        heading_rad / DEG,
                        WINDSOCK_FOOTPRINT_X_M,
                        WINDSOCK_FOOTPRINT_Z_M,
                        WINDSOCK_HEIGHT_Y_M,
                        Some(EmissionProfile::Windsock),
                    ),
                    quad,
                ));
            }
        }
    }
    None
}

fn place_beacon(
    primary: &RunwayFrame,
    obstacles: &ProjectedObstacles,
    windsocks: &[[[f64; 2]; 4]],
) -> Option<StructureSpec> {
    let clamp_l = (0.45 * primary.length_m).max(0.0);
    let along_candidates: [f64; 7] = [0.0, -150.0, 150.0, -300.0, 300.0, -450.0, 450.0];
    // Footprint half-diagonal is ~4.25 m, so 165 m lateral offset exceeds 150 m centerline setback cleanly.
    let cross_candidates = [165.0, 200.0, 240.0, 290.0, 350.0, 420.0, 500.0];
    let heading_rad = primary.heading_rad;

    for raw_along in along_candidates {
        let along_m = raw_along.clamp(-clamp_l, clamp_l);
        for abs_cross in cross_candidates {
            let mut best_side: Option<(f64, f64, f64)> = None;
            for sign in [1.0_f64, -1.0_f64] {
                let (lat_rad, lon_rad) = primary.geodetic_at(along_m, sign * abs_cross);
                let quad = obstacles.candidate_quad(
                    lat_rad,
                    lon_rad,
                    heading_rad,
                    BEACON_FOOTPRINT_X_M,
                    BEACON_FOOTPRINT_Z_M,
                );
                let cl_d = obstacles.min_runway_centerline_clearance(&quad);
                if cl_d < BEACON_CENTERLINE_CLEARANCE_M {
                    continue;
                }
                let strip_d = obstacles.min_runway_strip_clearance(&quad);
                if strip_d < WINDSOCK_RUNWAY_CLEARANCE_M || !obstacles.is_dry(&quad) {
                    continue;
                }
                let pav_d = obstacles.min_pavement_clearance(&quad);
                if pav_d < BEACON_PAVEMENT_CLEARANCE_M {
                    continue;
                }
                let bld_d = obstacles.min_building_clearance(&quad);
                if bld_d < BEACON_BUILDING_CLEARANCE_M {
                    continue;
                }
                if windsocks.iter().any(|ws| quad_to_quad_distance(&quad, ws) < FIXTURE_PAIR_CLEARANCE_M) {
                    continue;
                }
                let score = cl_d.min(pav_d).min(bld_d);
                if best_side.as_ref().is_none_or(|(best_score, ..)| score > *best_score + 1e-6) {
                    best_side = Some((score, lat_rad, lon_rad));
                }
            }
            if let Some((_, lat_rad, lon_rad)) = best_side {
                return Some(StructureSpec::geodetic(
                    "procedural_beacon_tower",
                    "common/kit/common_beacon_tower.glb",
                    "Procedural Rotating Aerodrome Beacon",
                    lat_rad / DEG,
                    lon_rad / DEG,
                    heading_rad / DEG,
                    BEACON_FOOTPRINT_X_M,
                    BEACON_FOOTPRINT_Z_M,
                    BEACON_HEIGHT_Y_M,
                    Some(EmissionProfile::Beacon),
                ));
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Exact 2D polygon/segment/quad clearance helpers (shared with kit.rs tests)
// ---------------------------------------------------------------------------

pub(crate) fn seg_distance_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t =
        if len2 == 0.0 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

fn cross_2d(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

pub(crate) fn segments_intersect_2d(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let (ab_c, ab_d) = (cross_2d(a, b, c), cross_2d(a, b, d));
    let (cd_a, cd_b) = (cross_2d(c, d, a), cross_2d(c, d, b));
    let spans = |x: f64, y: f64| (x <= 0.0 && y >= 0.0) || (x >= 0.0 && y <= 0.0);
    spans(ab_c, ab_d)
        && spans(cd_a, cd_b)
        && (0..2).all(|i| a[i].min(b[i]) <= c[i].max(d[i]) && c[i].min(d[i]) <= a[i].max(b[i]))
}

pub(crate) fn point_in_ring_2d(p: [f64; 2], closed_ring: &[[f64; 2]]) -> bool {
    let mut inside = false;
    for edge in closed_ring.windows(2) {
        let (a, b) = (edge[0], edge[1]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) {
            inside = !inside;
        }
    }
    inside
}

pub(crate) fn close_quad(corners: [[f64; 2]; 4]) -> [[f64; 2]; 5] {
    [corners[0], corners[1], corners[2], corners[3], corners[0]]
}

/// Exact minimum distance between a 2D line segment `[a, b]` and a closed polygon `quad` (`0.0` if
/// intersecting or inside).
pub(crate) fn segment_to_quad_distance(a: [f64; 2], b: [f64; 2], quad: &[[f64; 2]; 4]) -> f64 {
    let ring = close_quad(*quad);
    for edge in ring.windows(2) {
        if segments_intersect_2d(a, b, edge[0], edge[1]) {
            return 0.0;
        }
    }
    if point_in_ring_2d(a, &ring) || point_in_ring_2d(b, &ring) {
        return 0.0;
    }
    let d_seg_to_verts = quad.iter().map(|&v| seg_distance_2d(v, a, b)).fold(f64::INFINITY, f64::min);
    let d_ends_to_edges = ring
        .windows(2)
        .map(|e| seg_distance_2d(a, e[0], e[1]).min(seg_distance_2d(b, e[0], e[1])))
        .fold(f64::INFINITY, f64::min);
    d_seg_to_verts.min(d_ends_to_edges)
}

/// Exact minimum distance between two convex quadrilaterals (`0.0` if overlapping or touching).
pub(crate) fn quad_to_quad_distance(q1: &[[f64; 2]; 4], q2: &[[f64; 2]; 4]) -> f64 {
    let r1 = close_quad(*q1);
    let r2 = close_quad(*q2);
    for e1 in r1.windows(2) {
        for e2 in r2.windows(2) {
            if segments_intersect_2d(e1[0], e1[1], e2[0], e2[1]) {
                return 0.0;
            }
        }
    }
    if point_in_ring_2d(q1[0], &r2) || point_in_ring_2d(q2[0], &r1) {
        return 0.0;
    }
    let d1 = r1.windows(2).map(|e| segment_to_quad_distance(e[0], e[1], q2)).fold(f64::INFINITY, f64::min);
    let d2 = r2.windows(2).map(|e| segment_to_quad_distance(e[0], e[1], q1)).fold(f64::INFINITY, f64::min);
    d1.min(d2)
}

/// Exact clearance between convex `quad` and a simple closed polygon `closed_ring` (`0.0` if overlapping).
pub(crate) fn quad_to_polygon_clearance(quad: &[[f64; 2]; 4], closed_ring: &[[f64; 2]]) -> f64 {
    if closed_ring.len() < 4 {
        return f64::INFINITY;
    }
    let q_ring = close_quad(*quad);
    for r_edge in closed_ring.windows(2) {
        for q_edge in q_ring.windows(2) {
            if segments_intersect_2d(q_edge[0], q_edge[1], r_edge[0], r_edge[1]) {
                return 0.0;
            }
        }
    }
    if point_in_ring_2d(quad[0], closed_ring) || point_in_ring_2d(closed_ring[0], &q_ring) {
        return 0.0;
    }
    closed_ring.windows(2).map(|e| segment_to_quad_distance(e[0], e[1], quad)).fold(f64::INFINITY, f64::min)
}

/// Exact clearance between convex `quad` and a multipolygon (`rings[0]` outer, `rings[1..]` holes).
/// Returns `0.0` if `quad` overlaps any paved part of the multipolygon.
pub(crate) fn quad_to_multipolygon_clearance(quad: &[[f64; 2]; 4], rings: &[Vec<[f64; 2]>]) -> f64 {
    if rings.is_empty() || rings[0].len() < 4 {
        return f64::INFINITY;
    }
    let q_ring = close_quad(*quad);
    for ring in rings {
        for r_edge in ring.windows(2) {
            for q_edge in q_ring.windows(2) {
                if segments_intersect_2d(q_edge[0], q_edge[1], r_edge[0], r_edge[1]) {
                    return 0.0;
                }
            }
        }
    }
    let q0_paved =
        point_in_ring_2d(quad[0], &rings[0]) && !rings[1..].iter().any(|h| point_in_ring_2d(quad[0], h));
    if q0_paved || point_in_ring_2d(rings[0][0], &q_ring) {
        return 0.0;
    }
    rings
        .iter()
        .flat_map(|r| r.windows(2))
        .map(|e| segment_to_quad_distance(e[0], e[1], quad))
        .fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_world::catalogue::catalogue;

    /// How far the foot of each of Logan's windsocks stands from the nearest runway's shoulder and
    /// pavement, metres.
    fn logan_s_windsocks(pavement: Option<&PavementLayout>) -> Vec<(String, f64, f64)> {
        let kbos = vfs_world::airports::find_airport("KBOS").unwrap();
        let layout = procedural_kit(&kbos, pavement, Near::default(), true);
        layout.validate().unwrap();
        let (_, obstacles) =
            ProjectedObstacles::build(&kbos, pavement.map(PavementObstacles::from), Near::default())
                .expect("Logan's runways");
        let footprints = layout.structure_footprints(&kbos, 0.0).unwrap();
        let of = |f: &crate::kit::StructureFootprint| {
            let quad = f.corners.map(|(lat, lon)| obstacles.project(lat, lon));
            let clear =
                (obstacles.min_runway_strip_clearance(&quad), obstacles.min_pavement_clearance(&quad));
            println!("{}: {:.1} m from a runway's shoulder, {:.1} m from pavement", f.id, clear.0, clear.1);
            (f.id.clone(), clear.0, clear.1)
        };
        footprints.iter().map(of).collect()
    }

    /// Gate B1 of m8-airport-buildings.md, its runways: each windsock of Logan's stands clear of them all.
    #[test]
    fn logan_s_windsocks_stand_clear_of_every_runway() {
        let clear = logan_s_windsocks(None);
        assert_eq!(clear.len(), 8);
        assert!(clear.iter().all(|(_, runway, _)| *runway > 0.0), "{clear:?}");
    }

    /// Gate B1, its pavement: each stands clear of the taxiways and aprons that the map gives too.
    #[test]
    #[ignore = "reads KBOS's tiles from VFS_PAVEMENT_TILES"]
    fn logan_s_windsocks_stand_clear_of_the_generated_pavement() {
        use vfs_world::pavement::{area, generate};
        use vfs_world::vector::decode_tile;
        let kbos = vfs_world::airports::find_airport("KBOS").unwrap();
        let dir = std::env::var("VFS_PAVEMENT_TILES").expect("VFS_PAVEMENT_TILES names the tiles' directory");
        let read = |k: vfs_world::tiles::TileKey| {
            let bytes = std::fs::read(format!("{dir}/KBOS/{}_{}.pbf", k.x, k.y)).expect("a cached tile");
            decode_tile(k, "test", &bytes).unwrap()
        };
        let tiles: Vec<_> = area(&kbos).unwrap().into_iter().map(read).collect();
        let generated = generate(&kbos, &tiles.iter().collect::<Vec<_>>()).unwrap();
        let layout = PavementLayout::generated(&kbos, &generated).unwrap();
        assert!(!layout.taxiways().is_empty() && !layout.aprons().is_empty());
        let clear = logan_s_windsocks(Some(&layout));
        assert!(clear.iter().all(|(_, _, pavement)| *pavement > 0.0), "{clear:?}");
    }

    /// Gates W3 and W8 of m8-real-windsocks.md. Every airport there is to fly from: the windsocks the
    /// map has there but for those on a runway, or else one by its longest runway, and a beacon where
    /// there are lights, but for a lit airport in the FAA's list that it gives no beacon. An unlit
    /// airport's have no lamp.
    #[test]
    fn every_airport_has_its_windsocks_and_a_beacon_where_there_are_lights() {
        let (mut lit, mut unlit, mut unlisted, mut real, mut on_a_runway) = (0, 0, 0, 0, 0);
        let mut twice = Vec::new();
        for (row, airport) in catalogue().entries().filter_map(|e| Some((e.row(), e.airport()?))) {
            let kit = procedural_kit(&airport, None, Near::default(), true);
            kit.validate().unwrap_or_else(|error| panic!("{}: {error}", airport.icao));
            let mut has: Vec<_> = kit.structures.iter().map(|s| (s.id.clone(), s.emission_profile)).collect();
            let lamp = |lit: bool| {
                Some(if lit && !airport.unlit() { EmissionProfile::Windsock } else { EmissionProfile::None })
            };
            let mapped = windsocks_at(&airport);
            // Worked out by itself: how far along the runway and beside its middle line, and how far
            // the foot's corner reaches towards either, its sides running north and east.
            let on = |sock: &Windsock| {
                airport.runways.iter().any(|runway| {
                    let ([north, east], (lat, lon)) = (metres_per_radian(runway.lat), sock.position());
                    let from = |lat: f64, lon: f64| [(lat - runway.lat) * north, (lon - runway.lon) * east];
                    let (p, end) = (from(lat, lon), from(runway.end_lat, runway.end_lon));
                    let length = end[0].hypot(end[1]);
                    let [cos, sin] = end.map(|v| v / length);
                    let reach = 0.5 * MAST_FOOT_M * (sin.abs() + cos.abs());
                    let (along, beside) = (p[0] * cos + p[1] * sin, (p[1] * cos - p[0] * sin).abs());
                    (-reach..=length + reach).contains(&along)
                        && beside <= 0.5 * runway.width + RUNWAY_SHOULDER_M + reach
                })
            };
            let apart = |a: &Windsock, b: &Windsock| {
                let ((lat, lon), (lat_b, lon_b)) = (a.position(), b.position());
                let [north, east] = metres_per_radian(lat);
                ((lat - lat_b) * north).hypot((lon - lon_b) * east)
            };
            let mut stand: Vec<&Windsock> = Vec::new();
            for sock in mapped.iter() {
                if on(sock) {
                    on_a_runway += 1;
                } else if stand.iter().any(|other| apart(sock, other) < 6.0) {
                    twice.push(airport.icao.clone());
                } else {
                    stand.push(sock);
                }
            }
            if stand.is_empty() {
                if is_featured_airport(&airport.icao) {
                    assert!(has.is_empty(), "{}", airport.icao);
                    continue;
                }
                assert_eq!(has.remove(0), ("procedural_windsock".to_owned(), lamp(true)), "{}", airport.icao);
            } else {
                real += 1;
                for sock in stand {
                    let id = format!("osm_windsock_{}", sock.node);
                    assert_eq!(has.remove(0), (id, lamp(sock.lit != Some(false))), "{}", airport.icao);
                }
            }
            if airport.unlit() || is_featured_airport(&airport.icao) {
                unlit += usize::from(airport.unlit());
                assert!(has.is_empty(), "{}: {has:?}", airport.icao);
            } else {
                lit += 1;
                let beacon = [("procedural_beacon_tower".to_owned(), Some(EmissionProfile::Beacon))];
                let none_listed = row.beacon.is_empty();
                unlisted += usize::from(none_listed);
                assert_eq!(has, beacon[..usize::from(!none_listed)], "{}", airport.icao);
            }
        }
        println!(
            "{real} airports with their real windsocks, {on_a_runway} left out on a runway, {} there twice",
            twice.len()
        );
        assert!(lit > 7_000 && unlit > 5_000, "{lit} lit, {unlit} unlit");
        assert_eq!(unlisted, 384, "lit airports the FAA lists no beacon at");
        assert!(real > 4_000 && on_a_runway < 100, "{real}, {on_a_runway}");
        // Paris's is 1.4 m from itself.
        assert!(twice.iter().any(|icao| icao == "LFPG") && twice.len() < 50, "{twice:?}");
    }

    /// A mapped windsock on an apron, on a taxiway or in a building isn't drawn, and the others are.
    /// Where none is left there's the one that's worked out, and at a featured airport none.
    #[test]
    fn a_mapped_windsock_on_what_is_drawn_is_left_out() {
        let boston = vfs_world::airports::find_airport("KBOS").unwrap();
        let mapped = windsocks_at(&boston);
        let square = |sock: &Windsock, half: f64| {
            let (lat, lon) = sock.position();
            let [north, east] = metres_per_radian(lat);
            [(-half, -half), (half, -half), (half, half), (-half, half)]
                .map(|(n, e)| (lat + n / north, lon + e / east))
                .to_vec()
        };
        let apron = |sock: &Windsock| Apron {
            name: None,
            rings: vec![square(sock, 5.0).into_iter().map(|(lat, lon)| [lat, lon]).collect()],
        };
        let (lat, lon) = mapped[1].position();
        let taxiway =
            Taxiway { name: None, points: vec![[lat - 1e-5, lon], [lat + 1e-5, lon]], width_m: 10.0 };
        let one = [apron(&mapped[0])];
        let pavement = PavementObstacles { taxiways: &[taxiway], aprons: &one };
        let building = [BuildingFootprint { ring: square(&mapped[2], 5.0) }];
        let ids = |airport: &Airport, pavement, buildings: &[BuildingFootprint]| -> Vec<String> {
            let kit = procedural_kit_with_obstacles(airport, pavement, Near::buildings(buildings), true);
            kit.structures.into_iter().map(|s| s.id).collect()
        };
        let left: Vec<_> = mapped[3..].iter().map(|s| format!("osm_windsock_{}", s.node)).collect();
        assert_eq!(ids(&boston, Some(pavement), &building), left);

        let all: Vec<_> = mapped.iter().map(|s| BuildingFootprint { ring: square(s, 5.0) }).collect();
        assert!(ids(&boston, None, &all).is_empty());
        let other = Airport { icao: "TEST".to_owned(), ..boston };
        assert_eq!(ids(&other, None, &all), ["procedural_windsock", "procedural_beacon_tower"]);
    }

    /// A shore is taken a few edges at a time, and most are skipped by their boxes. The answer is the same
    /// as every edge gives: round a bay's jagged shore, with an island and a lake on the island.
    #[test]
    fn skipping_the_shores_that_are_far_changes_nothing() {
        let airport = vfs_world::airports::find_airport("KSBA").unwrap();
        let (_, mut obstacles) = ProjectedObstacles::build(&airport, None, Near::default()).unwrap();
        let ring = |radius: f64, corners: u32| -> Vec<(f64, f64)> {
            let at = |i: u32| {
                let out = radius * if i.is_multiple_of(2) { 1.0 } else { 0.8 };
                let (sin, cos) = (f64::from(i) * std::f64::consts::TAU / f64::from(corners)).sin_cos();
                (
                    obstacles.origin_lat_rad + out * cos / obstacles.metres_lat,
                    obstacles.origin_lon_rad + out * sin / obstacles.metres_lon,
                )
            };
            (0..corners).map(at).collect()
        };
        let water = [
            WaterOutline { rings: vec![ring(900.0, 134), ring(500.0, 34)] },
            WaterOutline { rings: vec![ring(100.0, 18)] },
        ];
        let near = Near { water: &water.each_ref(), ..Near::default() };
        obstacles = ProjectedObstacles::build(&airport, None, near).unwrap().1;
        let project = |&(lat, lon): &(f64, f64)| obstacles.project(lat, lon);
        let pieces = water.each_ref().map(|piece| {
            let ring = |ring: &Vec<(f64, f64)>| close_ring_projected(ring.iter().map(project));
            piece.rings.iter().map(ring).collect::<Vec<_>>()
        });
        let mut counts = [0; 2];
        for (x, y) in
            (-100..=100).flat_map(|x| (-100..=100).map(move |y| (10.3 * f64::from(x), 10.3 * f64::from(y))))
        {
            let quad = [[x, y], [x + 5.0, y + 3.0], [x + 2.0, y + 8.0], [x - 3.0, y + 5.0]];
            let away = |rings| quad_to_multipolygon_clearance(&quad, rings);
            let dry = pieces.iter().all(|rings| away(rings) >= FIXTURE_WATER_CLEARANCE_M);
            assert_eq!(obstacles.is_dry(&quad), dry, "at {x}, {y}");
            counts[usize::from(dry)] += 1;
        }
        assert!(counts.iter().all(|&c| c > 10_000), "{counts:?}");
    }

    /// Gate W6 of m8-fixtures-and-water.md: with all of an airport in the sea, its mapped windsocks stand
    /// where the map has them, and nothing is guessed.
    #[test]
    fn a_mapped_windsock_stands_in_the_water_too() {
        let mut stand = 0;
        for airport in catalogue().entries().filter_map(|e| e.airport()) {
            if windsocks_at(&airport).is_empty() {
                continue;
            }
            let (lat, lon) = (airport.lat, airport.lon);
            let sea = [(-0.01, -0.02), (-0.01, 0.02), (0.01, 0.02), (0.01, -0.02)];
            let sea = [WaterOutline { rings: vec![sea.map(|(n, e)| (lat + n, lon + e)).to_vec()] }];
            let of = |near: Near<'_>| -> Vec<(String, [Option<u64>; 3])> {
                let kit = procedural_kit(&airport, None, near, true).structures.into_iter();
                let bits = |s: &StructureSpec| {
                    [s.lat_deg, s.lon_deg, s.heading_true_deg].map(|v| v.map(f64::to_bits))
                };
                kit.map(|s| (s.id.clone(), bits(&s))).collect()
            };
            let mut dry = of(Near::default());
            dry.retain(|(id, _)| id.starts_with(MAPPED_WINDSOCK));
            assert_eq!(of(Near { water: &sea.each_ref(), ..Near::default() }), dry, "{}", airport.icao);
            stand += dry.len();
        }
        assert!(stand > 1_000, "{stand}");
    }

    /// The beacon keeps 20 m from every windsock, and not only from the first in the list.
    #[test]
    fn the_beacon_keeps_clear_of_the_second_windsock_too() {
        let airport = vfs_world::airports::find_airport("KASE").expect("in the catalogue");
        let (primary, obstacles) = ProjectedObstacles::build(&airport, None, Near::default()).unwrap();
        let foot = |spec: &StructureSpec, side: f64| {
            obstacles.candidate_quad(
                spec.lat_deg.unwrap() * DEG,
                spec.lon_deg.unwrap() * DEG,
                0.0,
                side,
                side,
            )
        };
        let first = place_beacon(&primary, &obstacles, &[]).expect("a beacon");
        let taken = foot(&first, MAST_FOOT_M);
        // One windsock 2 km off, and then one where the beacon would stand.
        let far = taken.map(|[x, z]| [x + 2_000.0, z]);
        let moved = place_beacon(&primary, &obstacles, &[far, taken]).expect("a beacon");
        let gap = quad_to_quad_distance(&foot(&moved, BEACON_FOOTPRINT_X_M), &taken);
        assert!(gap >= FIXTURE_PAIR_CLEARANCE_M, "{gap:.1} m from the second windsock");
    }

    /// The circles only save work: every distance is the one found by measuring to everything.
    #[test]
    fn the_nearest_of_many_obstacles_is_the_one_a_full_search_finds() {
        let airport =
            Airport { icao: "TEST".to_owned(), ..vfs_world::airports::find_airport("KBOS").unwrap() };
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut random = |low: f64, high: f64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            low + (high - low) * (seed >> 11) as f64 / (1_u64 << 53) as f64
        };
        let [north, east] = metres_per_radian(airport.lat);
        let mut shape = |points: usize, size: f64| -> Vec<[f64; 2]> {
            let (x, y) = (random(-3e3, 3e3), random(-3e3, 3e3));
            let near = |random: &mut dyn FnMut(f64, f64) -> f64| {
                [
                    airport.lat + (y + random(-size, size)) / north,
                    airport.lon + (x + random(-size, size)) / east,
                ]
            };
            (0..points).map(|_| near(&mut random)).collect()
        };
        let taxiways: Vec<_> =
            (0..60).map(|i| Taxiway { name: None, points: shape(2 + i % 7, 400.0), width_m: 23.0 }).collect();
        let aprons: Vec<_> = (0..20).map(|_| Apron { name: None, rings: vec![shape(9, 200.0)] }).collect();
        let buildings: Vec<_> = (0..3_000)
            .map(|_| BuildingFootprint { ring: shape(7, 30.0).into_iter().map(|p| (p[0], p[1])).collect() })
            .collect();
        let pavement = PavementObstacles { taxiways: &taxiways, aprons: &aprons };
        let (_, all) =
            ProjectedObstacles::build(&airport, Some(pavement), Near::buildings(&buildings)).unwrap();
        let projected: Vec<_> =
            all.buildings.iter().flat_map(|group| all.buildings_in(group).iter()).collect();
        assert_eq!((all.corridors.len(), all.aprons.len(), projected.len()), (60, 20, 3_000));

        let (mut touching, mut clear) = (0, 0);
        for _ in 0..400 {
            let spot = shape(1, 0.0)[0];
            let quad = all.candidate_quad(spot[0], spot[1], 0.7, 6.0, 4.2);
            let building = (projected.iter())
                .map(|(_, ring)| quad_to_polygon_clearance(&quad, ring))
                .fold(f64::INFINITY, f64::min);
            assert_eq!(all.min_building_clearance(&quad).to_bits(), building.to_bits());
            let taxiway = (all.corridors.iter())
                .flat_map(|c| c.points.windows(2).map(move |s| (s, c.half_width_m)))
                .map(|(s, half)| (segment_to_quad_distance(s[0], s[1], &quad) - half).max(0.0))
                .fold(f64::INFINITY, f64::min);
            let pavement = (all.aprons.iter())
                .map(|(_, rings)| quad_to_multipolygon_clearance(&quad, rings))
                .fold(taxiway, f64::min);
            assert_eq!(all.min_pavement_clearance(&quad).to_bits(), pavement.to_bits());
            for d in [building, pavement] {
                if d == 0.0 { touching += 1 } else { clear += 1 }
            }
        }
        assert!(touching > 20 && clear > 200, "{touching} touching, {clear} clear");
    }

    /// Gate SF6 of m8-start-frame.md. The tiles' boxes only save work: every distance is the one found by
    /// measuring to every outline of every tile, and a place is wet or dry as they all say. Outlines run
    /// over their tiles' edges, and some water is all round a place with no shore near.
    #[test]
    fn skipping_the_tiles_that_are_far_changes_nothing() {
        let airport =
            Airport { icao: "TEST".to_owned(), ..vfs_world::airports::find_airport("KBOS").unwrap() };
        let (_, plane) = ProjectedObstacles::build(&airport, None, Near::default()).unwrap();
        let geodetic = |[x, z]: [f64; 2]| {
            (plane.origin_lat_rad + z / plane.metres_lat, plane.origin_lon_rad + x / plane.metres_lon)
        };
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = |low: f64, high: f64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            low + (high - low) * (seed >> 11) as f64 / (1_u64 << 53) as f64
        };
        const SIDE: f64 = 800.0;
        let mut ring = |centre: [f64; 2], corners: u32, size: f64| -> Vec<(f64, f64)> {
            let at = |i: u32| {
                let out = size * random(0.7, 1.0);
                let (sin, cos) = (f64::from(i) * std::f64::consts::TAU / f64::from(corners)).sin_cos();
                geodetic([centre[0] + out * cos, centre[1] + out * sin])
            };
            (0..corners).map(at).collect()
        };
        // A building round three sides of a yard, whose middle is in none of it, and a shed in the yard.
        let yard = |[x, z]: [f64; 2]| {
            let round = |out: f64, i: i32| {
                let (sin, cos) = (f64::from(i) * std::f64::consts::TAU / 24.0).sin_cos();
                geodetic([x + out * cos, z + out * sin])
            };
            let walls = (2..=22).map(|i| round(75.0, i)).chain((2..=22).rev().map(|i| round(65.0, i)));
            let shed = [[30.0, 0.0], [36.0, 0.0], [36.0, 4.0]].map(|[a, b]| geodetic([x + a, z + b]));
            [walls.collect(), shed.to_vec()].map(|ring| BuildingFootprint { ring })
        };
        let mut yards = Vec::new();
        let tiles: Vec<_> = (0..30_u32)
            .map(|i| {
                // Not in the order of how near they are to anything.
                let i = i * 7 % 30;
                let corner = [f64::from(i % 6) - 3.0, f64::from(i / 6) - 2.5].map(|v| v * SIDE);
                let spot = |i: u32| {
                    [
                        corner[0] + f64::from(i * 37 % 100) * SIDE / 100.0,
                        corner[1] + f64::from(i) * SIDE / 40.0,
                    ]
                };
                // Three tiles have no buildings, and three have yards alone.
                let buildings: Vec<_> = match i % 10 {
                    4 => vec![],
                    9 => {
                        let middles = (0..8).map(|n| spot(5 * n));
                        yards.extend(middles.clone());
                        middles.flat_map(yard).collect()
                    }
                    _ => (0..40).map(|n| BuildingFootprint { ring: ring(spot(n), 5, 30.0) }).collect(),
                };
                let water = match i % 3 {
                    0 => vec![],
                    1 => (0..4).map(|n| WaterOutline { rings: vec![ring(spot(9 * n), 9, 60.0)] }).collect(),
                    _ => {
                        let middle = corner.map(|v| v + 0.5 * SIDE);
                        vec![WaterOutline { rings: vec![ring(middle, 60, 480.0), ring(middle, 20, 90.0)] }]
                    }
                };
                NearTile::new(buildings, water)
            })
            .collect();
        let near: Vec<_> = tiles.iter().collect();
        let build = || ProjectedObstacles::build(&airport, None, Near::tiles(&near)).unwrap().1;
        let all = build();
        let buildings: Vec<_> =
            tiles.iter().flat_map(|t| &t.buildings).map(|b| all.closed(&b.ring)).collect();
        let water: Vec<Vec<_>> = (tiles.iter().flat_map(|t| &t.water))
            .map(|w| w.rings.iter().map(|ring| all.closed(ring)).collect())
            .collect();
        let round = |corners: &mut dyn Iterator<Item = [f64; 2]>| {
            corners.fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(low, high), p| {
                ([0, 1].map(|i| low[i].min(p[i])), [0, 1].map(|i| high[i].max(p[i])))
            })
        };
        let of_all = build();
        for group in &of_all.buildings {
            let corners = &of_all.buildings_in(group).corners;
            assert_eq!((group.low, group.high), round(&mut corners.iter().copied()));
        }
        for group in &of_all.water {
            let shores = of_all.water_in(group).iter().flatten();
            assert_eq!((group.low, group.high), round(&mut shores.flat_map(|s| &s.points).copied()));
        }
        let taken = |of: &ProjectedObstacles<'_>| {
            let buildings = of.buildings.iter().filter(|group| group.projected.get().is_some()).count();
            (buildings, of.water.iter().filter(|group| group.projected.get().is_some()).count())
        };

        let (mut wet, mut dry, mut far_from_shore) = (0, 0, 0);
        // Places all over, and one in the middle of each yard.
        let all_over = (-24..=24)
            .flat_map(|i| (-20..=20).map(move |j| [103.4 * f64::from(i), 103.4 * f64::from(j)]))
            .chain(yards);
        for [x, z] in all_over {
            let quad = [[x, z], [x + 5.0, z + 3.0], [x + 2.0, z + 8.0], [x - 3.0, z + 5.0]];
            let nearest = buildings
                .iter()
                .map(|ring| quad_to_polygon_clearance(&quad, ring))
                .fold(f64::INFINITY, f64::min);
            assert_eq!(all.min_building_clearance(&quad).to_bits(), nearest.to_bits(), "at {x}, {z}");
            let off = |rings: &Vec<_>| quad_to_multipolygon_clearance(&quad, rings);
            let is_dry = water.iter().all(|rings| off(rings) >= FIXTURE_WATER_CLEARANCE_M);
            assert_eq!(all.is_dry(&quad), is_dry, "at {x}, {z}");
            let shore = (water.iter().flatten().flat_map(|ring| ring.windows(2)))
                .map(|e| segment_to_quad_distance(e[0], e[1], &quad))
                .fold(f64::INFINITY, f64::min);
            far_from_shore += usize::from(!is_dry && shore > 50.0);
            *if is_dry { &mut dry } else { &mut wet } += 1;
        }
        assert!(wet > 300 && dry > 300 && far_from_shore > 150, "{wet}, {dry}, {far_from_shore}");
        assert_eq!(taken(&all), (all.buildings.len(), all.water.len()));

        // One place asks about the tiles near it alone.
        let one = build();
        let quad = [[0.0, 0.0], [5.0, 3.0], [2.0, 8.0], [-3.0, 5.0]];
        assert_eq!(one.min_building_clearance(&quad).to_bits(), all.min_building_clearance(&quad).to_bits());
        assert_eq!(one.is_dry(&quad), all.is_dry(&quad));
        let (built, wet) = taken(&one);
        assert!(built <= 4 && wet <= 4, "{built} and {wet} of {}", tiles.len());
    }
}
