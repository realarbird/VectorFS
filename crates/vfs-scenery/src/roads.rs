//! Road surfaces from a tile's transportation lines, laid as decals on the ground the G-buffer
//! holds (vfs-render's decal stage; scenery.wgsl's `vs_road` and `fs_road`). The photograph shows
//! the roads, but from near the ground they blur into it. A decal lays crisp asphalt, its grain
//! and its markings on whatever surface the terrain draws there, at any level of detail: it needs
//! no height of its own, only a box around the ground.
//!
//! Each road is cut into segments at most `ROAD_STEP_M` long, each a capsule of its paved half
//! width about the line between its ends on the ground. A segment draws as a box `ROAD_BOX_M`
//! above and below that line, which the fragment narrows to the capsule on the surface it finds
//! at each pixel, keeping only ground that faces up and isn't water or glass. Bridges and tunnels
//! keep the photograph's deck or the ground over them; paths, railways and ferries aren't roads.
//! Widths, colours and markings by class follow US practice (the MUTCD's yellow centre lines
//! between opposing traffic and white edge and lane lines); all estimates.

use crate::exclusion::ExclusionPolygon;
use crate::mesh::{dependency_keys, ecef, geo};
use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};
use std::collections::BTreeSet;
use vfs_core::{
    geodesy::WGS84_A,
    types::{TerrainQuality, TerrainSampler},
};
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
/// a one-way roadway's white lane lines, yellow edge on its left and white on its right.
pub const MARKINGS_NONE: u32 = 0;
pub const MARKINGS_DASHED: u32 = 1;
pub const MARKINGS_DOUBLE: u32 = 2;
pub const MARKINGS_LANES: u32 = 3;

/// A road class's look: the order it's drawn in (minor roads first, so a main road's markings
/// run on through a junction), its paved width both ways and one way, metres, and its markings
/// both ways and one way.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Class {
    rank: u32,
    width_m: f64,
    oneway_width_m: f64,
    markings: u32,
    oneway_markings: u32,
}

fn class(name: &str, service: Option<&str>) -> Option<Class> {
    let c = |rank, width_m, oneway_width_m, markings, oneway_markings| Class {
        rank,
        width_m,
        oneway_width_m,
        markings,
        oneway_markings,
    };
    Some(match name {
        // Divided highways are mapped a carriageway a line, one way: two or three lanes and
        // shoulders.
        "motorway" => c(7, 22.0, 11.0, MARKINGS_DOUBLE, MARKINGS_LANES),
        "trunk" => c(6, 14.0, 9.0, MARKINGS_DOUBLE, MARKINGS_LANES),
        "primary" => c(5, 13.0, 8.0, MARKINGS_DOUBLE, MARKINGS_LANES),
        "secondary" => c(4, 11.0, 7.0, MARKINGS_DOUBLE, MARKINGS_LANES),
        "tertiary" => c(3, 9.0, 6.0, MARKINGS_DASHED, MARKINGS_LANES),
        // Residential streets: two lanes and room to park, unmarked.
        "minor" => c(2, 7.5, 5.5, MARKINGS_NONE, MARKINGS_NONE),
        "busway" => c(2, 7.0, 4.0, MARKINGS_NONE, MARKINGS_NONE),
        "raceway" => c(2, 10.0, 10.0, MARKINGS_NONE, MARKINGS_NONE),
        "service" => {
            let w = match service {
                Some("driveway") => 3.5,
                Some("parking_aisle") => 6.0,
                Some("alley") => 4.5,
                _ => 5.0,
            };
            c(1, w, w, MARKINGS_NONE, MARKINGS_NONE)
        }
        "track" => c(0, 3.0, 3.0, MARKINGS_NONE, MARKINGS_NONE),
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
    /// way against its line's direction.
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
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoadStats {
    pub segments: usize,
    /// Roads left to the photograph: bridges and tunnels.
    pub brunnels: usize,
    /// Segments inside an airport kit's exclusion masks.
    pub excluded: usize,
    /// Segments with ground not yet loaded under an end.
    pub missing_surface: usize,
    pub limited: bool,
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
pub fn place_roads(
    tile: &VectorTile,
    surface: &SurfaceSnapshot,
    centre: DVec3,
    exclusions: &[ExclusionPolygon],
    targets: &mut BTreeSet<TileKey>,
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
    'roads: for feature in &tile.transportation {
        let a = &feature.attributes;
        let Some(name) = a.class.as_deref() else { continue };
        let Some(class) = class(name, a.service.as_deref()) else { continue };
        if feature.extent == 0 || feature.extent > 1 << 20 {
            continue;
        }
        let Geometry::Lines(lines) = &feature.geometry else { continue };
        if matches!(a.brunnel.as_deref(), Some("bridge" | "tunnel")) {
            stats.brunnels += 1;
            continue;
        }
        let oneway = a.oneway;
        let unpaved = match a.surface.as_deref() {
            Some("unpaved") => true,
            Some("paved") => false,
            _ => name == "track",
        };
        let (width, markings) = if oneway != 0 {
            (class.oneway_width_m, class.oneway_markings)
        } else {
            (class.width_m, class.markings)
        };
        let markings = if unpaved { MARKINGS_NONE } else { markings };
        let kind = class.rank | markings << 4 | u32::from(unpaved) << 8 | u32::from(oneway < 0) << 9;
        let scale = EXTENT / f64::from(feature.extent);
        for line in lines {
            let points: Vec<DVec2> =
                line.iter().map(|p| DVec2::new(p.x.into(), p.y.into()) * scale).collect();
            let mut along = 0.0;
            for w in points.windows(2) {
                let (p, q) = (w[0], w[1]);
                let length = p.distance(q);
                if length <= 0.0 {
                    continue;
                }
                if let Some((t0, t1)) = clip(p, q, EXTENT) {
                    let (first, last) = (p.lerp(q, t0), p.lerp(q, t1));
                    let pieces = ((first.distance(last) / step).ceil() as usize).max(1);
                    let mut ground = |t: f64| {
                        let at = first.lerp(last, t);
                        dependency_keys(key, rounded(at), EXTENT as u32, targets);
                        let (lat, lon) = geo(key, at, EXTENT as u32);
                        let sample = surface.sample(lat, lon);
                        (sample.quality != TerrainQuality::Stale)
                            .then(|| (ecef(lat, lon, sample.height_ellipsoid) - centre, (lat, lon)))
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
    segments.sort_by_key(RoadSegment::rank);
    stats.segments = segments.len();
    (segments, stats)
}
