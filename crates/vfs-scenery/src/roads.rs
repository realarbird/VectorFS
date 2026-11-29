//! Road surfaces from a tile's transportation lines, laid as decals on the ground the G-buffer
//! holds (vfs-render's decal stage; scenery.wgsl's `vs_road` and `fs_road`). The photograph shows
//! the roads, but from near the ground they blur into it. A decal lays crisp asphalt, its grain
//! and its markings on whatever surface the terrain draws there, at any level of detail: it needs
//! no height of its own, only a box around the ground.
//!
//! Each road is cut into segments at most `ROAD_STEP_M` long, each a capsule of its paved half
//! width about the line between its ends on the ground. A segment draws as a box `ROAD_BOX_M`
//! above and below that line, which the fragment narrows to the capsule on the surface it finds
//! at each pixel, keeping only ground that faces up and isn't water or glass. A bridge's road lies
//! on its deck (`bridges`), which over water stands clear of it; tunnels keep the ground over them;
//! ferries and piers aren't on the ground.
//! Footways, cycleways and trails lie too, and railways, their ballast, sleepers and rails.
//! Widths, colours and markings by class follow US practice (the MUTCD's yellow centre lines
//! between opposing traffic and white edge and lane lines); all estimates.

use crate::exclusion::ExclusionPolygon;
use crate::mesh::{Dependencies, dependency_keys, ecef, geo};
use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;
use vfs_core::{geodesy::WGS84_A, types::TerrainQuality};
use vfs_world::{
    SurfaceSnapshot,
    tiles::TileKey,
    vector::{Geometry, Point, VectorTile},
};

/// The longest segment, metres: the ground between its ends is taken as straight, so its box
/// has to reach the ground all along it; and how far the box reaches above and below the line,
/// metres (scenery.wgsl's `ROAD_BOX_M`), past the ground's bends between samples and the
/// terrain's coarser levels of detail, short of most roofs and tree crowns.
pub const ROAD_STEP_M: f64 = 25.0;
pub const ROAD_BOX_M: f64 = 4.0;
/// Segments kept for one tile at most; past this its remaining roads keep the photograph.
const MAX_TILE_ROAD_SEGMENTS: usize = 60_000;

/// No markings; a dashed yellow centre line; a double yellow centre line with white edge lines;
/// a one-way roadway's white lane lines, yellow edge on its left and white on its right; a
/// railway's sleepers and two rails at standard gauge; a tramway's rails alone, set in the street.
pub const MARKINGS_NONE: u32 = 0;
pub const MARKINGS_DASHED: u32 = 1;
pub const MARKINGS_DOUBLE: u32 = 2;
pub const MARKINGS_LANES: u32 = 3;
pub const MARKINGS_RAIL: u32 = 4;
pub const MARKINGS_TRAM: u32 = 5;
/// A continental crosswalk: white bars along the traffic, across a road's mouth; and a stop line,
/// solid white across the lanes coming to the junction.
pub const MARKINGS_CROSSWALK: u32 = 6;
pub const MARKINGS_STOP: u32 = 7;
/// A stop line, `STOP_LINE_M` wide, `STOP_GAP_M` before the crosswalk, across the lanes coming
/// to the junction: the right half of a two-way street (traffic keeps right), all of a one-way
/// street coming to it, none of one leaving it. Estimates after the MUTCD's 12 to 24 inches.
pub const STOP_LINE_M: f64 = 0.6;
pub const STOP_GAP_M: f64 = 1.2;
/// Crosswalks: where a street (minor or larger) ends on a main road (tertiary or larger) in a
/// built-up place (the streetlamps' test), a crosswalk `CROSSWALK_M` wide lies across the street's
/// mouth, `CROSSWALK_SETBACK_M` back from the main road's edge, its bars `CROSSWALK_BAR_M` wide
/// every twice that (MUTCD's high-visibility pattern). Drawn after everything else. Estimates.
pub const CROSSWALK_M: f64 = 3.0;
pub const CROSSWALK_SETBACK_M: f64 = 1.0;
pub const CROSSWALK_BAR_M: f64 = 0.6;
/// A crosswalk's draw order, after the railways'.
const CROSSWALK_RANK: u32 = 10;
/// What a way is surfaced with: asphalt (its shade by class), concrete (footways), paving
/// (pedestrian streets) or a railway's ballast. Unpaved ways are dirt whatever their class's.
pub const MATERIAL_ASPHALT: u32 = 0;
pub const MATERIAL_CONCRETE: u32 = 1;
pub const MATERIAL_PAVING: u32 = 2;
pub const MATERIAL_BALLAST: u32 = 3;

/// A way's look: the order it's drawn in (paths first, then minor roads up to motorways, so a
/// main road's markings run on through a junction, then railways over them at level crossings),
/// its width both ways and one way, metres, its markings both ways and one way, its material
/// and whether it is unpaved unless mapped paved.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Class {
    rank: u32,
    width_m: f64,
    oneway_width_m: f64,
    markings: u32,
    oneway_markings: u32,
    material: u32,
    unpaved: bool,
}

fn class(name: &str, subclass: Option<&str>, service: Option<&str>) -> Option<Class> {
    let road = |rank, width_m, oneway_width_m, markings, oneway_markings| Class {
        rank,
        width_m,
        oneway_width_m,
        markings,
        oneway_markings,
        material: MATERIAL_ASPHALT,
        unpaved: false,
    };
    let way = |rank, width_m: f64, markings, material, unpaved| Class {
        rank,
        width_m,
        oneway_width_m: width_m,
        markings,
        oneway_markings: markings,
        material,
        unpaved,
    };
    Some(match name {
        // Divided highways are mapped a carriageway a line, one way: two or three lanes and
        // shoulders.
        "motorway" => road(8, 22.0, 11.0, MARKINGS_DOUBLE, MARKINGS_LANES),
        "trunk" => road(7, 14.0, 9.0, MARKINGS_DOUBLE, MARKINGS_LANES),
        "primary" => road(6, 13.0, 8.0, MARKINGS_DOUBLE, MARKINGS_LANES),
        "secondary" => road(5, 11.0, 7.0, MARKINGS_DOUBLE, MARKINGS_LANES),
        "tertiary" => road(4, 9.0, 6.0, MARKINGS_DASHED, MARKINGS_LANES),
        // Residential streets: two lanes and room to park, unmarked.
        "minor" => road(3, 7.5, 5.5, MARKINGS_NONE, MARKINGS_NONE),
        "busway" => road(3, 7.0, 4.0, MARKINGS_NONE, MARKINGS_NONE),
        "raceway" => road(3, 10.0, 10.0, MARKINGS_NONE, MARKINGS_NONE),
        "service" => {
            let w = match service {
                Some("driveway") => 3.5,
                Some("parking_aisle") => 6.0,
                Some("alley") => 4.5,
                _ => 5.0,
            };
            road(2, w, w, MARKINGS_NONE, MARKINGS_NONE)
        }
        "track" => way(1, 3.0, MARKINGS_NONE, MATERIAL_ASPHALT, true),
        // Sidewalks and footways concrete, cycleways asphalt, trails and bridleways earth,
        // pedestrian streets paved; steps, platforms and indoor corridors aren't on the ground.
        "path" => match subclass {
            Some("footway" | "sidewalk" | "crossing") => way(0, 2.0, MARKINGS_NONE, MATERIAL_CONCRETE, false),
            Some("cycleway") => way(0, 2.5, MARKINGS_NONE, MATERIAL_ASPHALT, false),
            Some("pedestrian") => way(0, 4.0, MARKINGS_NONE, MATERIAL_PAVING, false),
            Some("path" | "bridleway") | None => way(0, 1.5, MARKINGS_NONE, MATERIAL_ASPHALT, true),
            _ => return None,
        },
        // A track on its ballast, 3.4 m across the shoulders; a tramway's rails in the street.
        "rail" | "transit" => match subclass {
            Some("tram") => way(9, 2.0, MARKINGS_TRAM, MATERIAL_ASPHALT, false),
            Some("funicular" | "monorail") => return None,
            _ => way(9, 3.4, MARKINGS_RAIL, MATERIAL_BALLAST, false),
        },
        _ => return None,
    })
}

/// One segment of a road as the shader reads it, an instance.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct RoadSegment {
    /// Where its line starts on the ground, relative to the tile's centre.
    pub start: [f32; 3],
    /// Half its paved width, metres.
    pub half: f32,
    /// Where its line ends.
    pub end: [f32; 3],
    /// How far along its road's line it starts, metres, for the dashes.
    pub along: f32,
    /// Its look: bits 0 to 3 its class's rank, 4 to 7 its markings, bit 8 unpaved, bit 9 one
    /// way against its line's direction, bits 10 and 11 its material, bit 12 one way at all, bit
    /// 13 on a bridge's deck.
    pub kind: u32,
    pub _pad: [u32; 3],
}
impl RoadSegment {
    pub fn rank(&self) -> u32 {
        self.kind & 15
    }
    pub fn markings(&self) -> u32 {
        (self.kind >> 4) & 15
    }
    pub fn unpaved(&self) -> bool {
        self.kind & (1 << 8) != 0
    }
    pub fn reversed(&self) -> bool {
        self.kind & (1 << 9) != 0
    }
    pub fn material(&self) -> u32 {
        (self.kind >> 10) & 3
    }
    pub fn oneway(&self) -> bool {
        self.kind & (1 << 12) != 0
    }
    pub fn bridge(&self) -> bool {
        self.kind & (1 << 13) != 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoadStats {
    pub segments: usize,
    /// Roads left to the photograph: tunnels.
    pub brunnels: usize,
    /// Bridges laid on decks (`bridges`).
    pub bridges: usize,
    /// Segments inside an airport kit's exclusion masks.
    pub excluded: usize,
    /// Segments with ground not yet loaded under an end.
    pub missing_surface: usize,
    pub limited: bool,
    /// Crosswalks laid, and streets' mouths on main roads left without one as too few buildings
    /// stand near.
    pub crosswalks: usize,
    pub rural_junctions: usize,
    /// Stop lines laid before the crosswalks.
    pub stop_lines: usize,
}

/// Bridges. The photograph shows a bridge's deck, but over water the scenery's water lies on the
/// photograph and hides it, so a bridge has a deck of its own. It stands `BRIDGE_CLEARANCE_M` over
/// the water it crosses (the tile's water polygons; the elevation models flatten water to its
/// surface, and the sea to its floor or 0) and `DECK_LIFT_M` over the ground elsewhere, and rises
/// and falls at `BRIDGE_GRADE` at most, so it ramps up from the bank to its span. The mesh lays a
/// slab `DECK_DEPTH_M` deep under it where it stands over the ground by more than
/// `DECK_RAISED_M`, `DECK_MARGIN_M` wider than the road on each side (its parapets and walks), and
/// the road's decal and lamps lie on its top. A bridge over a road or a railway stays on the
/// ground: the photograph shows it there. Estimates.
pub(crate) const BRIDGE_CLEARANCE_M: f64 = 8.0;
pub(crate) const BRIDGE_GRADE: f64 = 0.05;
pub(crate) const DECK_LIFT_M: f64 = 0.2;
pub(crate) const DECK_RAISED_M: f64 = 0.3;
pub(crate) const DECK_DEPTH_M: f64 = 1.5;
pub(crate) const DECK_MARGIN_M: f64 = 1.0;
/// How far a deck's height reaches: its clearance's ramp at its grade. A tile carries its lines
/// only 64 of its 4 096 units past its edges, some 30 m, so a ramp that starts in one tile and
/// rises in the next is worked out from both tiles' lines: each tile's samples are its own lines'
/// inside it, so two tiles find one height where a bridge crosses between them.
pub(crate) const DECK_REACH_M: f64 = BRIDGE_CLEARANCE_M / BRIDGE_GRADE;

/// A point of a bridge's deck: where, in its tile's 4 096 units; how far along its line, metres;
/// the deck's top and the ground under it over mean sea level, and the geoid's height there over
/// the ellipsoid.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DeckPoint {
    pub at: DVec2,
    pub along_m: f64,
    pub msl: f64,
    pub ground: f64,
    pub geoid: f64,
}
/// A run of one of a tile's bridge lines inside it (`tile.transportation[feature]`'s `line`th):
/// its deck's points, at every bend and at most a road step apart, as its road's segments are,
/// and the deck's half width, tile units.
#[derive(Clone, Debug)]
pub(crate) struct Bridge {
    pub feature: usize,
    pub line: usize,
    pub half: f64,
    pub points: Vec<DeckPoint>,
}
impl Bridge {
    /// The deck's top and the geoid at `along_m` along its line, if this run reaches there.
    pub(crate) fn at(&self, along_m: f64) -> Option<(f64, f64)> {
        let (first, last) = (self.points.first()?, self.points.last()?);
        if along_m < first.along_m - 1e-6 || along_m > last.along_m + 1e-6 || self.points.len() < 2 {
            return None;
        }
        let i = self.points.partition_point(|p| p.along_m < along_m).clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let t = ((along_m - a.along_m) / (b.along_m - a.along_m).max(1e-9)).clamp(0.0, 1.0);
        Some((a.msl + (b.msl - a.msl) * t, a.geoid + (b.geoid - a.geoid) * t))
    }
}
/// A tile's bridges: their decks, how many runs wait for ground not yet loaded, and the
/// neighbouring tiles whose bridges they looked to, there or not.
#[derive(Debug, Default)]
pub(crate) struct Bridges {
    pub runs: Vec<Bridge>,
    pub missing: usize,
    pub neighbours: Vec<TileKey>,
}

/// A bridge line's run inside its tile: its feature, line, class rank and deck half width,
/// metres, and its points, each with how far along the line it lies, metres.
struct BridgeRun {
    feature: usize,
    line: usize,
    rank: u32,
    half_m: f64,
    points: Vec<(DVec2, f64)>,
}
/// `tile`'s bridge lines that roads draw, cut into runs inside it, points as `place_roads` cuts
/// its segments: at every bend and the tile's edges, and at most `step` units apart.
fn bridge_runs(tile: &VectorTile, unit_m: f64) -> Vec<BridgeRun> {
    const EXTENT: f64 = 4096.0;
    let step = ROAD_STEP_M / unit_m;
    let mut runs = Vec::new();
    for (index, feature) in tile.transportation.iter().enumerate() {
        let a = &feature.attributes;
        if a.brunnel.as_deref() != Some("bridge") || feature.extent == 0 || feature.extent > 1 << 20 {
            continue;
        }
        let Some(name) = a.class.as_deref() else { continue };
        let Some(class) = class(name, a.subclass.as_deref(), a.service.as_deref()) else { continue };
        let Geometry::Lines(lines) = &feature.geometry else { continue };
        let width = if a.oneway != 0 { class.oneway_width_m } else { class.width_m };
        let scale = EXTENT / f64::from(feature.extent);
        for (line_index, line) in lines.iter().enumerate() {
            let points: Vec<DVec2> =
                line.iter().map(|p| DVec2::new(p.x.into(), p.y.into()) * scale).collect();
            let mut along = 0.0;
            let mut run: Vec<(DVec2, f64)> = Vec::new();
            let mut finish = |run: &mut Vec<(DVec2, f64)>| {
                if run.len() > 1 {
                    runs.push(BridgeRun {
                        feature: index,
                        line: line_index,
                        rank: class.rank,
                        half_m: width / 2.0 + DECK_MARGIN_M,
                        points: std::mem::take(run),
                    });
                }
                run.clear();
            };
            for w in points.windows(2) {
                let (p, q) = (w[0], w[1]);
                let length = p.distance(q);
                if length <= 0.0 {
                    continue;
                }
                match clip(p, q, EXTENT) {
                    Some((t0, t1)) => {
                        let (first, last) = (p.lerp(q, t0), p.lerp(q, t1));
                        if run.last().is_some_and(|&(end, _)| end.distance(first) > 1e-6) {
                            finish(&mut run);
                        }
                        let pieces = ((first.distance(last) / step).ceil() as usize).max(1);
                        for i in usize::from(!run.is_empty())..=pieces {
                            let t = i as f64 / pieces as f64;
                            let at = (along + length * (t0 + (t1 - t0) * t)) * unit_m;
                            run.push((first.lerp(last, t), at));
                        }
                    }
                    None => finish(&mut run),
                }
                along += length;
            }
            finish(&mut run);
        }
    }
    runs
}

/// Metres to one of a tile's 4 096 units, east and west at its middle.
fn unit_m(key: TileKey) -> f64 {
    let (lat, _) = geo(key, DVec2::splat(0.5), 1);
    std::f64::consts::TAU * WGS84_A * lat.cos() / f64::from(1_u32 << key.z) / 4096.0
}

/// A sample of the bridges near a tile: its class rank, place in the tile's units and own deck
/// height; and water's polygons, exterior and holes, in 4 096 units.
type DeckSample = (u32, DVec2, f64);
type WaterRings = Vec<(Vec<DVec2>, Vec<Vec<DVec2>>)>;

/// Whether `p` lies in water: in one of `water`'s exteriors and none of its holes.
fn in_water(water: &WaterRings, p: DVec2) -> bool {
    let inside = |ring: &[DVec2]| {
        let mut inside = false;
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)).take(ring.len()) {
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
        }
        inside
    };
    water.iter().any(|(exterior, holes)| inside(exterior) && !holes.iter().any(|h| inside(h)))
}
/// `tile`'s water the mesh draws, rings in 4 096 units.
fn water_rings(tile: &VectorTile) -> WaterRings {
    tile.water
        .iter()
        .filter(|f| {
            f.extent > 0
                && f.extent <= 1 << 20
                && f.attributes.intermittent != Some(true)
                && f.attributes.brunnel.as_deref() != Some("tunnel")
        })
        .flat_map(|f| {
            let scale = 4096.0 / f64::from(f.extent);
            let ring = move |r: &Vec<Point>| -> Vec<DVec2> {
                r.iter().map(|p| DVec2::new(p.x.into(), p.y.into()) * scale).collect()
            };
            match &f.geometry {
                Geometry::Polygons(polygons) => {
                    polygons.iter().map(|p| (ring(&p.exterior), p.holes.iter().map(ring).collect())).collect()
                }
                _ => Vec::new(),
            }
        })
        .collect()
}

/// The decks of `tile`'s bridges on `surface`, their ramps worked out with the bridges of any of
/// its eight `neighbours` within `DECK_REACH_M` (each sampled inside itself, with its own water).
/// The ground under every sample goes into `targets`.
pub(crate) fn bridges(
    tile: &VectorTile,
    neighbours: &[&VectorTile],
    surface: &SurfaceSnapshot,
    targets: &mut Dependencies,
) -> Bridges {
    const EXTENT: f64 = 4096.0;
    let key = tile.key;
    let n = 1_i64 << key.z;
    let unit_m = unit_m(key);
    let reach = DECK_REACH_M / unit_m;
    let own = bridge_runs(tile, unit_m);
    let mut out = Bridges::default();
    if own.is_empty() {
        return out;
    }
    let last = EXTENT as i32 - 1;
    // What a point's deck would stand at on its own, over the ground or water there: `at` in
    // `from`'s units, the tile it lies in.
    let mut sample = |from: &VectorTile, water: &WaterRings, at: DVec2| {
        let rounded =
            Point { x: (at.x.round() as i32).clamp(0, last), y: (at.y.round() as i32).clamp(0, last) };
        dependency_keys(from.key, rounded, EXTENT as u32, targets);
        let (lat, lon) = geo(from.key, at, EXTENT as u32);
        let s = surface.sample_height(lat, lon);
        let target = if in_water(water, at) {
            s.height_msl.max(0.0) + BRIDGE_CLEARANCE_M
        } else {
            s.height_msl + DECK_LIFT_M
        };
        (s.quality != TerrainQuality::Stale).then_some((
            target,
            s.height_msl,
            s.height_ellipsoid - s.height_msl,
        ))
    };
    // Every sample near the tile.
    let mut samples: Vec<DeckSample> = Vec::new();
    let water = water_rings(tile);
    let mut decks: Vec<Option<Vec<DeckPoint>>> = Vec::with_capacity(own.len());
    for run in &own {
        let mut points = Some(Vec::with_capacity(run.points.len()));
        for &(at, along_m) in &run.points {
            match sample(tile, &water, at) {
                Some((target, ground, geoid)) => {
                    samples.push((run.rank, at, target));
                    if let Some(points) = &mut points {
                        points.push(DeckPoint { at, along_m, msl: target, ground, geoid });
                    }
                }
                None => points = None,
            }
        }
        out.missing += usize::from(points.is_none());
        decks.push(points);
    }
    // The neighbours its samples come within reach of, and their samples within reach of it.
    for dy in -1_i64..=1 {
        for dx in -1_i64..=1 {
            let y = i64::from(key.y) + dy;
            if (dx, dy) == (0, 0) || !(0..n).contains(&y) {
                continue;
            }
            let (low, high) = (
                DVec2::new(dx as f64, dy as f64) * EXTENT,
                DVec2::new(dx as f64 + 1.0, dy as f64 + 1.0) * EXTENT,
            );
            let near = |p: DVec2, low: DVec2, high: DVec2| p.clamp(low, high).distance(p) <= reach;
            if !own.iter().flat_map(|r| &r.points).any(|&(p, _)| near(p, low, high)) {
                continue;
            }
            let neighbour =
                TileKey { z: key.z, x: (i64::from(key.x) + dx).rem_euclid(n) as u32, y: y as u32 };
            out.neighbours.push(neighbour);
            let Some(other) = neighbours.iter().find(|t| t.key == neighbour) else { continue };
            let offset = low;
            let water = water_rings(other);
            // Cut as the neighbour cuts them for itself, so the two find the same samples.
            for run in bridge_runs(other, self::unit_m(other.key)) {
                for (at, _) in run.points {
                    if !near(at + offset, DVec2::ZERO, DVec2::splat(EXTENT)) {
                        continue;
                    }
                    if let Some((target, _, _)) = sample(other, &water, at) {
                        samples.push((run.rank, at + offset, target));
                    }
                }
            }
        }
    }
    // Each point's deck: no lower than its own, nor than any sample's of its class less the grade
    // over the way between them.
    let cell = |p: DVec2| ((p.x / reach).floor() as i64, (p.y / reach).floor() as i64);
    let mut grid: BTreeMap<(i64, i64), Vec<DeckSample>> = BTreeMap::new();
    for &s in &samples {
        grid.entry(cell(s.1)).or_default().push(s);
    }
    for (run, points) in own.iter().zip(decks) {
        let Some(mut points) = points else { continue };
        for point in &mut points {
            let (cx, cy) = cell(point.at);
            for gy in cy - 1..=cy + 1 {
                for gx in cx - 1..=cx + 1 {
                    for &(rank, at, target) in grid.get(&(gx, gy)).into_iter().flatten() {
                        let way = at.distance(point.at) * unit_m;
                        if rank == run.rank && way < DECK_REACH_M {
                            point.msl = point.msl.max(target - BRIDGE_GRADE * way);
                        }
                    }
                }
            }
        }
        out.runs.push(Bridge { feature: run.feature, line: run.line, half: run.half_m / unit_m, points });
    }
    out
}

/// The part of `p`-`q` inside the tile, `[0, extent]` on both axes, as the share of the way along
/// it where it enters and where it leaves (Liang and Barsky).
fn clip(p: DVec2, q: DVec2, extent: f64) -> Option<(f64, f64)> {
    let d = q - p;
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (dp, edge) in [(-d.x, p.x), (d.x, extent - p.x), (-d.y, p.y), (d.y, extent - p.y)] {
        if dp == 0.0 {
            if edge < 0.0 {
                return None;
            }
            continue;
        }
        let t = edge / dp;
        if dp < 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
        if t0 > t1 {
            return None;
        }
    }
    (t1 > t0).then_some((t0, t1))
}

/// The road segments of `tile`, relative to `centre`, on `surface`, leaving out those inside
/// `exclusions`, drawn minor roads first. Every elevation tile they lie on goes into `targets`, so
/// the tile is placed again when the ground under it changes.
pub(crate) fn place_roads(
    tile: &VectorTile,
    surface: &SurfaceSnapshot,
    centre: DVec3,
    exclusions: &[ExclusionPolygon],
    bridges: &[Bridge],
    targets: &mut Dependencies,
) -> (Vec<RoadSegment>, RoadStats) {
    const EXTENT: f64 = 4096.0;
    let key = tile.key;
    let mut segments = Vec::new();
    let mut stats = RoadStats::default();
    let n = f64::from(1_u32 << key.z);
    let (lat, _) = geo(key, DVec2::splat(0.5), 1);
    let unit_m = std::f64::consts::TAU * WGS84_A * lat.cos() / n / EXTENT;
    let step = ROAD_STEP_M / unit_m;
    // The ground under a point, for its dependencies, kept inside the tile: a road cut at the
    // tile's edge ends on it, which belongs to the next tile, whose neighbours reach further than
    // the ground the end is sampled from.
    let last = EXTENT as i32 - 1;
    let rounded =
        |p: DVec2| Point { x: (p.x.round() as i32).clamp(0, last), y: (p.y.round() as i32).clamp(0, last) };
    // For the crosswalks: each main road's pieces, bucketed, and each street's ends, with its
    // line from there in, its class and half width, tile units.
    let mut mains = Mains::new(EXTENT);
    let mut mouths: Vec<Mouth> = Vec::new();
    'roads: for (index, feature) in tile.transportation.iter().enumerate() {
        let a = &feature.attributes;
        let Some(name) = a.class.as_deref() else { continue };
        let Some(class) = class(name, a.subclass.as_deref(), a.service.as_deref()) else { continue };
        if feature.extent == 0 || feature.extent > 1 << 20 {
            continue;
        }
        let Geometry::Lines(lines) = &feature.geometry else { continue };
        if a.brunnel.as_deref() == Some("tunnel") {
            stats.brunnels += 1;
            continue;
        }
        let bridge = a.brunnel.as_deref() == Some("bridge");
        let oneway = a.oneway;
        let unpaved = class.material != MATERIAL_BALLAST
            && match a.surface.as_deref() {
                Some("unpaved") => true,
                Some("paved") => false,
                _ => class.unpaved,
            };
        let (width, markings) = if oneway != 0 {
            (class.oneway_width_m, class.oneway_markings)
        } else {
            (class.width_m, class.markings)
        };
        let markings = if unpaved { MARKINGS_NONE } else { markings };
        let kind = class.rank
            | markings << 4
            | u32::from(unpaved) << 8
            | u32::from(oneway < 0) << 9
            | class.material << 10
            | u32::from(oneway != 0) << 12
            | u32::from(bridge) << 13;
        let scale = EXTENT / f64::from(feature.extent);
        let half_units = width / 2.0 / unit_m;
        for (line_index, line) in lines.iter().enumerate() {
            // A bridge's road lies on its deck, between the deck's points; it ends no street's
            // mouth and takes no crosswalk.
            if bridge {
                let mut laid = false;
                for run in bridges.iter().filter(|b| (b.feature, b.line) == (index, line_index)) {
                    for w in run.points.windows(2) {
                        let [(s, sll), (e, ell)] = [w[0], w[1]].map(|p| {
                            let (lat, lon) = geo(key, p.at, EXTENT as u32);
                            (ecef(lat, lon, p.msl + p.geoid) - centre, (lat, lon))
                        });
                        let middle = ((sll.0 + ell.0) / 2.0, (sll.1 + ell.1) / 2.0);
                        if exclusions.iter().any(|mask| mask.contains(middle.0, middle.1)) {
                            stats.excluded += 1;
                            continue;
                        }
                        if segments.len() >= MAX_TILE_ROAD_SEGMENTS {
                            stats.limited = true;
                            break 'roads;
                        }
                        segments.push(RoadSegment {
                            start: s.as_vec3().to_array(),
                            half: (width / 2.0) as f32,
                            end: e.as_vec3().to_array(),
                            along: w[0].along_m as f32,
                            kind,
                            _pad: [0; 3],
                        });
                        laid = true;
                    }
                }
                stats.bridges += usize::from(laid);
                continue;
            }
            let points: Vec<DVec2> =
                line.iter().map(|p| DVec2::new(p.x.into(), p.y.into()) * scale).collect();
            if !unpaved
                && class.material == MATERIAL_ASPHALT
                && (3..=8).contains(&class.rank)
                && points.len() > 1
            {
                if class.rank >= 4 {
                    for w in points.windows(2) {
                        mains.add(index, class.rank, w[0], w[1], half_units);
                    }
                }
                let mut inward = points.clone();
                let (half, rank) = (half_units, class.rank);
                mouths.push(Mouth { index, rank, half, line: points.clone(), oneway });
                inward.reverse();
                mouths.push(Mouth { index, rank, half, line: inward, oneway: -oneway });
            }
            let mut along = 0.0;
            // The ground under the last point sampled, which the next piece of the line starts
            // from: a sample is the dearest part of laying a road.
            type Ground = Option<(DVec3, (f64, f64))>;
            let mut shared: Option<(DVec2, Ground)> = None;
            for w in points.windows(2) {
                let (p, q) = (w[0], w[1]);
                let length = p.distance(q);
                if length <= 0.0 {
                    continue;
                }
                if let Some((t0, t1)) = clip(p, q, EXTENT) {
                    let (first, last) = (p.lerp(q, t0), p.lerp(q, t1));
                    let pieces = ((first.distance(last) / step).ceil() as usize).max(1);
                    let mut ground = |t: f64| -> Ground {
                        let at = first.lerp(last, t);
                        if let Some((point, sampled)) = shared
                            && point == at
                        {
                            return sampled;
                        }
                        dependency_keys(key, rounded(at), EXTENT as u32, targets);
                        let (lat, lon) = geo(key, at, EXTENT as u32);
                        let sample = surface.sample_height(lat, lon);
                        let sampled = (sample.quality != TerrainQuality::Stale)
                            .then(|| (ecef(lat, lon, sample.height_ellipsoid) - centre, (lat, lon)));
                        shared = Some((at, sampled));
                        sampled
                    };
                    let mut from = ground(0.0);
                    for i in 0..pieces {
                        let to = ground((i + 1) as f64 / pieces as f64);
                        let start_m = (along + length * (t0 + (t1 - t0) * i as f64 / pieces as f64)) * unit_m;
                        let (Some((s, sll)), Some((e, ell))) = (from, to) else {
                            stats.missing_surface += 1;
                            from = to;
                            continue;
                        };
                        from = to;
                        let middle = ((sll.0 + ell.0) / 2.0, (sll.1 + ell.1) / 2.0);
                        if exclusions.iter().any(|mask| mask.contains(middle.0, middle.1)) {
                            stats.excluded += 1;
                            continue;
                        }
                        if segments.len() >= MAX_TILE_ROAD_SEGMENTS {
                            stats.limited = true;
                            break 'roads;
                        }
                        segments.push(RoadSegment {
                            start: s.as_vec3().to_array(),
                            half: (width / 2.0) as f32,
                            end: e.as_vec3().to_array(),
                            along: start_m as f32,
                            kind,
                            _pad: [0; 3],
                        });
                    }
                }
                along += length;
            }
        }
    }
    // A street mapped as one way across a main road has two mouths there, one each way from
    // where it crosses.
    let mut crossings = Vec::new();
    for mouth in mouths.iter().step_by(2) {
        for (k, w) in mouth.line.windows(2).enumerate() {
            for x in mains.crossing(w[0], w[1], mouth.index, mouth.rank) {
                // Not at its ends: those are mouths already.
                if x.distance(mouth.line[0]) < 1.0 || x.distance(*mouth.line.last().unwrap()) < 1.0 {
                    continue;
                }
                let mut ahead = vec![x];
                ahead.extend_from_slice(&mouth.line[k + 1..]);
                let mut behind = vec![x];
                behind.extend(mouth.line[..=k].iter().rev());
                crossings.push(Mouth { line: ahead, ..*mouth });
                crossings.push(Mouth { line: behind, oneway: -mouth.oneway, ..*mouth });
            }
        }
    }
    mouths.extend(crossings);
    // Crosswalks across the streets' mouths on main roads in built-up places.
    let buildings = crate::lamps::Buildings::new(tile, EXTENT, 64.0);
    let reach = crate::lamps::BUILT_UP_REACH_M / unit_m;
    for mouth in &mouths {
        let end = mouth.line[0];
        if stats.limited || !(0.0..EXTENT).contains(&end.x) || !(0.0..EXTENT).contains(&end.y) {
            continue;
        }
        // The main road it ends on, of a higher class (a road of the same class ending on
        // another is more often one way of it continuing into the next): within its half width
        // and 2 m of its line.
        let Some(main_half) = mains.ending_on(end, 2.0 / unit_m, mouth.index, mouth.rank) else {
            continue;
        };
        let back = main_half + (CROSSWALK_SETBACK_M + CROSSWALK_M / 2.0) / unit_m;
        // Back along the street's own line, however it bends.
        let Some((middle, into)) = point_along(&mouth.line, back) else {
            continue;
        };
        if buildings.around(end, reach, EXTENT) < crate::lamps::BUILT_UP_BUILDINGS {
            stats.rural_junctions += 1;
            continue;
        }
        let across = into.perp() * mouth.half;
        let mut ground = |at: DVec2| {
            dependency_keys(key, rounded(at), EXTENT as u32, targets);
            let (lat, lon) = geo(key, at, EXTENT as u32);
            let sample = surface.sample_height(lat, lon);
            (sample.quality != TerrainQuality::Stale)
                .then(|| ecef(lat, lon, sample.height_ellipsoid) - centre)
        };
        let (Some(s), Some(e)) = (ground(middle - across), ground(middle + across)) else {
            stats.missing_surface += 1;
            continue;
        };
        let (lat, lon) = geo(key, middle, EXTENT as u32);
        if exclusions.iter().any(|mask| mask.contains(lat, lon)) {
            stats.excluded += 1;
            continue;
        }
        if segments.len() >= MAX_TILE_ROAD_SEGMENTS {
            stats.limited = true;
            break;
        }
        segments.push(RoadSegment {
            start: s.as_vec3().to_array(),
            half: (CROSSWALK_M / 2.0) as f32,
            end: e.as_vec3().to_array(),
            along: 0.0,
            kind: CROSSWALK_RANK | MARKINGS_CROSSWALK << 4,
            _pad: [0; 3],
        });
        stats.crosswalks += 1;
        // The stop line before it, across the lanes coming to the junction: those on the
        // right of traffic heading out along the line (in tile units, y runs south, so the
        // right of a way `w` is `-w.perp()`).
        if mouth.oneway > 0 {
            continue;
        }
        let stop = back + (CROSSWALK_M / 2.0 + STOP_GAP_M + STOP_LINE_M / 2.0) / unit_m;
        let Some((at, way)) = point_along(&mouth.line, stop) else { continue };
        let right = -way.perp() * mouth.half;
        let (from, to) = if mouth.oneway < 0 { (at - right, at + right) } else { (at, at + right) };
        let (Some(s), Some(e)) = (ground(from), ground(to)) else {
            stats.missing_surface += 1;
            continue;
        };
        if segments.len() >= MAX_TILE_ROAD_SEGMENTS {
            stats.limited = true;
            break;
        }
        segments.push(RoadSegment {
            start: s.as_vec3().to_array(),
            half: (STOP_LINE_M / 2.0) as f32,
            end: e.as_vec3().to_array(),
            along: 0.0,
            kind: CROSSWALK_RANK | MARKINGS_STOP << 4,
            _pad: [0; 3],
        });
        stats.stop_lines += 1;
    }
    // By rank (the pass finds each tile's traffic by it), a bridge's after the ground's.
    segments.sort_by_key(|r| (r.rank(), r.bridge()));
    stats.segments = segments.len();
    (segments, stats)
}

/// A street's end, for a crosswalk: its feature, class rank and half width, tile units, and its
/// line from that end in.
#[derive(Clone)]
struct Mouth {
    index: usize,
    rank: u32,
    half: f64,
    line: Vec<DVec2>,
    /// Its traffic: 1 one way in from the end (leaving the junction), -1 one way out (coming to
    /// it), 0 both ways.
    oneway: i8,
}

/// A main road's piece, tile units: its feature, class rank, ends and half width.
#[derive(Clone, Copy)]
struct MainPiece {
    index: usize,
    rank: u32,
    a: DVec2,
    b: DVec2,
    half: f64,
}

/// Main roads' pieces, bucketed by cell.
struct Mains {
    cell: f64,
    cells: i64,
    buckets: Vec<Vec<MainPiece>>,
}
impl Mains {
    fn new(extent: f64) -> Self {
        let cell = 128.0;
        let cells = (extent / cell).ceil() as i64;
        Self { cell, cells, buckets: vec![Vec::new(); (cells * cells) as usize] }
    }
    fn bucket(&self, p: DVec2) -> (i64, i64) {
        (
            ((p.x / self.cell).floor() as i64).clamp(0, self.cells - 1),
            ((p.y / self.cell).floor() as i64).clamp(0, self.cells - 1),
        )
    }
    /// Adds a piece to every cell its bounds, widened by its half width and a margin past the
    /// 2 m `ending_on` allows (8 units, some 3.5 m at the equator), touch.
    fn add(&mut self, index: usize, rank: u32, a: DVec2, b: DVec2, half: f64) {
        let reach = half + 8.0;
        let (lo, hi) = (self.bucket(a.min(b) - reach), self.bucket(a.max(b) + reach));
        for j in lo.1..=hi.1 {
            for i in lo.0..=hi.0 {
                self.buckets[(j * self.cells + i) as usize].push(MainPiece { index, rank, a, b, half });
            }
        }
    }
    /// Where the piece `p`-`q` of feature `index` crosses the line of a road of a class above
    /// `rank`, one point a crossing.
    fn crossing(&self, p: DVec2, q: DVec2, index: usize, rank: u32) -> Vec<DVec2> {
        let (lo, hi) = (self.bucket(p.min(q)), self.bucket(p.max(q)));
        let mut found: Vec<DVec2> = Vec::new();
        for j in lo.1..=hi.1 {
            for i in lo.0..=hi.0 {
                for m in &self.buckets[(j * self.cells + i) as usize] {
                    if m.index == index || m.rank <= rank {
                        continue;
                    }
                    let (d, e) = (q - p, m.b - m.a);
                    let across = d.perp_dot(e);
                    if across.abs() < 1e-9 {
                        continue;
                    }
                    let t = (m.a - p).perp_dot(e) / across;
                    let u = (m.a - p).perp_dot(d) / across;
                    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                        let x = p + d * t;
                        if found.iter().all(|f| f.distance(x) > 1.0) {
                            found.push(x);
                        }
                    }
                }
            }
        }
        found
    }
    /// The half width of the widest road of a class above `rank`, other than feature `index`,
    /// that `p` lies within its half width and `margin` of.
    fn ending_on(&self, p: DVec2, margin: f64, index: usize, rank: u32) -> Option<f64> {
        let (i, j) = self.bucket(p);
        self.buckets[(j * self.cells + i) as usize]
            .iter()
            .filter(|m| m.index != index && m.rank > rank && segment_distance(p, m.a, m.b) <= m.half + margin)
            .map(|m| m.half)
            .reduce(f64::max)
    }
}

/// The point `distance` along `line` from its start, and the way the line runs there, if it is
/// that long.
fn point_along(line: &[DVec2], distance: f64) -> Option<(DVec2, DVec2)> {
    let mut left = distance;
    for w in line.windows(2) {
        let length = w[0].distance(w[1]);
        if length > 0.0 && left <= length {
            let way = (w[1] - w[0]) / length;
            return Some((w[0] + way * left, way));
        }
        left -= length;
    }
    None
}

/// The distance from `p` to the segment `a`-`b`.
fn segment_distance(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t =
        if d.length_squared() > 0.0 { ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    (a + d * t).distance(p)
}
