//! Trees in the woods of a tile, from the vector tiles' landcover layer (class `wood`).
//!
//! A tree stands at each point of a jittered global grid that falls inside a wood, so
//! neighbouring tiles agree on them, kept clear of roads, buildings, water and aeroways, on the
//! ground. Each is one of two low-poly shapes, a two-tier conifer or a round-crowned broadleaf,
//! scaled by its height and crown and turned, drawn instanced (scenery.wgsl's `vs_tree`). The
//! share of conifers grows with height above sea level: the woods by the sea in New England are
//! mostly broadleaf, the Rockies' mostly pine, spruce and fir.

use crate::ExclusionPolygon;
use crate::mesh::{Dependencies, dependency_near, ecef, geo};
use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};
use std::collections::BTreeSet;
use vfs_core::{geodesy::WGS84_A, types::TerrainQuality};
use vfs_world::{
    SurfaceSnapshot,
    tiles::inverse_mercator_v,
    vector::{Geometry, Point, Polygon, VectorTile},
};

/// Trees kept for one tile at most; past this the tile's remaining woods are left bare.
pub const MAX_TILE_TREES: usize = 32_768;
/// The grid's spacing, metres: one tree to about 200 m², a forest at its sparsest, so the canopy
/// in the photograph still shows between them. An estimate.
const SPACING_M: f64 = 14.0;
/// Clearance beyond a road's half width, around a building and from an aeroway's line, metres.
const ROAD_MARGIN_M: f64 = 2.0;
const BUILDING_MARGIN_M: f64 = 4.0;
const AEROWAY_CLEARANCE_M: f64 = 60.0;
/// The share of conifers: this at sea level, all of them from `CONIFER_HEIGHTS_M`'s upper end,
/// rising smoothly between. Estimates.
const CONIFER_FLOOR: f64 = 0.3;
const CONIFER_HEIGHTS_M: (f64, f64) = (600.0, 1500.0);
/// Toward the tree line trees stand lower, to half their height. Metres above sea level.
const TIMBERLINE_M: (f64, f64) = (2700.0, 3300.0);
/// Within this many metres of water's edge, a wood is a riparian one, at most this share conifers:
/// cottonwoods, aspens, willows and alders line the banks even where conifers cover the slopes
/// above. Estimates. A tile knows only the water in its buffer, a few tens of metres past its
/// edge, so near a seam water further off on the next tile doesn't count.
const RIPARIAN_M: f64 = 100.0;
const RIPARIAN_CONIFER: f64 = 0.55;

/// Default day of the year (0-based, January 1 = 0): July 15. Used by default in GPU tests and
/// captures unless overridden, so their frames stay deterministic regardless of the calendar day
/// they run on. Note that broadleaves on high mountain slopes may still be finishing spring
/// leaf-out on July 15.
pub const SUMMER_DAY_OF_YEAR: f32 = 195.0;
/// Linear albedo of a bare broadleaf twig crown: darker and much greyer than summer green.
pub const BARE_TWIG: [f32; 3] = [0.064, 0.056, 0.048];
/// Share of crown fragments kept when a broadleaf tree is completely bare (thinned via 3D
/// tree-local cell discard in both G-buffer and shadow passes; trunks stay solid).
pub const BARE_DENSITY: f32 = 0.45;

/// Hopkins' bioclimatic law reference latitude (42°N, sea level, matching New England lowlands)
/// and shift rates. Spring budburst is thermally driven (+4 d/° lat, +2 d/100 m elevation, placing
/// KJAC's 1 966 m valley aspens at late-May leaf-out); autumn senescence is co-driven by
/// photoperiod (-4 d/° lat, -1 d/100 m elevation, placing KJAC's valley aspens at late-September
/// peak gold and upper slopes ~1 week earlier, while KBOS sea-level maples peak mid-October and
/// oaks late October, all bare by late November). Beyond ±12° from 42° the latitude offset clamps
/// so sub-arctic woods do not invert their growing season.
const REF_LAT_DEG: f32 = 42.0;
const TROPIC_LOW_DEG: f32 = 20.0;
const TROPIC_HIGH_DEG: f32 = 32.0;
const LAT_CLAMP_DEG: f32 = 12.0;
const SPRING_DAYS_PER_DEG: f32 = 4.0;
const AUTUMN_DAYS_PER_DEG: f32 = 4.0;
const SPRING_DAYS_PER_100M: f32 = 2.0;
const AUTUMN_DAYS_PER_100M: f32 = 1.0;
/// Full width of per-tree phenology timing spread (±5 days), so a wood turns as a mosaic.
const TREE_TIMING_JITTER_DAYS: f32 = 10.0;

/// A species, standing for trees that look alike from the air: its crown's radius as a share of
/// its height, its summer foliage green, its autumn colour range (`autumn_a`..`autumn_b`, blended
/// per tree), and its sea-level 42°N phenology milestones `[leaf_out, full_green, autumn_start,
/// bare]` as 0-based days of the year (Jan 1 = 0). The first [`CONIFERS`] are conifers, which stay
/// green and dense all year. Estimates.
pub struct Species {
    pub name: &'static str,
    pub spread: f64,
    pub green: [f32; 3],
    pub autumn_a: [f32; 3],
    pub autumn_b: [f32; 3],
    pub phenology: [f32; 4],
}
pub const SPECIES: [Species; 9] = [
    Species {
        name: "spruce and fir",
        spread: 0.17,
        green: [0.035, 0.068, 0.045],
        autumn_a: [0.035, 0.068, 0.045],
        autumn_b: [0.035, 0.068, 0.045],
        phenology: [0.0; 4],
    },
    Species {
        name: "pine",
        spread: 0.24,
        green: [0.052, 0.078, 0.035],
        autumn_a: [0.052, 0.078, 0.035],
        autumn_b: [0.052, 0.078, 0.035],
        phenology: [0.0; 4],
    },
    Species {
        name: "eastern white pine",
        spread: 0.30,
        green: [0.045, 0.080, 0.050],
        autumn_a: [0.045, 0.080, 0.050],
        autumn_b: [0.045, 0.080, 0.050],
        phenology: [0.0; 4],
    },
    Species {
        name: "Douglas fir and hemlock",
        spread: 0.21,
        green: [0.042, 0.072, 0.038],
        autumn_a: [0.042, 0.072, 0.038],
        autumn_b: [0.042, 0.072, 0.038],
        phenology: [0.0; 4],
    },
    Species {
        name: "aspen",
        spread: 0.22,
        green: [0.088, 0.128, 0.05],
        autumn_a: [0.23, 0.17, 0.025],
        autumn_b: [0.21, 0.125, 0.020],
        phenology: [105.0, 125.0, 277.0, 309.0],
    },
    Species {
        name: "birch",
        spread: 0.28,
        green: [0.082, 0.118, 0.048],
        autumn_a: [0.22, 0.165, 0.030],
        autumn_b: [0.24, 0.155, 0.024],
        phenology: [108.0, 128.0, 271.0, 303.0],
    },
    Species {
        name: "cottonwood and willow",
        spread: 0.38,
        green: [0.072, 0.11, 0.05],
        autumn_a: [0.22, 0.185, 0.035],
        autumn_b: [0.21, 0.150, 0.028],
        phenology: [105.0, 125.0, 281.0, 313.0],
    },
    Species {
        name: "maple",
        spread: 0.34,
        green: [0.07, 0.106, 0.042],
        autumn_a: [0.195, 0.042, 0.020],
        autumn_b: [0.235, 0.095, 0.022],
        phenology: [110.0, 130.0, 273.0, 307.0],
    },
    Species {
        name: "oak",
        spread: 0.40,
        green: [0.058, 0.090, 0.036],
        autumn_a: [0.135, 0.062, 0.026],
        autumn_b: [0.100, 0.052, 0.025],
        phenology: [120.0, 140.0, 288.0, 324.0],
    },
];
/// How many of [`SPECIES`] lead the list as conifers.
pub const CONIFERS: u32 = 4;

fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Evaluates a tree crown's seasonal linear albedo and density (`BARE_DENSITY..=1.0`) for
/// `species` on `day_of_year` (0-based, Jan 1 = 0) at `lat_deg` (-90..90) and `elevation_m` MSL,
/// with per-tree `variation` and `hue` in 0..1. Mirrors `tree_foliage` in `scenery.wgsl` exactly.
pub fn seasonal_foliage(
    species: u32,
    day_of_year: f32,
    lat_deg: f32,
    elevation_m: f32,
    variation: f32,
    hue: f32,
) -> ([f32; 3], f32) {
    let idx = (species as usize).min(SPECIES.len() - 1);
    let sp = &SPECIES[idx];
    if species < CONIFERS {
        return (sp.green, 1.0);
    }
    let abs_lat = lat_deg.abs();
    let swing = smoothstep_f32(TROPIC_LOW_DEG, TROPIC_HIGH_DEG, abs_lat);
    if swing <= 0.0 {
        return (sp.green, 1.0);
    }
    let mut doy = if lat_deg < 0.0 { day_of_year + 182.5 } else { day_of_year }.rem_euclid(365.0);
    let d_lat = (abs_lat - REF_LAT_DEG).clamp(-LAT_CLAMP_DEG, LAT_CLAMP_DEG);
    let elev_hm = elevation_m.max(0.0) / 100.0;
    let jitter = (variation - 0.5) * TREE_TIMING_JITTER_DAYS;
    let spring_shift = SPRING_DAYS_PER_DEG * d_lat + SPRING_DAYS_PER_100M * elev_hm + jitter;
    let autumn_shift = -AUTUMN_DAYS_PER_DEG * d_lat - AUTUMN_DAYS_PER_100M * elev_hm + jitter;
    let leaf_span = sp.phenology[1] - sp.phenology[0];
    let autumn_span = sp.phenology[3] - sp.phenology[2];
    let mut t_green = sp.phenology[1] + spring_shift;
    let mut t_autumn = sp.phenology[2] + autumn_shift;
    if t_green > t_autumn - 10.0 {
        let mid = 0.5 * (t_green + t_autumn);
        t_green = mid - 5.0;
        t_autumn = mid + 5.0;
    }
    let t_leaf = t_green - leaf_span;
    let t_bare = t_autumn + autumn_span;
    let t_peak = t_autumn + 0.45 * autumn_span;
    if doy < t_leaf {
        doy += 365.0;
    }
    let spring_t = smoothstep_f32(t_leaf, t_green, doy);
    let turn = smoothstep_f32(t_autumn, t_peak, doy);
    let drop = smoothstep_f32(t_peak, t_bare, doy);
    let spring_green = [sp.green[0] * 1.15, sp.green[1] * 1.12, sp.green[2] * 0.85];
    let leaf_green = mix3(spring_green, sp.green, spring_t);
    let autumn_col = mix3(sp.autumn_a, sp.autumn_b, hue.clamp(0.0, 1.0));
    let foliage_col = mix3(leaf_green, autumn_col, turn);
    let foliage = spring_t * (1.0 - drop);
    let seasonal_albedo = mix3(BARE_TWIG, foliage_col, foliage);
    let seasonal_density = BARE_DENSITY + (1.0 - BARE_DENSITY) * foliage;
    (mix3(sp.green, seasonal_albedo, swing), 1.0 + (seasonal_density - 1.0) * swing)
}

/// Whether any broadleaf tree at `lat_deg` with elevation in `min_msl..=max_msl` can have crown
/// density under 1 on `day_of_year` (across all broadleaf species and per-tree timing jitters).
/// Used by the shadow pass to keep its fast depth-only pipeline whenever no broadleaf on a tile
/// thins. Because `t_green` and `t_peak` are monotone in elevation and timing jitter, checking
/// the four `(elevation, variation)` corners bounds the entire range conservatively.
pub fn broadleaves_can_thin(day_of_year: f32, lat_deg: f32, min_msl: f32, max_msl: f32) -> bool {
    if smoothstep_f32(TROPIC_LOW_DEG, TROPIC_HIGH_DEG, lat_deg.abs()) <= 0.0 {
        return false;
    }
    let (lo, hi) = (min_msl.min(max_msl), min_msl.max(max_msl));
    for sp in CONIFERS..SPECIES.len() as u32 {
        for elev in [lo, hi] {
            for var in [0.0, 1.0] {
                if seasonal_foliage(sp, day_of_year, lat_deg, elev, var, 0.5).1 < 1.0 {
                    return true;
                }
            }
        }
    }
    false
}

/// The one of `weights`' species, each with its weight, that `pick` (0 to 1) falls on along their
/// sum; never one of no weight.
fn weighted(weights: &[(u32, f64)], pick: f64) -> u32 {
    let mut at = pick * weights.iter().map(|w| w.1.max(0.0)).sum::<f64>();
    for &(kind, weight) in weights {
        if at < weight.max(0.0) {
            return kind;
        }
        at -= weight.max(0.0);
    }
    // Only when rounding leaves the pick at the sum: the last species with any weight.
    weights.iter().rev().find(|w| w.1 > 0.0).or(weights.last()).map_or(0, |w| w.0)
}

/// The species of a tree, a conifer or not as `conifer`, at `msl` metres above sea level, in a
/// riparian wood or not, by `pick`, 0 to 1. Among conifers spruce and fir take over towards the
/// tree line, western pines and Douglas fir lower down, and in the lowlands eastern white pine and
/// hemlock lead; by water broadleaves are mostly cottonwoods and willows, with aspens in the
/// mountains and birches below; elsewhere aspens take over in the mountains, and lower down maples,
/// oaks and birches share the woods. Shares are estimates.
pub(crate) fn species(conifer: bool, msl: f64, riparian: bool, pick: f64) -> u32 {
    let mountain = smoothstep(1000.0, 1800.0, msl);
    if conifer {
        let high = smoothstep(1800.0, 2800.0, msl);
        let low = 1.0 - smoothstep(300.0, 900.0, msl);
        weighted(
            &[
                (0, 0.35 + 0.4 * high - 0.2 * low),
                (1, (0.4 - 0.15 * high) * (1.0 - 0.5 * low)),
                (2, 0.35 * low),
                (3, 0.25 * (1.0 - high)),
            ],
            pick,
        )
    } else if riparian {
        weighted(&[(6, 0.6), (4, 0.4 * mountain), (5, 0.4 * (1.0 - mountain))], pick)
    } else {
        weighted(
            &[
                (4, 0.8 * mountain),
                (5, 0.3 * (1.0 - mountain)),
                (7, 0.4 - 0.3 * mountain),
                (8, 0.3 - 0.2 * mountain),
            ],
            pick,
        )
    }
}

/// The species' foliage colours, phenology dates and seasonal constants as WGSL, for the shader.
pub fn tree_constants() -> String {
    let vec3 = |c: [f32; 3]| format!("vec3f({:?}, {:?}, {:?})", c[0], c[1], c[2]);
    let vec4 = |p: [f32; 4]| format!("vec4f({:?}, {:?}, {:?}, {:?})", p[0], p[1], p[2], p[3]);
    let greens: Vec<String> = SPECIES.iter().map(|s| vec3(s.green)).collect();
    let autumn_a: Vec<String> = SPECIES.iter().map(|s| vec3(s.autumn_a)).collect();
    let autumn_b: Vec<String> = SPECIES.iter().map(|s| vec3(s.autumn_b)).collect();
    let phenology: Vec<String> = SPECIES.iter().map(|s| vec4(s.phenology)).collect();
    format!(
        "const TREE_SPECIES: u32 = {}u;\n\
         const TREE_CONIFERS: u32 = {}u;\n\
         const TREE_GREENS = array<vec3f, {}>({});\n\
         const TREE_AUTUMN_A = array<vec3f, {}>({});\n\
         const TREE_AUTUMN_B = array<vec3f, {}>({});\n\
         const TREE_PHENOLOGY = array<vec4f, {}>({});\n\
         const TREE_BARE_TWIG: vec3f = {};\n\
         const TREE_BARE_DENSITY: f32 = {:?};\n\
         const TREE_REF_LAT_DEG: f32 = {:?};\n\
         const TREE_TROPIC_LOW_DEG: f32 = {:?};\n\
         const TREE_TROPIC_HIGH_DEG: f32 = {:?};\n\
         const TREE_LAT_CLAMP_DEG: f32 = {:?};\n\
         const TREE_SPRING_DAYS_PER_DEG: f32 = {:?};\n\
         const TREE_AUTUMN_DAYS_PER_DEG: f32 = {:?};\n\
         const TREE_SPRING_DAYS_PER_100M: f32 = {:?};\n\
         const TREE_AUTUMN_DAYS_PER_100M: f32 = {:?};\n\
         const TREE_TIMING_JITTER_DAYS: f32 = {:?};\n",
        SPECIES.len(),
        CONIFERS,
        SPECIES.len(),
        greens.join(", "),
        SPECIES.len(),
        autumn_a.join(", "),
        SPECIES.len(),
        autumn_b.join(", "),
        SPECIES.len(),
        phenology.join(", "),
        vec3(BARE_TWIG),
        BARE_DENSITY,
        REF_LAT_DEG,
        TROPIC_LOW_DEG,
        TROPIC_HIGH_DEG,
        LAT_CLAMP_DEG,
        SPRING_DAYS_PER_DEG,
        AUTUMN_DAYS_PER_DEG,
        SPRING_DAYS_PER_100M,
        AUTUMN_DAYS_PER_100M,
        TREE_TIMING_JITTER_DAYS,
    )
}

/// One tree as the shader reads it, an instance: its foot relative to the tile's centre.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Tree {
    pub foot: [f32; 3],
    /// Metres from the ground to its top.
    pub height: f32,
    /// Its crown's radius, metres.
    pub radius: f32,
    /// Its foliage's brightness, about 1.
    pub tint: f32,
    /// Its species, an index into [`SPECIES`].
    pub species: u32,
    /// Its turn about its trunk, radians, so the shapes don't all line up.
    pub turn: f32,
}

impl Tree {
    /// Whether it is a conifer, drawn as one.
    pub fn conifer(&self) -> bool {
        self.species < CONIFERS
    }
}

/// What placing a tile's trees found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeStats {
    /// Trees placed, and of them conifers.
    pub trees: usize,
    pub conifers: usize,
    /// Grid points in a wood left bare for a road, building, water or aeroway on them.
    pub cleared: usize,
    /// Trees left out where the ground under them isn't loaded yet.
    pub missing_surface: usize,
    /// Of the trees, those within `RIPARIAN_M` of water's edge.
    pub riparian: usize,
    /// Whether [`MAX_TILE_TREES`] cut the tile's trees short.
    pub limited: bool,
}

/// A stable hash of a few numbers to 0 to 1.
fn hash(parts: &[u64]) -> f64 {
    let mut h = 0x2545_f491_4f6c_dd1d_u64;
    for &p in parts {
        h ^= p.wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_add(h << 6).wrapping_add(h >> 2);
        h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;
    }
    (h >> 11) as f64 / (1_u64 << 53) as f64
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Whether `p` lies inside `rings` (an exterior and its holes), even-odd.
fn inside(p: DVec2, rings: &[Vec<DVec2>]) -> bool {
    let mut odd = false;
    for ring in rings {
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                odd = !odd;
            }
        }
    }
    odd
}

/// The squared distance from `p` to the segment `a`-`b`.
fn segment_distance_squared(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t =
        if d.length_squared() > 0.0 { ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    (a + d * t).distance_squared(p)
}

/// A road's half width by its class, metres; none for a road that isn't on the ground's surface.
fn half_width(class: &str) -> f64 {
    match class {
        "motorway" | "trunk" => 12.0,
        "primary" => 9.0,
        "secondary" => 8.0,
        "tertiary" => 7.0,
        "minor" | "raceway" => 5.0,
        "service" | "rail" | "transit" => 4.0,
        "track" | "busway" => 3.0,
        _ => 2.0,
    }
}

/// What trees keep clear of, tile units, bucketed by cell.
struct Blockers {
    cell: f64,
    cells: usize,
    /// Lines with the distance kept from them.
    lines: Vec<Vec<(DVec2, DVec2, f64)>>,
    /// Areas: rings, with their bounds.
    areas: Vec<(DVec2, DVec2, Vec<Vec<DVec2>>)>,
    /// Water's edges, within `RIPARIAN_M` of which a wood is riparian.
    banks: Vec<Vec<(DVec2, DVec2, f64)>>,
}

impl Blockers {
    fn new(tile: &VectorTile, extent: f64, tile_m: f64) -> Self {
        let cell = 128.0;
        let cells = (extent / cell).ceil() as usize;
        let mut blockers = Self {
            cell,
            cells,
            lines: vec![Vec::new(); cells * cells],
            areas: Vec::new(),
            banks: vec![Vec::new(); cells * cells],
        };
        let metres = |m: f64| m / tile_m * extent;
        for f in &tile.transportation {
            if f.attributes.brunnel.as_deref() == Some("tunnel") {
                continue;
            }
            let Geometry::Lines(lines) = &f.geometry else { continue };
            let clear = metres(half_width(f.attributes.class.as_deref().unwrap_or("")) + ROAD_MARGIN_M);
            blockers.add_lines(lines, extent / f64::from(f.extent.max(1)), clear);
        }
        for f in &tile.aeroways {
            let scale = extent / f64::from(f.extent.max(1));
            match &f.geometry {
                Geometry::Lines(lines) => blockers.add_lines(lines, scale, metres(AEROWAY_CLEARANCE_M)),
                Geometry::Polygons(polygons) => blockers.add_areas(polygons, scale, 0.0),
                Geometry::Points(_) => (),
            }
        }
        for f in &tile.buildings {
            let Geometry::Polygons(polygons) = &f.geometry else { continue };
            blockers.add_areas(polygons, extent / f64::from(f.extent.max(1)), metres(BUILDING_MARGIN_M));
        }
        for f in &tile.water {
            let Geometry::Polygons(polygons) = &f.geometry else { continue };
            let scale = extent / f64::from(f.extent.max(1));
            blockers.add_areas(polygons, scale, 0.0);
            for polygon in polygons {
                for ring in std::iter::once(&polygon.exterior).chain(&polygon.holes) {
                    for (k, &a) in ring.iter().enumerate() {
                        let b = ring[(k + 1) % ring.len()];
                        blockers.bucket((point(a) * scale, point(b) * scale, metres(RIPARIAN_M)), true);
                    }
                }
            }
        }
        blockers
    }

    fn add_lines(&mut self, lines: &[Vec<Point>], scale: f64, clear: f64) {
        for line in lines {
            for w in line.windows(2) {
                self.bucket((point(w[0]) * scale, point(w[1]) * scale, clear), false);
            }
        }
    }

    /// Puts the segment `a`-`b` into every cell within `reach` of it, of the banks or the lines.
    fn bucket(&mut self, (a, b, reach): (DVec2, DVec2, f64), bank: bool) {
        let lo = (a.min(b) - reach) / self.cell;
        let hi = (a.max(b) + reach) / self.cell;
        let top = self.cells as f64 - 1.0;
        let cells = if bank { &mut self.banks } else { &mut self.lines };
        for j in lo.y.clamp(0.0, top) as usize..=hi.y.clamp(0.0, top) as usize {
            for i in lo.x.clamp(0.0, top) as usize..=hi.x.clamp(0.0, top) as usize {
                cells[j * self.cells + i].push((a, b, reach));
            }
        }
    }

    /// Areas grow by `margin` only in their bounds: a building's surrounds are kept clear as a
    /// box, enough for the few metres it is.
    fn add_areas(&mut self, polygons: &[Polygon], scale: f64, margin: f64) {
        for polygon in polygons {
            let rings: Vec<Vec<DVec2>> = std::iter::once(&polygon.exterior)
                .chain(&polygon.holes)
                .map(|ring| ring.iter().map(|&p| point(p) * scale).collect())
                .collect();
            let (lo, hi) = rings[0]
                .iter()
                .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), &p| (lo.min(p), hi.max(p)));
            if lo.x.is_finite() {
                let rings = if margin > 0.0 {
                    let (lo, hi) = (lo - margin, hi + margin);
                    vec![vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)]]
                } else {
                    rings
                };
                self.areas.push((lo - margin, hi + margin, rings));
            }
        }
    }

    /// The cell of the tile `p` lies in, for `lines` and `banks`.
    fn cell(&self, p: DVec2) -> usize {
        let top = self.cells - 1;
        let (i, j) = (((p.x / self.cell) as usize).min(top), ((p.y / self.cell) as usize).min(top));
        j * self.cells + i
    }

    fn blocks(&self, p: DVec2) -> bool {
        if self.lines[self.cell(p)]
            .iter()
            .any(|&(a, b, clear)| segment_distance_squared(p, a, b) < clear * clear)
        {
            return true;
        }
        self.areas.iter().any(|(lo, hi, rings)| p.cmpge(*lo).all() && p.cmple(*hi).all() && inside(p, rings))
    }

    /// Whether `p` lies within `RIPARIAN_M` of water's edge.
    fn riparian(&self, p: DVec2) -> bool {
        self.banks[self.cell(p)]
            .iter()
            .any(|&(a, b, reach)| segment_distance_squared(p, a, b) < reach * reach)
    }
}

fn point(p: Point) -> DVec2 {
    DVec2::new(p.x.into(), p.y.into())
}

/// The trees of `tile`'s woods, their feet relative to `centre`, standing on `surface`, conifers
/// first, none inside the `exclusions` (an airport kit's structures, which replace OSM's). Every
/// elevation tile they stand on goes into `targets`, so the tile is placed again when the ground
/// under it changes.
pub(crate) fn place_trees(
    tile: &VectorTile,
    surface: &SurfaceSnapshot,
    centre: DVec3,
    exclusions: &[ExclusionPolygon],
    targets: &mut Dependencies,
) -> (Vec<Tree>, TreeStats) {
    let key = tile.key;
    let mut stats = TreeStats::default();
    let woods: Vec<_> = tile
        .landcover
        .iter()
        .filter(|f| f.attributes.class.as_deref() == Some("wood") && f.extent > 0 && f.extent <= 1 << 20)
        .collect();
    if woods.is_empty() {
        return (Vec::new(), stats);
    }
    const EXTENT: f64 = 4096.0;
    let n = f64::from(1_u32 << key.z);
    let metres_per_tile = |lat: f64| std::f64::consts::TAU * WGS84_A * lat.cos() / n;
    let tile_m = metres_per_tile(geo(key, DVec2::splat(0.5), 1).0);
    // As the streetlamps': the grid's spacing is set at the middle of the tile's zoom-8 row.
    let shift = key.z.saturating_sub(8);
    let rows = f64::from(1_u32 << (key.z - shift));
    let band_m = metres_per_tile(inverse_mercator_v((f64::from(key.y >> shift) + 0.5) / rows));
    let grid = SPACING_M / band_m;
    let origin = DVec2::new(f64::from(key.x), f64::from(key.y));
    let blockers = Blockers::new(tile, EXTENT, tile_m);
    // The masks that can reach the tile: trees stand only within it. The last column's east edge
    // wraps to -180 degrees; there, any longitude.
    let (north_west, south_east) = (geo(key, DVec2::ZERO, 1), geo(key, DVec2::ONE, 1));
    let (west, east) = if south_east.1 > north_west.1 {
        (north_west.1, south_east.1)
    } else {
        (-std::f64::consts::PI, std::f64::consts::PI)
    };
    let masks: Vec<&ExclusionPolygon> =
        exclusions.iter().filter(|m| m.may_overlap_bounds(south_east.0, north_west.0, west, east)).collect();
    let (mut conifers, mut broadleaves) = (Vec::new(), Vec::new());
    let mut seen = BTreeSet::new();
    'woods: for wood in woods {
        let Geometry::Polygons(polygons) = &wood.geometry else { continue };
        let scale = EXTENT / f64::from(wood.extent);
        for polygon in polygons {
            let rings: Vec<Vec<DVec2>> = std::iter::once(&polygon.exterior)
                .chain(&polygon.holes)
                .map(|ring| ring.iter().map(|&p| point(p) * scale).collect())
                .collect();
            let (lo, hi) = rings[0]
                .iter()
                .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), &p| (lo.min(p), hi.max(p)));
            if !lo.x.is_finite() {
                continue;
            }
            // The grid's cells over the polygon's bounds within the tile, in global coordinates.
            let (lo, hi) = (lo.max(DVec2::ZERO), hi.min(DVec2::splat(EXTENT)));
            let first = ((origin + lo / EXTENT) / grid).floor();
            let last = ((origin + hi / EXTENT) / grid).floor();
            for j in first.y as i64..=last.y as i64 {
                for i in first.x as i64..=last.x as i64 {
                    let cell = [i as u64, j as u64];
                    let jitter = DVec2::new(hash(&[cell[0], cell[1], 1]), hash(&[cell[0], cell[1], 2]));
                    let global = (DVec2::new(i as f64, j as f64) + 0.15 + jitter * 0.7) * grid;
                    let p = (global - origin) * EXTENT;
                    if !(0.0..EXTENT).contains(&p.x) || !(0.0..EXTENT).contains(&p.y) || !inside(p, &rings) {
                        continue;
                    }
                    if !seen.insert((i, j)) {
                        continue;
                    }
                    if blockers.blocks(p) {
                        stats.cleared += 1;
                        continue;
                    }
                    if conifers.len() + broadleaves.len() >= MAX_TILE_TREES {
                        stats.limited = true;
                        break 'woods;
                    }
                    let (lat, lon) = geo(key, p, EXTENT as u32);
                    if masks.iter().any(|m| m.contains(lat, lon)) {
                        stats.cleared += 1;
                        continue;
                    }
                    dependency_near(key, p, EXTENT as u32, targets);
                    let sample = surface.sample_height(lat, lon);
                    if sample.quality == TerrainQuality::Stale {
                        stats.missing_surface += 1;
                        continue;
                    }
                    let msl = sample.height_msl;
                    let mut share = CONIFER_FLOOR
                        + (1.0 - CONIFER_FLOOR) * smoothstep(CONIFER_HEIGHTS_M.0, CONIFER_HEIGHTS_M.1, msl);
                    let riparian = blockers.riparian(p);
                    if riparian {
                        share = share.min(RIPARIAN_CONIFER);
                        stats.riparian += 1;
                    }
                    let conifer = hash(&[cell[0], cell[1], 3]) < share;
                    let size = hash(&[cell[0], cell[1], 4]);
                    let stature = 1.0 - 0.5 * smoothstep(TIMBERLINE_M.0, TIMBERLINE_M.1, msl);
                    let kind = species(conifer, msl, riparian, hash(&[cell[0], cell[1], 8]));
                    // Conifers 14 to 26 m; broadleaves 10 to 20 m. Estimates.
                    let height = if conifer { 14.0 + 12.0 * size } else { 10.0 + 10.0 * size };
                    let spread = SPECIES[kind as usize].spread;
                    let height = height * stature;
                    let tree = Tree {
                        foot: (ecef(lat, lon, sample.height_ellipsoid) - centre).as_vec3().to_array(),
                        height: height as f32,
                        radius: (height * spread * (0.85 + 0.3 * hash(&[cell[0], cell[1], 5]))) as f32,
                        tint: (0.8 + 0.4 * hash(&[cell[0], cell[1], 6])) as f32,
                        species: kind,
                        turn: (std::f64::consts::TAU * hash(&[cell[0], cell[1], 7])) as f32,
                    };
                    if conifer { conifers.push(tree) } else { broadleaves.push(tree) }
                }
            }
        }
    }
    stats.conifers = conifers.len();
    conifers.extend(broadleaves);
    stats.trees = conifers.len();
    (conifers, stats)
}

/// A vertex of the two tree shapes, each a unit tree: 1 high, its crown 1 in radius.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct TreeVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// 0 for the trunk, 1 for the crown.
    pub crown: f32,
}

/// The tree shapes, indexed: their vertices, shared where a corner is the same, and their
/// triangles' indices one shape after another, with where each shape's lie: a conifer and a
/// broadleaf, and simpler ones for far off.
pub struct TreeShapes {
    pub vertices: Vec<TreeVertex>,
    pub indices: Vec<u16>,
    pub conifer: std::ops::Range<u32>,
    pub broadleaf: std::ops::Range<u32>,
    pub far_conifer: std::ops::Range<u32>,
    pub far_broadleaf: std::ops::Range<u32>,
}

/// The shapes. Near, a conifer is a short trunk under two stacked seven-sided cones (38
/// triangles), a broadleaf a taller trunk under an eight-sided ellipsoid crown (58). Far, a
/// conifer is one six-sided cone (6) and a broadleaf a four-sided crown (8), with no trunks.
/// Corners alike in position, normal and part are one vertex, so each is shaded once a tree.
pub fn tree_shapes() -> TreeShapes {
    let mut shapes = TreeShapes {
        vertices: Vec::new(),
        indices: Vec::new(),
        conifer: 0..0,
        broadleaf: 0..0,
        far_conifer: 0..0,
        far_broadleaf: 0..0,
    };
    let mut seen = std::collections::HashMap::new();
    let mut shape = |shapes: &mut TreeShapes, build: &dyn Fn(&mut Vec<TreeVertex>)| {
        let mut triangles = Vec::new();
        build(&mut triangles);
        let start = shapes.indices.len() as u32;
        for vertex in triangles {
            let key: [u32; 7] = bytemuck::cast(vertex);
            let index = *seen.entry(key).or_insert_with(|| {
                shapes.vertices.push(vertex);
                (shapes.vertices.len() - 1) as u16
            });
            shapes.indices.push(index);
        }
        start..shapes.indices.len() as u32
    };
    shapes.conifer = shape(&mut shapes, &|v| {
        trunk(v, 0.07, 0.2);
        cone(v, 1.0, 0.15, 0.72, 7, true);
        cone(v, 0.68, 0.45, 1.0, 7, true);
    });
    shapes.broadleaf = shape(&mut shapes, &|v| {
        trunk(v, 0.06, 0.45);
        crown(v, 0.62, 0.38, 4, 8);
    });
    shapes.far_conifer = shape(&mut shapes, &|v| cone(v, 0.85, 0.1, 1.0, 6, false));
    shapes.far_broadleaf = shape(&mut shapes, &|v| crown(v, 0.62, 0.38, 2, 4));
    shapes
}

fn push(v: &mut Vec<TreeVertex>, p: DVec3, n: DVec3, crown: f32) {
    v.push(TreeVertex {
        position: p.as_vec3().to_array(),
        normal: n.normalize().as_vec3().to_array(),
        crown,
    });
}

/// The `k`th of `sides` directions round the trunk.
fn around(k: usize, sides: usize) -> DVec2 {
    let a = std::f64::consts::TAU * (k % sides) as f64 / sides as f64;
    DVec2::new(a.cos(), a.sin())
}

/// A five-sided prism trunk of `radius` from the ground to `top`.
fn trunk(v: &mut Vec<TreeVertex>, radius: f64, top: f64) {
    for k in 0..5 {
        let (a, b) = (around(k, 5), around(k + 1, 5));
        let (na, nb) = (a.extend(0.0), b.extend(0.0));
        let (a0, b0) = ((a * radius).extend(0.0), (b * radius).extend(0.0));
        let (a1, b1) = ((a * radius).extend(top), (b * radius).extend(top));
        for (p, n) in [(a0, na), (b0, nb), (b1, nb), (a0, na), (b1, nb), (a1, na)] {
            push(v, p, n, 0.0);
        }
    }
}

/// A cone of `sides` and `radius` at `base` to its apex at `apex`, its underside closed if
/// `closed`.
fn cone(v: &mut Vec<TreeVertex>, radius: f64, base: f64, apex: f64, sides: usize, closed: bool) {
    let slope = radius / (apex - base);
    let normal = |d: DVec2| DVec3::new(d.x, d.y, slope);
    for k in 0..sides {
        let (a, b) = (around(k, sides), around(k + 1, sides));
        let mid = around(2 * k + 1, 2 * sides);
        push(v, (a * radius).extend(base), normal(a), 1.0);
        push(v, (b * radius).extend(base), normal(b), 1.0);
        push(v, DVec3::new(0.0, 0.0, apex), normal(mid), 1.0);
        if closed {
            push(v, (b * radius).extend(base), DVec3::NEG_Z, 1.0);
            push(v, (a * radius).extend(base), DVec3::NEG_Z, 1.0);
            push(v, DVec3::new(0.0, 0.0, base), DVec3::NEG_Z, 1.0);
        }
    }
}

/// An ellipsoid crown round the point `middle` up, 1 across and `half` up and down from it, in
/// `rings` rings of `sides`.
fn crown(v: &mut Vec<TreeVertex>, middle: f64, half: f64, rings: usize, sides: usize) {
    let at = |ring: usize, k: usize| {
        let unit = if ring == 0 {
            DVec3::Z
        } else if ring == rings {
            DVec3::NEG_Z
        } else {
            let polar = std::f64::consts::PI * ring as f64 / rings as f64;
            let a = around(k, sides);
            DVec3::new(a.x * polar.sin(), a.y * polar.sin(), polar.cos())
        };
        (DVec3::new(unit.x, unit.y, middle + half * unit.z), DVec3::new(unit.x, unit.y, unit.z / half))
    };
    for ring in 0..rings {
        for k in 0..sides {
            let (p00, n00) = at(ring, k);
            let (p01, n01) = at(ring, k + 1);
            let (p10, n10) = at(ring + 1, k);
            let (p11, n11) = at(ring + 1, k + 1);
            // Counter-clockwise seen from outside. At ring == 0, p00 == p01 is the north pole;
            // at ring == rings - 1, p10 == p11 is the south pole.
            if ring < rings - 1 {
                for (p, n) in [(p00, n00), (p10, n10), (p11, n11)] {
                    push(v, p, n, 1.0);
                }
            }
            if ring > 0 {
                for (p, n) in [(p00, n00), (p11, n11), (p01, n01)] {
                    push(v, p, n, 1.0);
                }
            }
        }
    }
}
