//! Streetlights along the roads of built-up places, from a tile's transportation lines.
//!
//! A lamp stands at the roadside every so many metres, by the road's class, where enough
//! buildings stand near it; rural roads stay dark. Each is a fixture whose light goes mostly down
//! and a pool of that light on the ground below it, which is most of what an aircraft above sees
//! (scenery.wgsl). Their photocells switch them on as the sun sets.
//!
//! Lamps stand where a road crosses a global grid, so neighbouring tiles agree on them whatever
//! their pieces of the road are, and each is kept only by the tile its place on the road lies in.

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
    tiles::{TileKey, inverse_mercator_v},
    vector::{Geometry, Point, VectorTile},
};

/// Lamps kept for one tile at most; past this the tile's remaining roads stay dark.
pub const MAX_TILE_LAMPS: usize = 16_384;

/// A road counts as built up where at least this many buildings stand within
/// `BUILT_UP_REACH_M` of it: a few houses each side along a suburban street; a farmstead's
/// house and sheds fall short. An estimate.
const BUILT_UP_REACH_M: f64 = 100.0;
const BUILT_UP_BUILDINGS: f64 = 6.0;

/// The light's spread, as a share of its peak intensity by the cosine `c` of its angle from
/// straight down: `LAMP_NADIR` straight down, rising to the peak by `LAMP_PEAK` from it, as a
/// street fixture throws its light along the road; falling to `LAMP_EDGE` at the horizontal; and
/// above it to `LAMP_EDGE * LAMP_UP` by 15 degrees up, the glare a refractor or drop lens sends
/// up: about 3% of the light goes up, between modern full cut-off fixtures' none and older ones'
/// several percent. The shares are estimates, the same in scenery.wgsl, which has them written
/// in.
pub const LAMP_NADIR: f64 = 0.35;
pub const LAMP_PEAK_DEG: f64 = 65.0;
pub const LAMP_FALL_DEG: f64 = 70.0;
pub const LAMP_EDGE: f64 = 0.1;
pub const LAMP_UP: f64 = 0.1;
pub const LAMP_UP_DEG: f64 = 15.0;
/// How much of the light on the ground it gives back, as a diffuse surface: asphalt about 0.08,
/// concrete about 0.25, grass and gardens between. An estimate.
pub const GROUND_REFLECTANCE: f64 = 0.12;
/// A pool of light reaches this many lamp heights from its foot, the last part fading out. At
/// five heights the ground gets about 1.4% of its illuminance under the lamp.
pub const POOL_REACH: f64 = 5.0;

/// High-pressure sodium's orange and an LED's warm white, as a fraction of the intensity per
/// channel; a street has one or the other. Both estimates, against the airport's incandescent
/// white of [1, 0.95, 0.82].
const SODIUM: [f32; 3] = [1.0, 0.6, 0.2];
const LED: [f32; 3] = [1.0, 0.93, 0.8];
const SODIUM_SHARE: f64 = 0.4;
/// Photocells switch on between these sun elevations, degrees, each its own: about 10 to 30 lux
/// of daylight left.
const SWITCH_DEG: (f64, f64) = (-4.5, -2.0);

/// One streetlamp as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct StreetLamp {
    /// The ground under the fixture, relative to the tile's centre, metres in ECEF axes.
    pub foot: [f32; 3],
    /// The fixture's height over it, metres.
    pub height: f32,
    /// Linear colour, a fraction of the intensity per channel.
    pub colour: [f32; 3],
    /// Peak intensity in frame units: candela over `NITS_PER_UNIT`.
    pub intensity: f32,
    /// The sine of the sun's elevation below which the lamp is lit.
    pub on_below: f32,
}

/// A road class's lighting: how far apart its lamps stand along it, how high, how much light
/// each gives off (lumens leaving the fixture), how far from the centreline, and whether they
/// alternate sides. Typical North American practice; estimates.
#[derive(Clone, Copy, Debug)]
struct Fixture {
    spacing_m: f64,
    height_m: f64,
    lumens: f64,
    setback_m: f64,
    staggered: bool,
}

fn fixture(class: &str) -> Option<Fixture> {
    let f = |spacing_m, height_m, lumens, setback_m, staggered| Fixture {
        spacing_m,
        height_m,
        lumens,
        setback_m,
        staggered,
    };
    Some(match class {
        "motorway" | "trunk" => f(70.0, 13.0, 25_000.0, 8.0, false),
        "primary" => f(45.0, 11.0, 20_000.0, 8.0, true),
        "secondary" => f(45.0, 10.0, 16_000.0, 7.0, true),
        "tertiary" => f(50.0, 9.0, 12_000.0, 6.0, false),
        "minor" => f(60.0, 8.0, 8_000.0, 5.0, false),
        _ => return None,
    })
}

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The lamp's intensity towards a direction whose angle from straight down has cosine `c`, as a
/// share of its peak. The shader's `lamp_spread` computes the same.
pub fn lamp_spread(c: f64) -> f64 {
    if c >= 0.0 {
        let rise = LAMP_NADIR + (1.0 - LAMP_NADIR) * smoothstep(1.0, LAMP_PEAK_DEG.to_radians().cos(), c);
        rise * (1.0 + (LAMP_EDGE - 1.0) * smoothstep(LAMP_FALL_DEG.to_radians().cos(), 0.0, c))
    } else {
        LAMP_EDGE * (1.0 + (LAMP_UP - 1.0) * smoothstep(0.0, -LAMP_UP_DEG.to_radians().sin(), c))
    }
}

/// The peak intensity, candela, of a fixture giving off `lumens` below the horizontal with
/// [`lamp_spread`]'s shape: the flux is `2π ∫ I(θ) sin θ dθ`, which is `2π ∫ I(c) dc` from 0 to
/// 1. The little it sends up is left out.
pub fn peak_candela(lumens: f64) -> f64 {
    const STEPS: u32 = 512;
    let integral: f64 = (0..STEPS).map(|i| lamp_spread((f64::from(i) + 0.5) / f64::from(STEPS))).sum::<f64>()
        / f64::from(STEPS);
    lumens / (std::f64::consts::TAU * integral)
}

/// A stable hash of a few numbers to 0 to 1.
fn hash(parts: &[u64]) -> f64 {
    let mut h = 0x9e37_79b9_7f4a_7c15_u64;
    for &p in parts {
        h ^= p.wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_add(h << 6).wrapping_add(h >> 2);
        h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;
    }
    (h >> 11) as f64 / (1_u64 << 53) as f64
}

/// The buildings' centres, tile units, bucketed for the built-up test.
struct Buildings {
    cell: f64,
    cells: usize,
    buckets: Vec<Vec<DVec2>>,
}

impl Buildings {
    fn new(tile: &VectorTile, extent: f64, cell: f64) -> Self {
        let cells = (extent / cell).ceil().max(1.0) as usize;
        let mut buckets = vec![Vec::new(); cells * cells];
        for feature in &tile.buildings {
            let Geometry::Polygons(polygons) = &feature.geometry else { continue };
            let scale = extent / f64::from(feature.extent.max(1));
            for polygon in polygons {
                let ring = &polygon.exterior;
                if ring.is_empty() {
                    continue;
                }
                let sum = ring.iter().fold(DVec2::ZERO, |s, p| s + DVec2::new(p.x.into(), p.y.into()));
                let centre = sum / ring.len() as f64 * scale;
                // Only those in the tile itself: the built-up test scales by the share of its
                // disc the tile covers.
                if (0.0..extent).contains(&centre.x) && (0.0..extent).contains(&centre.y) {
                    let (i, j) = ((centre.x / cell) as usize, (centre.y / cell) as usize);
                    buckets[j.min(cells - 1) * cells + i.min(cells - 1)].push(centre);
                }
            }
        }
        Self { cell, cells, buckets }
    }

    /// The buildings a disc of `radius` around `p` would hold, from those within the tile, scaled
    /// up by how little of the disc the tile covers.
    fn around(&self, p: DVec2, radius: f64, extent: f64) -> f64 {
        let lo = ((p - radius) / self.cell).floor().max(DVec2::ZERO);
        let hi = ((p + radius) / self.cell).floor().min(DVec2::splat(self.cells as f64 - 1.0));
        let mut count = 0.0;
        for j in lo.y as usize..=hi.y as usize {
            for i in lo.x as usize..=hi.x as usize {
                count += self.buckets[j * self.cells + i]
                    .iter()
                    .filter(|c| c.distance_squared(p) <= radius * radius)
                    .count() as f64;
            }
        }
        // The share of the disc inside the tile, on a 16 by 16 grid over it.
        const N: u32 = 16;
        let (mut inside, mut total) = (0_u32, 0_u32);
        for j in 0..N {
            for i in 0..N {
                let o = (DVec2::new(f64::from(i), f64::from(j)) + 0.5) / f64::from(N) * 2.0 - 1.0;
                if o.length_squared() <= 1.0 {
                    total += 1;
                    let q = p + o * radius;
                    if (0.0..extent).contains(&q.x) && (0.0..extent).contains(&q.y) {
                        inside += 1;
                    }
                }
            }
        }
        if inside == 0 { 0.0 } else { count * f64::from(total) / f64::from(inside) }
    }
}

/// What placing a tile's lamps found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LampStats {
    /// Lamps placed.
    pub lamps: usize,
    /// Places on lit roads left dark as too few buildings stand near.
    pub rural: usize,
    /// Lamps left out where the ground under them isn't loaded yet.
    pub missing_surface: usize,
    /// Whether [`MAX_TILE_LAMPS`] cut the tile's lamps short.
    pub limited: bool,
}

/// The streetlamps of `tile`, their feet relative to `centre`, standing on `surface`. Every
/// elevation tile they stand on goes into `targets`, so the tile is placed again when the ground
/// under it changes.
pub fn place_lamps(
    tile: &VectorTile,
    surface: &SurfaceSnapshot,
    centre: DVec3,
    targets: &mut BTreeSet<TileKey>,
) -> (Vec<StreetLamp>, LampStats) {
    let key = tile.key;
    let mut lamps = Vec::new();
    let mut stats = LampStats::default();
    if tile.transportation.is_empty() {
        return (lamps, stats);
    }
    let n = f64::from(1_u32 << key.z);
    // Ground metres per tile unit at the tile's own latitude, for set-backs and the built-up
    // reach; the grid's spacing uses a latitude shared by every tile in a band (below).
    let metres_per_tile = |lat: f64| std::f64::consts::TAU * WGS84_A * lat.cos() / n;
    let (lat, _) = geo(key, DVec2::splat(0.5), 1);
    let tile_m = metres_per_tile(lat);
    // The grid's spacing is set at the middle of the tile's zoom-8 row, so every tile in a band
    // some 100 km tall lays out the same grid; the scale changes by about 1% across one.
    let shift = key.z.saturating_sub(8);
    let rows = f64::from(1_u32 << (key.z - shift));
    let band_m = metres_per_tile(inverse_mercator_v((f64::from(key.y >> shift) + 0.5) / rows));
    const EXTENT: f64 = 4096.0;
    let buildings = Buildings::new(tile, EXTENT, 64.0);
    let reach = BUILT_UP_REACH_M / tile_m * EXTENT;
    let switch = |h: f64| (SWITCH_DEG.0 + (SWITCH_DEG.1 - SWITCH_DEG.0) * h).to_radians().sin() as f32;
    for feature in &tile.transportation {
        let a = &feature.attributes;
        let Some(class) = a.class.as_deref() else { continue };
        let Some(fixture) = fixture(class) else { continue };
        if a.brunnel.as_deref() == Some("tunnel") || feature.extent == 0 || feature.extent > 1 << 20 {
            continue;
        }
        let Geometry::Lines(lines) = &feature.geometry else { continue };
        let identity = feature.id.unwrap_or(u64::from(feature.ordinal) | 1 << 63);
        let colour = if hash(&[identity, 1]) < SODIUM_SHARE { SODIUM } else { LED };
        let intensity = (peak_candela(fixture.lumens) / f64::from(vfs_render::NITS_PER_UNIT)) as f32;
        let bridge = a.brunnel.as_deref() == Some("bridge");
        // A street's lamps stand on one side, the same along it; a main road's alternate.
        let side = if hash(&[identity, 2]) < 0.5 { -1.0 } else { 1.0 };
        let scale = EXTENT / f64::from(feature.extent);
        // Grid spacing, in tiles at the tile's zoom, and in this feature's units.
        let grid = fixture.spacing_m / band_m;
        let setback = fixture.setback_m / tile_m * EXTENT;
        for (part, line) in lines.iter().enumerate() {
            let points: Vec<DVec2> =
                line.iter().map(|p| DVec2::new(p.x.into(), p.y.into()) * scale).collect();
            // A bridge's deck runs between the ground at its ends, never under the ground below.
            let ends = bridge.then(|| {
                let at = |p: DVec2| {
                    let ll = geo(key, p, EXTENT as u32);
                    surface.sample(ll.0, ll.1)
                };
                let (first, last) = (at(points[0]), at(*points.last().unwrap()));
                let length: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
                (first, last, length)
            });
            let mut along = 0.0;
            for (index, w) in points.windows(2).enumerate() {
                let (p, q) = (w[0], w[1]);
                let d = q - p;
                let length = d.length();
                if length <= 0.0 {
                    continue;
                }
                // Global tile coordinates at this zoom; the road crosses grid lines of the axis it
                // runs more along, each at most once in [0, 1) of the segment.
                let origin = DVec2::new(f64::from(key.x), f64::from(key.y));
                let (gp, gq) = (origin + p / EXTENT, origin + q / EXTENT);
                let axis = if d.x.abs() >= d.y.abs() { 0 } else { 1 };
                let (u0, u1) = (gp[axis], gq[axis]);
                let first = (u0.min(u1) / grid).ceil() as i64;
                let last = (u0.max(u1) / grid).floor() as i64;
                let normal = DVec2::new(-d.y, d.x) / length;
                for k in first..=last {
                    let t = (k as f64 * grid - u0) / (u1 - u0);
                    if !(0.0..1.0).contains(&t) {
                        continue;
                    }
                    let on_road = p + d * t;
                    if !(0.0..EXTENT).contains(&on_road.x) || !(0.0..EXTENT).contains(&on_road.y) {
                        continue;
                    }
                    if buildings.around(on_road, reach, EXTENT) < BUILT_UP_BUILDINGS {
                        stats.rural += 1;
                        continue;
                    }
                    if lamps.len() >= MAX_TILE_LAMPS {
                        stats.limited = true;
                        return (lamps, stats);
                    }
                    let sided = if fixture.staggered { if k % 2 == 0 { 1.0 } else { -1.0 } } else { side };
                    let at = on_road + normal * setback * sided;
                    let rounded = Point { x: at.x.round() as i32, y: at.y.round() as i32 };
                    dependency_keys(key, rounded, EXTENT as u32, targets);
                    let (lat, lon) = geo(key, at, EXTENT as u32);
                    let sample = surface.sample(lat, lon);
                    let mut ground = sample.height_ellipsoid;
                    let mut missing = sample.quality == TerrainQuality::Stale;
                    if let Some((start, end, total)) = &ends {
                        missing |=
                            start.quality == TerrainQuality::Stale || end.quality == TerrainQuality::Stale;
                        let share = ((along + length * t) / total.max(1e-9)).clamp(0.0, 1.0);
                        let deck =
                            start.height_ellipsoid + (end.height_ellipsoid - start.height_ellipsoid) * share;
                        ground = ground.max(deck);
                    }
                    if missing {
                        stats.missing_surface += 1;
                        continue;
                    }
                    let foot = ecef(lat, lon, ground) - centre;
                    let place = [identity, part as u64, index as u64, k as u64];
                    lamps.push(StreetLamp {
                        foot: foot.as_vec3().to_array(),
                        height: fixture.height_m as f32,
                        colour,
                        intensity,
                        on_below: switch(hash(&place)),
                    });
                }
                along += length;
            }
        }
    }
    stats.lamps = lamps.len();
    (lamps, stats)
}
