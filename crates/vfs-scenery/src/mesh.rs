use crate::*;
use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use vfs_core::{
    geodesy::{WGS84_A, to_ecef},
    types::{TerrainQuality, TerrainSampler},
};
use vfs_world::{
    SurfaceSnapshot,
    stream::ancestor,
    tiles::{CONTACT_ZOOM, TileKey, inverse_mercator_v},
    vector::{Building, Geometry, Point, Polygon, VectorTile},
};

/// What a vertex's surface is, in the fourth component of its normal.
pub const BUILDING: i8 = 0;
pub const WATER: i8 = 127;
/// Surf: a strip of the sea along its shore, drawn with the water (the shader's `surf`).
pub const SURF: i8 = 126;
/// How far out from the shore the surf reaches, metres, and how far over the sea it lies. Estimates.
const SURF_WIDTH_M: f64 = 25.0;
const SURF_LIFT_M: f64 = 0.05;
/// Deep water's colour, linear: dark, as water absorbs most of the light that enters it. What it
/// shows is mostly what it reflects.
const WATER_ALBEDO: [f32; 3] = [0.02, 0.035, 0.045];
/// Water stands this far over its level, so the terrain's drape of the same surface stays under it.
const WATER_LIFT_M: f64 = 0.25;
/// The sea's level over mean sea level: about a mid-latitude high water (Boston's mean high water is
/// 1.4 m). OpenStreetMap's coastline follows mean high water springs, so the sea polygon reaches over
/// shore the elevation puts above mean sea level: tidal flats, and land the elevation's posts blend
/// into the edge. At KBOS that strip is 0.25 to 2 m up and 20 to 40 m wide, and the sea at mean sea
/// level left it showing the photograph. Coasts with larger tides still show a narrower strip.
const SEA_LEVEL_M: f64 = 1.5;
/// The share of the night windows' full light (scenery.wgsl) a building's walls give off by its
/// height: offices and blocks of flats, from 15 m up, the full 40 nits a lit pane; houses, up to
/// 6 m, a fifth of it, as most of their windows are curtained at night; in between, a blend. A
/// house's wall then gives off about 0.6 nits on average, about a lit street's 0.4. A big low
/// building, a footprint over 5 000 m² up to 20 m tall, is a warehouse, a factory, a hall or a
/// big shop, with few windows: a house's share. Estimates.
const HOUSE_WINDOWS: f32 = 0.2;
const HOUSE_HEIGHT_M: f64 = 6.0;
const TOWER_HEIGHT_M: f64 = 15.0;
const BIG_BOX_M2: f64 = 5_000.0;
const BIG_BOX_HEIGHT_M: f64 = 20.0;
fn window_share(height: f64, footprint_m2: f64) -> f32 {
    if footprint_m2 > BIG_BOX_M2 && height <= BIG_BOX_HEIGHT_M {
        return HOUSE_WINDOWS;
    }
    let t = ((height - HOUSE_HEIGHT_M) / (TOWER_HEIGHT_M - HOUSE_HEIGHT_M)).clamp(0.0, 1.0) as f32;
    HOUSE_WINDOWS + (1.0 - HOUSE_WINDOWS) * t
}
/// Pitched roofs. The tiles carry no roof shapes or building types, so a small building with four
/// near-square corners, no courtyard and no raised base is taken for a house or a shed and gets a
/// gable roof, or a hip roof for `HIP_SHARE` of them, its ridge along the longer sides, its pitch
/// between `ROOF_PITCH_DEG`'s ends. The building's height is the ridge's, and the eaves stand the
/// roof's rise below it, never under `EAVE_LEAST_M`: where the height is too low for the pitch, the
/// roof is flatter, and under `RISE_LEAST_M` of rise it stays flat. Up to `ROOF_MAX_HEIGHT_M`, two
/// and a half storeys: taller, a small building is more often a flat-roofed three-decker or block.
/// Roofing from `ROOF_PALETTE`: asphalt shingle greys and browns, red-brown, slate and painted
/// metal. Estimates.
const ROOF_MAX_AREA_M2: f64 = 400.0;
const ROOF_MAX_HEIGHT_M: f64 = 10.0;
const ROOF_PITCH_DEG: (f64, f64) = (22.0, 40.0);
const HIP_SHARE: f64 = 0.3;
const EAVE_LEAST_M: f64 = 2.4;
const RISE_LEAST_M: f64 = 0.8;
/// Each corner within 15 degrees of square (the cosine of 75 degrees), and no longer than four
/// times as wide.
const ROOF_SQUARE_COS: f64 = 0.259;
const ROOF_LONGEST: f64 = 4.0;
const ROOF_PALETTE: [[f32; 3]; 6] = [
    [0.09, 0.09, 0.09],
    [0.14, 0.13, 0.12],
    [0.16, 0.11, 0.08],
    [0.22, 0.10, 0.07],
    [0.09, 0.10, 0.12],
    [0.10, 0.14, 0.10],
];

/// A house's walls, where the map gives no colour: painted clapboard and vinyl siding, white,
/// cream, pale yellow, light grey, grey-blue, sage and barn red, linear albedos. Estimates.
pub(crate) const HOUSE_PALETTE: [[f32; 3]; 7] = [
    [0.62, 0.62, 0.60],
    [0.55, 0.50, 0.40],
    [0.58, 0.52, 0.32],
    [0.45, 0.45, 0.44],
    [0.36, 0.41, 0.47],
    [0.38, 0.43, 0.33],
    [0.33, 0.10, 0.07],
];

/// A house's pitched roof.
struct Pitched {
    /// The eaves' and the ridge's heights above the foundation, metres.
    eave: f64,
    ridge: f64,
    /// The footprint's corners, in order, the first two along one long side.
    corners: [Point; 4],
    /// The ridge's ends over the first and the second short side, in the tile's units: one point
    /// for a hip roof on a square.
    ends: [DVec2; 2],
    colour: [f32; 3],
}

/// A stable hash of `seed` and `salt`, 0 to 1: SplitMix64's step and finalizer.
fn unit_hash(seed: u64, salt: u64) -> f64 {
    let mut h = seed.wrapping_add((salt + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    (h >> 11) as f64 / (1_u64 << 53) as f64
}

/// The pitched roof of the building with footprint `rings` (tile units, `scale` metres each) of
/// `area_m2`, its base `minimum` and its top `height` metres up, if it takes one.
fn pitched_roof(
    rings: &[Vec<Point>],
    scale: f64,
    area_m2: f64,
    minimum: f64,
    height: f64,
    seed: u64,
) -> Option<Pitched> {
    if rings.len() != 1 || rings[0].len() != 4 || minimum > 0.0 {
        return None;
    }
    if area_m2 > ROOF_MAX_AREA_M2 || height > ROOF_MAX_HEIGHT_M {
        return None;
    }
    let at = |i: usize| DVec2::new(rings[0][i % 4].x.into(), rings[0][i % 4].y.into());
    for i in 0..4 {
        let (a, b) = ((at(i + 3) - at(i)).normalize(), (at(i + 1) - at(i)).normalize());
        if !a.is_finite() || !b.is_finite() || a.dot(b).abs() > ROOF_SQUARE_COS {
            return None;
        }
    }
    let long = |i: usize| at(i).distance(at(i + 1)) + at(i + 2).distance(at(i + 3));
    let k = if long(0) >= long(1) { 0 } else { 1 };
    let corners = [0, 1, 2, 3].map(|i| rings[0][(i + k) % 4]);
    let c = [0, 1, 2, 3].map(|i| at(i + k));
    let length = (c[0].distance(c[1]) + c[2].distance(c[3])) / 2.0;
    let width = (c[1].distance(c[2]) + c[3].distance(c[0])) / 2.0;
    if length > ROOF_LONGEST * width {
        return None;
    }
    let pitch = (ROOF_PITCH_DEG.0 + (ROOF_PITCH_DEG.1 - ROOF_PITCH_DEG.0) * unit_hash(seed, 1)).to_radians();
    let rise = (width * scale / 2.0 * pitch.tan()).min(height - EAVE_LEAST_M);
    if rise < RISE_LEAST_M {
        return None;
    }
    let (mut first, mut second) = ((c[3] + c[0]) / 2.0, (c[1] + c[2]) / 2.0);
    if unit_hash(seed, 2) < HIP_SHARE {
        // Each end slopes as the sides do: in by half the width.
        if first.distance(second) <= width {
            first = (first + second) / 2.0;
            second = first;
        } else {
            let along = (second - first).normalize() * width / 2.0;
            (first, second) = (first + along, second - along);
        }
    }
    let colour = ROOF_PALETTE[(unit_hash(seed, 3) * ROOF_PALETTE.len() as f64) as usize % ROOF_PALETTE.len()];
    Some(Pitched { eave: height - rise, ridge: height, corners, ends: [first, second], colour })
}

/// How far around each vertex of a river the ground is searched for its surface: a couple of
/// elevation posts at the contact zoom, and about as far as a mapped shore strays from the real one.
const RIVER_REACH_M: f64 = 15.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct BuildingVertex {
    pub position: [f32; 3],
    pub normal: [i8; 4],
    pub albedo: [u8; 4],
}
impl BuildingVertex {
    pub fn normal(&self) -> [f32; 3] {
        glam::Vec3::new(self.normal[0] as f32, self.normal[1] as f32, self.normal[2] as f32)
            .normalize()
            .to_array()
    }
    pub fn albedo(&self) -> [f32; 3] {
        [self.albedo[0], self.albedo[1], self.albedo[2]].map(|c| f32::from(c) / 255.0)
    }
    /// The share of the night windows' full light its wall gives off, in the albedo's fourth
    /// component: by the building's height. For water, how far the wind runs over it as a share
    /// of the open sea's, for its whitecaps; water gives off no window light.
    pub fn windows(&self) -> f32 {
        f32::from(self.albedo[3]) / 255.0
    }
    /// [`BUILDING`] or [`WATER`].
    pub fn material(&self) -> i8 {
        self.normal[3]
    }
}
#[derive(Clone, Debug)]
pub struct BuildingPart {
    pub feature_id: Option<u64>,
    pub ordinal: u32,
    pub polygon: usize,
    /// Foundation height MSL; render_min_height offsets the bottom above this datum.
    pub base_msl: f64,
    pub min_height: f64,
    pub height: f64,
    pub first_index: usize,
    pub roof_triangles: usize,
    pub floor_triangles: usize,
    pub wall_triangles: usize,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct MeshStats {
    pub buildings: usize,
    pub polygons: usize,
    pub hidden: usize,
    /// Building polygons suppressed by active [`ExclusionPolygon`] footprints.
    pub excluded: usize,
    pub invalid: usize,
    pub limited: usize,
    pub missing_surface: usize,
    /// Water polygons drawn.
    pub water: usize,
    /// Shore edges of the sea given surf.
    pub surf: usize,
    /// Building polygons given a pitched roof.
    pub pitched: usize,
}
#[derive(Debug)]
pub struct BuildingMesh {
    pub key: TileKey,
    pub generation: String,
    pub content_hash: String,
    pub centre: DVec3,
    /// Conservative ECEF bounding sphere, computed by the CPU worker.
    pub bounds: (DVec3, f64),
    pub vertices: Vec<BuildingVertex>,
    pub indices: BuildingIndices,
    /// Elements before this are buildings, from it on water; the element count without water.
    pub water_first: usize,
    pub parts: Vec<BuildingPart>,
    pub stats: MeshStats,
    /// Streetlamps along the tile's built-up roads, their feet relative to `centre`.
    pub lamps: Vec<StreetLamp>,
    pub lamp_stats: LampStats,
    /// Trees in the tile's woods, conifers first, their feet relative to `centre`.
    pub trees: Vec<Tree>,
    pub tree_stats: TreeStats,
    pub stamp: SurfaceStamp,
    pub build_micros: u64,
}
impl BuildingMesh {
    pub fn triangles(&self) -> usize {
        self.element_count() / 3
    }
    pub fn element_count(&self) -> usize {
        if self.indices.is_empty() { self.vertices.len() } else { self.indices.len() }
    }
    pub fn triangle_vertices(&self) -> impl Iterator<Item = [BuildingVertex; 3]> + '_ {
        (0..self.triangles()).map(|i| std::array::from_fn(|j| self.vertices[self.indices.at(i * 3 + j)]))
    }
    pub fn gpu_bytes(&self) -> usize {
        self.vertices.len() * size_of::<BuildingVertex>()
            + self.indices.as_bytes().len()
            + self.lamps.len() * size_of::<StreetLamp>()
            + self.trees.len() * size_of::<Tree>()
    }
    pub fn bytes(&self) -> usize {
        self.vertices.capacity() * size_of::<BuildingVertex>()
            + self.indices.capacity_bytes()
            + self.parts.capacity() * size_of::<BuildingPart>()
            + self.lamps.capacity() * size_of::<StreetLamp>()
            + self.trees.capacity() * size_of::<Tree>()
            + self.stamp.bytes()
            + self.generation.capacity()
            + self.content_hash.capacity()
            + size_of::<Self>()
    }
}
/// Every finest tile/adjacent raster touched by footprint vertex sampling, including buffered
/// footprints. Compare actual content identities, not only the centre zoom or a global revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceStamp {
    geoid: String,
    patches: String,
    sources: Vec<(TileKey, Option<String>)>,
}
impl SurfaceStamp {
    fn new(surface: &SurfaceSnapshot, targets: BTreeSet<TileKey>) -> Self {
        // Include every ancestor, including absent ones. A fine raster in a neighbour does not
        // hide its coarse raster: the latter can still supply a bilinear border texel when the
        // footprint's own raster is coarse. Keeping only each target's finest source misses that.
        let keys: BTreeSet<_> =
            targets.into_iter().flat_map(|k| (0..=k.z).map(move |z| ancestor(k, z))).collect();
        Self {
            geoid: surface.geoid_hash().into(),
            patches: surface.patch_hash().into(),
            sources: keys
                .into_iter()
                .map(|k| (k, surface.tiles().get(&k).map(|t| t.content_hash().to_owned())))
                .collect(),
        }
    }
    pub fn outdated(&self, surface: &SurfaceSnapshot) -> bool {
        self.geoid != surface.geoid_hash()
            || self.patches != surface.patch_hash()
            || self
                .sources
                .iter()
                .any(|(k, built)| surface.tiles().get(k).map(|t| t.content_hash()) != built.as_deref())
    }
    fn bytes(&self) -> usize {
        self.geoid.capacity()
            + self.patches.capacity()
            + self.sources.capacity() * size_of::<(TileKey, Option<String>)>()
            + self.sources.iter().filter_map(|(_, s)| s.as_ref().map(String::capacity)).sum::<usize>()
    }
}
pub(crate) fn geo(key: TileKey, p: DVec2, extent: u32) -> (f64, f64) {
    let n = f64::from(1_u32 << key.z);
    let u = (f64::from(key.x) + p.x / f64::from(extent)) / n;
    let v = (f64::from(key.y) + p.y / f64::from(extent)) / n;
    (
        inverse_mercator_v(v),
        (u * std::f64::consts::TAU).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI,
    )
}
pub(crate) fn tile_centre(key: TileKey) -> DVec3 {
    let (lat, lon) = geo(key, DVec2::splat(0.5), 1);
    ecef(lat, lon, 0.0)
}
fn up(lat: f64, lon: f64) -> DVec3 {
    DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin())
}
pub(crate) fn ecef(lat: f64, lon: f64, h: f64) -> DVec3 {
    DVec3::from(to_ecef(lat, lon, h))
}
pub(crate) fn dependency_keys(key: TileKey, p: Point, extent: u32, targets: &mut BTreeSet<TileKey>) {
    let (lat, lon) = geo(key, DVec2::new(f64::from(p.x), f64::from(p.y)), extent);
    if let Ok(k) = TileKey::at(lat, lon, CONTACT_ZOOM) {
        let n = 1_i64 << CONTACT_ZOOM;
        for dy in -1..=1 {
            let y = i64::from(k.y) + dy;
            if !(0..n).contains(&y) {
                continue;
            }
            for dx in -1..=1 {
                targets.insert(TileKey {
                    z: CONTACT_ZOOM,
                    x: (i64::from(k.x) + dx).rem_euclid(n) as u32,
                    y: y as u32,
                });
            }
        }
    }
}
/// The lowest ground at `ll` (where it is `here` metres above mean sea level) and at eight points
/// [`RIVER_REACH_M`] around it. The points are placed by latitude and longitude, so neighbouring
/// tiles find the same height for a vertex they share.
fn lowest_near(surface: &SurfaceSnapshot, (lat, lon): (f64, f64), here: f64, missing: &mut bool) -> f64 {
    let dlat = RIVER_REACH_M / WGS84_A;
    let dlon = dlat / lat.cos().max(1e-6);
    (0..8).fold(here, |low, i| {
        let (s, c) = (f64::from(i) * std::f64::consts::FRAC_PI_4).sin_cos();
        let sample = surface.sample(lat + dlat * s, lon + dlon * c);
        *missing |= sample.quality == TerrainQuality::Stale;
        low.min(sample.height_msl)
    })
}
fn cross(a: Point, b: Point, c: Point) -> i128 {
    (i128::from(b.x) - i128::from(a.x)) * (i128::from(c.y) - i128::from(a.y))
        - (i128::from(b.y) - i128::from(a.y)) * (i128::from(c.x) - i128::from(a.x))
}
fn area(r: &[Point]) -> i128 {
    r.iter()
        .zip(r.iter().cycle().skip(1))
        .take(r.len())
        .map(|(a, b)| i128::from(a.x) * i128::from(b.y) - i128::from(b.x) * i128::from(a.y))
        .sum()
}
fn clean(r: &[Point], positive: bool) -> Result<Vec<Point>> {
    if r.len() < 3 || r.len() > MAX_POLYGON_VERTICES {
        return Err(SceneryError::Limit("ring vertices"));
    }
    let mut out = Vec::with_capacity(r.len());
    for &p in r {
        if out.last() != Some(&p) {
            out.push(p);
        }
    }
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    loop {
        if out.len() < 3 {
            return Err(SceneryError::Invalid("short ring"));
        }
        let n = out.len();
        let mut remove = Vec::new();
        for i in 0..n {
            let (a, b, c) = (out[(i + n - 1) % n], out[i], out[(i + 1) % n]);
            if cross(a, b, c) == 0 {
                let dot = (i128::from(a.x) - i128::from(b.x)) * (i128::from(c.x) - i128::from(b.x))
                    + (i128::from(a.y) - i128::from(b.y)) * (i128::from(c.y) - i128::from(b.y));
                if dot >= 0 {
                    return Err(SceneryError::Invalid("backtracking ring"));
                }
                remove.push(i);
            }
        }
        if remove.is_empty() {
            break;
        }
        let mut i = 0;
        out.retain(|_| {
            let keep = remove.binary_search(&i).is_err();
            i += 1;
            keep
        });
    }
    let a = area(&out);
    if a == 0 {
        return Err(SceneryError::Invalid("zero ring area"));
    }
    if (a > 0) != positive {
        out.reverse();
    }
    Ok(out)
}
fn intersects(a: Point, b: Point, c: Point, d: Point) -> bool {
    let ab = (cross(a, b, c), cross(a, b, d));
    let cd = (cross(c, d, a), cross(c, d, b));
    if ab.0.signum() * ab.1.signum() > 0 || cd.0.signum() * cd.1.signum() > 0 {
        return false;
    }
    a.x.min(b.x) <= c.x.max(d.x)
        && c.x.min(d.x) <= a.x.max(b.x)
        && a.y.min(b.y) <= c.y.max(d.y)
        && c.y.min(d.y) <= a.y.max(b.y)
}
fn contains(r: &[Point], p: DVec2) -> bool {
    let mut inside = false;
    for (a, b) in r.iter().zip(r.iter().cycle().skip(1)).take(r.len()) {
        let (a, b) = (DVec2::new(f64::from(a.x), f64::from(a.y)), DVec2::new(f64::from(b.x), f64::from(b.y)));
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}
struct Budget {
    vertices: usize,
    tests: usize,
}
impl Budget {
    fn test(&mut self, n: usize) -> Result<()> {
        self.tests = self.tests.checked_sub(n).ok_or(SceneryError::Limit("topology work"))?;
        Ok(())
    }
}
struct Topology {
    rings: Vec<Vec<Point>>,
    points: Vec<Point>,
    triangles: Vec<usize>,
}
fn topology(p: &Polygon, budget: &mut Budget) -> Result<Topology> {
    let n = p
        .exterior
        .len()
        .checked_add(p.holes.iter().map(Vec::len).sum())
        .ok_or(SceneryError::Limit("footprint"))?;
    if n > MAX_POLYGON_VERTICES {
        return Err(SceneryError::Limit("polygon vertices"));
    }
    budget.vertices = budget.vertices.checked_sub(n).ok_or(SceneryError::Limit("tile footprint vertices"))?;
    let mut rings = vec![clean(&p.exterior, true)?];
    for hole in &p.holes {
        rings.push(clean(hole, false)?);
    }
    let mut segments = Vec::new();
    for (r, ring) in rings.iter().enumerate() {
        for i in 0..ring.len() {
            segments.push((r, i, ring[i], ring[(i + 1) % ring.len()]));
        }
    }
    for (i, &(r, e, a, b)) in segments.iter().enumerate() {
        for &(s, f, c, d) in &segments[i + 1..] {
            if r == s && (e + 1 == f || (e == 0 && f + 1 == rings[r].len())) {
                continue;
            }
            budget.test(1)?;
            if intersects(a, b, c, d) {
                return Err(SceneryError::Invalid("intersecting rings"));
            }
        }
    }
    for h in 1..rings.len() {
        budget.test(rings[0].len())?;
        let p = rings[h][0];
        if !contains(&rings[0], DVec2::new(p.x.into(), p.y.into())) {
            return Err(SceneryError::Invalid("hole outside exterior"));
        }
        for (other, ring) in rings.iter().enumerate().skip(1) {
            if other != h {
                budget.test(ring.len())?;
                if contains(ring, DVec2::new(p.x.into(), p.y.into())) {
                    return Err(SceneryError::Invalid("nested holes"));
                }
            }
        }
    }
    let mut points: Vec<Point> = Vec::new();
    let mut holes = Vec::new();
    for (i, r) in rings.iter().enumerate() {
        if i > 0 {
            holes.push(points.len());
        }
        points.extend(r.iter().copied());
    }
    let flat: Vec<f64> = points.iter().flat_map(|p| [f64::from(p.x), f64::from(p.y)]).collect();
    let triangles = earcutr::earcut(&flat, &holes, 2).map_err(|_| SceneryError::Invalid("triangulation"))?;
    if triangles.len() % 3 != 0 || triangles.len() / 3 != points.len() + 2 * holes.len() - 2 {
        return Err(SceneryError::Invalid("triangulation count"));
    }
    let expected = area(&rings[0]) - rings.iter().skip(1).map(|r| area(r).abs()).sum::<i128>();
    let mut actual = 0_i128;
    if expected <= 0 {
        return Err(SceneryError::Invalid("polygon area"));
    }
    for tri in triangles.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| points.get(i).copied());
        let (Some(a), Some(b), Some(c)) = (a, b, c) else {
            return Err(SceneryError::Invalid("triangle index"));
        };
        let a2 = cross(a, b, c).abs();
        if a2 == 0 {
            return Err(SceneryError::Invalid("zero triangle"));
        }
        actual += a2;
        budget.test(points.len())?;
        let centre = DVec2::new(
            (f64::from(a.x) + f64::from(b.x) + f64::from(c.x)) / 3.0,
            (f64::from(a.y) + f64::from(b.y) + f64::from(c.y)) / 3.0,
        );
        if !contains(&rings[0], centre) || rings.iter().skip(1).any(|r| contains(r, centre)) {
            return Err(SceneryError::Invalid("triangle outside footprint"));
        }
    }
    if actual != expected {
        return Err(SceneryError::Invalid("triangulated area"));
    }
    Ok(Topology { rings, points, triangles })
}
fn albedo(b: &Building, seed: u64) -> [f32; 3] {
    const PALETTE: [[f32; 3]; 5] =
        [[0.32, 0.30, 0.27], [0.24, 0.25, 0.25], [0.40, 0.39, 0.36], [0.28, 0.24, 0.20], [0.19, 0.21, 0.22]];
    let fallback = PALETTE[seed as usize % PALETTE.len()];
    let Some(s) = b.colour.as_deref() else {
        return fallback;
    };
    let rgb = if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 {
            u32::from_str_radix(hex, 16).ok().map(|n| [(n >> 16) as u8, (n >> 8) as u8, n as u8])
        } else if hex.len() == 3 {
            u16::from_str_radix(hex, 16)
                .ok()
                .map(|n| [((n >> 8) & 15) as u8 * 17, ((n >> 4) & 15) as u8 * 17, (n & 15) as u8 * 17])
        } else {
            None
        }
    } else {
        match s.to_ascii_lowercase().as_str() {
            "white" => Some([255; 3]),
            "grey" | "gray" => Some([128; 3]),
            "beige" => Some([245, 245, 220]),
            "brown" => Some([165, 42, 42]),
            "black" => Some([0; 3]),
            _ => None,
        }
    };
    rgb.map_or(fallback, |rgb| {
        rgb.map(|c| {
            let s = f32::from(c) / 255.0;
            let linear = if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) };
            linear.clamp(0.04, 0.65)
        })
    })
}
#[derive(Clone, Copy)]
struct ClipVertex {
    xy: DVec2,
    world: DVec3,
    /// The albedo's fourth channel at this vertex, where it isn't the triangle's (surf's distance
    /// from the shore).
    shade: Option<f32>,
}
fn emit(
    mesh: &mut BuildingMesh,
    tri: [ClipVertex; 3],
    normal: DVec3,
    // Linear albedo, then the share of the night windows' light.
    colour: [f32; 4],
    extent: u32,
    material: i8,
) -> Result<usize> {
    let mut polygon = tri.to_vec();
    let e = f64::from(extent);
    for (axis, edge, keep_greater) in [(0, 0.0, true), (0, e, false), (1, 0.0, true), (1, e, false)] {
        let mut output = Vec::with_capacity(8);
        for (a, b) in polygon.iter().zip(polygon.iter().cycle().skip(1)).take(polygon.len()) {
            let inside = |v: &ClipVertex| if keep_greater { v.xy[axis] >= edge } else { v.xy[axis] <= edge };
            let (ia, ib) = (inside(a), inside(b));
            if ia {
                output.push(*a);
            }
            if ia != ib {
                let t = (edge - a.xy[axis]) / (b.xy[axis] - a.xy[axis]);
                output.push(ClipVertex {
                    xy: a.xy.lerp(b.xy, t),
                    world: a.world.lerp(b.world, t),
                    shade: a.shade.zip(b.shade).map(|(x, y)| x + (y - x) * t as f32),
                });
            }
        }
        polygon = output;
        if polygon.len() < 3 {
            return Ok(0);
        }
    }
    // A wall exactly on a shared boundary has nonzero 3D area despite zero XY area.
    // Half-open ownership prevents both buffered copies drawing that coplanar face.
    // Keep the final southern row's outer wall, which has no Y neighbour.
    if polygon.iter().all(|v| v.xy.x == e)
        || (mesh.key.y + 1 < 1 << mesh.key.z && polygon.iter().all(|v| v.xy.y == e))
    {
        return Ok(0);
    }
    let mut count = 0;
    for i in 1..polygon.len() - 1 {
        let mut t = [polygon[0], polygon[i], polygon[i + 1]];
        let geometric = (t[1].world - t[0].world).cross(t[2].world - t[0].world);
        if geometric.length_squared() < 1e-14 {
            continue;
        }
        if geometric.dot(normal) < 0.0 {
            t.swap(1, 2);
        }
        if mesh.vertices.len() / 3 >= MAX_TILE_TRIANGLES {
            return Err(SceneryError::Limit("tile triangles"));
        }
        for v in t {
            let position = (v.world - mesh.centre).as_vec3();
            if !position.is_finite() || !normal.is_finite() {
                return Err(SceneryError::Invalid("nonfinite mesh"));
            }
            mesh.vertices.push(BuildingVertex {
                position: position.to_array(),
                normal: [
                    (normal.x * 127.0).round().clamp(-127.0, 127.0) as i8,
                    (normal.y * 127.0).round().clamp(-127.0, 127.0) as i8,
                    (normal.z * 127.0).round().clamp(-127.0, 127.0) as i8,
                    material,
                ],
                albedo: [colour[0], colour[1], colour[2], v.shade.unwrap_or(colour[3])]
                    .map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8),
            });
        }
        count += 1;
    }
    Ok(count)
}
/// A water polygon's points, by their tile coordinates: where they are (latitude and longitude),
/// the geoid's height there over the ellipsoid, and the water's own level there.
type WaterSamples = BTreeMap<(i32, i32), ((f64, f64), f64, f64)>;

/// The surf along the shore of the sea `polygon` (its points' samples in `samples`, its surface
/// `level` metres above mean sea level): along each edge of its rings, a strip `SURF_WIDTH_M` into
/// the water, `SURF_LIFT_M` over it, its fourth albedo channel the distance out as a share of the
/// width. Edges the tile's clipping made, along or past its sides, are not shores and get none.
/// The water lies on the side of each edge its exterior's winding says, for holes too, which wind
/// the other way.
fn surf(
    mesh: &mut BuildingMesh,
    key: TileKey,
    polygon: &Polygon,
    extent: u32,
    samples: &WaterSamples,
    level: f64,
) -> Result<()> {
    let e = f64::from(extent);
    let (lat, _) = geo(key, DVec2::splat(e / 2.0), extent);
    let unit_m = 40_075_016.686 * lat.cos() / (f64::from(1_u32 << key.z) * e);
    let width = SURF_WIDTH_M / unit_m;
    let fill = (area(&polygon.exterior) as f64).signum();
    let up = {
        let (lat, lon) = geo(key, DVec2::splat(e / 2.0), extent);
        DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin())
    };
    let cut = |u: i32, v: i32| u == v && (u <= 0 || f64::from(u) >= e);
    let at = |xy: DVec2, geoid: f64, distance: f32| {
        let (lat, lon) = geo(key, xy, extent);
        ClipVertex {
            xy,
            world: ecef(lat, lon, level + WATER_LIFT_M + SURF_LIFT_M + geoid),
            shade: Some(distance),
        }
    };
    let [r, g, b] = WATER_ALBEDO;
    for ring in std::iter::once(&polygon.exterior).chain(&polygon.holes) {
        for (k, &p) in ring.iter().enumerate() {
            let q = ring[(k + 1) % ring.len()];
            if cut(p.x, q.x) || cut(p.y, q.y) {
                continue;
            }
            let (a, b2) = (DVec2::new(p.x.into(), p.y.into()), DVec2::new(q.x.into(), q.y.into()));
            let along = b2 - a;
            if along.length_squared() == 0.0 {
                continue;
            }
            let inward = DVec2::new(-along.y, along.x).normalize() * width * fill;
            let (gp, gq) = (samples[&(p.x, p.y)].1, samples[&(q.x, q.y)].1);
            let quad = [at(a, gp, 0.0), at(b2, gq, 0.0), at(b2 + inward, gq, 1.0), at(a + inward, gp, 1.0)];
            let drawn = emit(mesh, [quad[0], quad[1], quad[2]], up, [r, g, b, 0.0], extent, SURF)?
                + emit(mesh, [quad[0], quad[2], quad[3]], up, [r, g, b, 0.0], extent, SURF)?;
            mesh.stats.surf += usize::from(drawn > 0);
        }
    }
    Ok(())
}
/// Synchronous CPU routine for the dedicated scenery worker (or deterministic offline tests).
/// No GPU work, network, or terrain publication occurs here. Invalid polygons are counted/skipped.
pub fn build_buildings(tile: &VectorTile, surface: &SurfaceSnapshot) -> Result<BuildingMesh> {
    build_buildings_with_exclusions(tile, surface, &[])
}

/// Conservative geodetic bounding box `(lat_min, lat_max, lon_min, lon_max)` enclosing all
/// candidate building exteriors in `tile` (including any MVT buffer vertices outside `[0, extent]`).
/// Returns `None` when the tile holds no candidate building exteriors.
pub(crate) fn tile_building_bounds(tile: &VectorTile) -> Option<(f64, f64, f64, f64)> {
    let n = f64::from(1_u32 << tile.key.z);
    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    for feature in &tile.buildings {
        if feature.attributes.hide_3d == Some(true) || feature.extent == 0 || feature.extent > 1 << 20 {
            continue;
        }
        let Geometry::Polygons(polygons) = &feature.geometry else { continue };
        let bound = i64::from(feature.extent) * 16;
        let extent = f64::from(feature.extent);
        for polygon in polygons {
            if polygon
                .exterior
                .iter()
                .chain(polygon.holes.iter().flatten())
                .any(|p| i64::from(p.x).abs() > bound || i64::from(p.y).abs() > bound)
            {
                continue;
            }
            for p in &polygon.exterior {
                let u = (f64::from(tile.key.x) + f64::from(p.x) / extent) / n;
                let v = (f64::from(tile.key.y) + f64::from(p.y) / extent) / n;
                u_min = u_min.min(u);
                u_max = u_max.max(u);
                v_min = v_min.min(v);
                v_max = v_max.max(v);
            }
        }
    }
    if !u_min.is_finite() {
        return None;
    }
    // Web Mercator latitude strictly decreases with `v`.
    let lat_min = inverse_mercator_v(v_max);
    let lat_max = inverse_mercator_v(v_min);
    // If any vertex crosses `u < 0` or wraps at `u * TAU >= TAU`, span full longitude so
    // `may_overlap_bounds` never drops an antimeridian-crossing tile.
    let (lon_min, lon_max) = if u_min >= 0.0 && u_max * std::f64::consts::TAU < std::f64::consts::TAU {
        (
            u_min * std::f64::consts::TAU - std::f64::consts::PI,
            u_max * std::f64::consts::TAU - std::f64::consts::PI,
        )
    } else {
        (-std::f64::consts::PI, std::f64::consts::PI)
    };
    Some((lat_min, lat_max, lon_min, lon_max))
}

/// Like [`build_buildings`], suppressing any building polygon whose footprint overlaps any
/// [`ExclusionPolygon`] in `exclusions`. Water polygons are never excluded.
pub fn build_buildings_with_exclusions(
    tile: &VectorTile,
    surface: &SurfaceSnapshot,
    exclusions: &[ExclusionPolygon],
) -> Result<BuildingMesh> {
    if tile.key.z != 14 || TileKey::new(tile.key.z, tile.key.x, tile.key.y).is_err() {
        return Err(SceneryError::Invalid("vector tile key"));
    }
    let started = std::time::Instant::now();
    let (lat, lon) = geo(tile.key, DVec2::splat(0.5), 1);
    let centre = ecef(lat, lon, 0.0);
    let normal = up(lat, lon);
    let mut mesh = BuildingMesh {
        key: tile.key,
        generation: tile.generation.clone(),
        content_hash: tile.content_hash.clone(),
        centre,
        bounds: (centre, 0.0),
        vertices: Vec::new(),
        indices: BuildingIndices::None,
        water_first: 0,
        parts: Vec::new(),
        stats: MeshStats::default(),
        lamps: Vec::new(),
        lamp_stats: LampStats::default(),
        trees: Vec::new(),
        tree_stats: TreeStats::default(),
        stamp: SurfaceStamp::new(surface, BTreeSet::new()),
        build_micros: 0,
    };
    let active_exclusions: Vec<&ExclusionPolygon> = if exclusions.is_empty() {
        Vec::new()
    } else if let Some((lat_min, lat_max, lon_min, lon_max)) = tile_building_bounds(tile) {
        exclusions.iter().filter(|mask| mask.may_overlap_bounds(lat_min, lat_max, lon_min, lon_max)).collect()
    } else {
        Vec::new()
    };
    let mut budget = Budget { vertices: MAX_TILE_FOOTPRINT_VERTICES, tests: MAX_TOPOLOGY_TESTS };
    let mut targets = BTreeSet::new();
    for feature in &tile.buildings {
        if feature.attributes.hide_3d == Some(true) {
            mesh.stats.hidden += 1;
            continue;
        }
        if feature.extent == 0 || feature.extent > 1 << 20 {
            mesh.stats.invalid += 1;
            continue;
        }
        let Geometry::Polygons(polygons) = &feature.geometry else {
            mesh.stats.invalid += 1;
            continue;
        };
        let before = mesh.parts.len();
        for (part, polygon) in polygons.iter().enumerate() {
            let result = (|| -> Result<()> {
                let Topology { rings, points, triangles } = topology(polygon, &mut budget)?;
                let bound = i64::from(feature.extent) * 16;
                if polygon
                    .exterior
                    .iter()
                    .chain(polygon.holes.iter().flatten())
                    .any(|p| i64::from(p.x).abs() > bound || i64::from(p.y).abs() > bound)
                {
                    return Err(SceneryError::Limit("footprint coordinates"));
                }
                if !active_exclusions.is_empty() {
                    let ext_geo: Vec<(f64, f64)> = rings[0]
                        .iter()
                        .map(|p| geo(tile.key, DVec2::new(p.x.into(), p.y.into()), feature.extent))
                        .collect();
                    let holes_geo: Vec<Vec<(f64, f64)>> = rings[1..]
                        .iter()
                        .map(|hole| {
                            hole.iter()
                                .map(|p| geo(tile.key, DVec2::new(p.x.into(), p.y.into()), feature.extent))
                                .collect()
                        })
                        .collect();
                    if active_exclusions.iter().any(|mask| mask.intersects_polygon(&ext_geo, &holes_geo)) {
                        mesh.stats.excluded += 1;
                        return Ok(());
                    }
                }
                let mut foundation = f64::INFINITY;
                let mut samples = BTreeMap::new();
                let mut missing = false;
                for &p in polygon.exterior.iter().chain(polygon.holes.iter().flatten()) {
                    dependency_keys(tile.key, p, feature.extent, &mut targets);
                    let ll = geo(tile.key, DVec2::new(p.x.into(), p.y.into()), feature.extent);
                    let sample = surface.sample(ll.0, ll.1);
                    missing |= sample.quality == TerrainQuality::Stale;
                    foundation = foundation.min(sample.height_msl);
                    samples.insert((p.x, p.y), (ll, sample.height_ellipsoid - sample.height_msl));
                }
                if missing {
                    mesh.stats.missing_surface += 1;
                    return Ok(());
                }
                if !foundation.is_finite() {
                    return Err(SceneryError::Invalid("surface height"));
                }
                let (clat, _) = geo(tile.key, DVec2::splat(f64::from(feature.extent) / 2.0), feature.extent);
                let scale = 40_075_016.686 * clat.cos() / (16384.0 * f64::from(feature.extent));
                let area_m2 = (area(&rings[0]) - rings.iter().skip(1).map(|r| area(r).abs()).sum::<i128>())
                    as f64
                    * 0.5
                    * scale
                    * scale;
                let minimum = feature
                    .attributes
                    .render_min_height
                    .filter(|h| h.is_finite() && *h >= 0.0)
                    .unwrap_or(0.0);
                let default = (3.0 + 0.18 * area_m2.sqrt()).clamp(4.0, 24.0).max(minimum + 3.0);
                let height = feature
                    .attributes
                    .render_height
                    .filter(|h| h.is_finite() && *h > 0.0)
                    .unwrap_or(default)
                    .min(1000.0);
                if minimum >= height {
                    return Err(SceneryError::Invalid("minimum height above roof"));
                }
                let seed = feature.id.unwrap_or(u64::from(feature.ordinal)) ^ ((part as u64) << 48);
                let windows = window_share(height - minimum, area_m2);
                let pitched = pitched_roof(&rings, scale, area_m2, minimum, height, seed);
                // A house with no mapped colour is sided, lighter than the masonry palette.
                let colour = match (&pitched, &feature.attributes.colour) {
                    (Some(_), None) => {
                        HOUSE_PALETTE
                            [(unit_hash(seed, 4) * HOUSE_PALETTE.len() as f64) as usize % HOUSE_PALETTE.len()]
                    }
                    _ => albedo(&feature.attributes, feature.id.unwrap_or(u64::from(feature.ordinal))),
                };
                // The walls stand to the eaves under a pitched roof.
                let top = pitched.as_ref().map_or(height, |p| p.eave);
                let shade = |k: f32| [colour[0] * k, colour[1] * k, colour[2] * k, windows];
                let first = mesh.vertices.len();
                let vertex = |p: Point, h: f64| {
                    let (ll, geoid) = samples[&(p.x, p.y)];
                    ClipVertex {
                        xy: DVec2::new(p.x.into(), p.y.into()),
                        world: ecef(ll.0, ll.1, foundation + h + geoid),
                        shade: None,
                    }
                };
                let mut roof = 0;
                let mut floor = 0;
                let mut walls = 0;
                let emitted = (|| -> Result<()> {
                    if let Some(pitched) = &pitched {
                        let [c0, c1, c2, c3] = pitched.corners.map(|p| vertex(p, pitched.eave));
                        let (_, geoid) = samples[&(pitched.corners[0].x, pitched.corners[0].y)];
                        let [r0, r1] = pitched.ends.map(|xy| {
                            let (lat, lon) = geo(tile.key, xy, feature.extent);
                            ClipVertex {
                                xy,
                                world: ecef(lat, lon, foundation + pitched.ridge + geoid),
                                shade: None,
                            }
                        });
                        let inside = [c0, c1, c2, c3].iter().map(|v| v.world).sum::<DVec3>() / 4.0;
                        let [r, g, b] = pitched.colour;
                        // Each face, flat shaded: the long sides' slopes and the ends, sloping on a
                        // hip roof and upright gables on a gable one, all facing out of the house.
                        let faces = [
                            [c0, c1, r1],
                            [c0, r1, r0],
                            [c2, c3, r0],
                            [c2, r0, r1],
                            [c3, c0, r0],
                            [c1, c2, r1],
                        ];
                        for (i, face) in faces.into_iter().enumerate() {
                            let [p, q, o] = face.map(|v| v.world);
                            let mut n = (q - p).cross(o - p);
                            if n.length_squared() < 1e-12 {
                                continue;
                            }
                            n = n.normalize();
                            if ((p + q + o) / 3.0 - inside).dot(n) < 0.0 {
                                n = -n;
                            }
                            let gable = i >= 4 && n.dot(normal).abs() < 0.1;
                            let paint = if gable { shade(1.0) } else { [r, g, b, windows] };
                            let count = emit(&mut mesh, face, n, paint, feature.extent, BUILDING)?;
                            if gable {
                                walls += count;
                            } else {
                                roof += count;
                            }
                        }
                    }
                    // A flat roof, and a floor under a raised base.
                    let flat = if pitched.is_some() { &[][..] } else { triangles.as_chunks::<3>().0 };
                    for t in flat {
                        let p = t.map(|i| points[i]);
                        roof += emit(
                            &mut mesh,
                            p.map(|p| vertex(p, height)),
                            normal,
                            shade(0.8),
                            feature.extent,
                            BUILDING,
                        )?;
                        if minimum > 0.0 {
                            floor += emit(
                                &mut mesh,
                                p.map(|p| vertex(p, minimum)),
                                -normal,
                                shade(0.6),
                                feature.extent,
                                BUILDING,
                            )?;
                        }
                    }
                    for ring in &rings {
                        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)).take(ring.len()) {
                            let (ba, bb, ta, tb) =
                                (vertex(*a, minimum), vertex(*b, minimum), vertex(*a, top), vertex(*b, top));
                            let wall = normal.cross(bb.world - ba.world).normalize();
                            walls +=
                                emit(&mut mesh, [ba, ta, bb], wall, shade(1.0), feature.extent, BUILDING)?;
                            walls +=
                                emit(&mut mesh, [bb, ta, tb], wall, shade(1.0), feature.extent, BUILDING)?;
                        }
                    }
                    Ok(())
                })();
                if let Err(e) = emitted {
                    mesh.vertices.truncate(first);
                    return Err(e);
                }
                if mesh.vertices.len() > first {
                    mesh.parts.push(BuildingPart {
                        feature_id: feature.id,
                        ordinal: feature.ordinal,
                        polygon: part,
                        base_msl: foundation,
                        min_height: minimum,
                        height,
                        first_index: first,
                        roof_triangles: roof,
                        floor_triangles: floor,
                        wall_triangles: walls,
                    });
                    mesh.stats.polygons += 1;
                    mesh.stats.pitched += usize::from(pitched.is_some());
                }
                Ok(())
            })();
            match result {
                Ok(()) => (),
                Err(SceneryError::Limit(_)) => mesh.stats.limited += 1,
                Err(_) => mesh.stats.invalid += 1,
            }
        }
        if mesh.parts.len() > before {
            mesh.stats.buildings += 1;
        }
    }
    // Water after every building, so its triangles are one run at the end of the tile's mesh;
    // compacting keeps their order.
    mesh.water_first = mesh.vertices.len();
    for feature in &tile.water {
        let a = &feature.attributes;
        if a.intermittent == Some(true) || a.brunnel.as_deref() == Some("tunnel") {
            continue;
        }
        if feature.extent == 0 || feature.extent > 1 << 20 {
            mesh.stats.invalid += 1;
            continue;
        }
        let Geometry::Polygons(polygons) = &feature.geometry else {
            mesh.stats.invalid += 1;
            continue;
        };
        // The sea stands at high water. The elevation under it is the sea floor's, so its shore
        // can't give the level.
        let sea = a.class.as_deref() == Some("ocean");
        // A river falls along its course, so it follows the ground; other water lies flat.
        let river = a.class.as_deref() == Some("river");
        // How far the wind runs over it, as a share of the open sea's, for its whitecaps (the
        // shader's `whitecaps`): rivers raise none, ponds few. Estimates.
        let fetch = match a.class.as_deref() {
            Some("ocean") => 1.0,
            Some("lake") => 0.8,
            Some("river") => 0.0,
            Some("pond") | Some("swimming_pool") => 0.1,
            _ => 0.4,
        };
        for polygon in polygons {
            let result = (|| -> Result<()> {
                let Topology { points, triangles, .. } = topology(polygon, &mut budget)?;
                let bound = i64::from(feature.extent) * 16;
                if polygon
                    .exterior
                    .iter()
                    .chain(polygon.holes.iter().flatten())
                    .any(|p| i64::from(p.x).abs() > bound || i64::from(p.y).abs() > bound)
                {
                    return Err(SceneryError::Limit("water coordinates"));
                }
                // A lake stands at its lowest shore, flat. A river stands at each vertex on the
                // lowest ground near it: where the vertex is on the bank, that is the river's
                // surface beside it. The elevation models flatten water to its surface.
                let mut level = if sea { SEA_LEVEL_M } else { f64::INFINITY };
                let mut samples = BTreeMap::new();
                let mut missing = false;
                for (ring, &p) in std::iter::repeat_n(0, polygon.exterior.len())
                    .chain(polygon.holes.iter().flat_map(|h| std::iter::repeat_n(1, h.len())))
                    .zip(polygon.exterior.iter().chain(polygon.holes.iter().flatten()))
                {
                    dependency_keys(tile.key, p, feature.extent, &mut targets);
                    let ll = geo(tile.key, DVec2::new(p.x.into(), p.y.into()), feature.extent);
                    let sample = surface.sample(ll.0, ll.1);
                    missing |= sample.quality == TerrainQuality::Stale;
                    let own = if river {
                        lowest_near(surface, ll, sample.height_msl, &mut missing)
                    } else {
                        sample.height_msl
                    };
                    if !sea && !river && ring == 0 {
                        level = level.min(own);
                    }
                    samples.insert((p.x, p.y), (ll, sample.height_ellipsoid - sample.height_msl, own));
                }
                if missing {
                    mesh.stats.missing_surface += 1;
                    return Ok(());
                }
                if !river && !level.is_finite() {
                    return Err(SceneryError::Invalid("water level"));
                }
                let first = mesh.vertices.len();
                let vertex = |p: Point| {
                    let (ll, geoid, own) = samples[&(p.x, p.y)];
                    let height = if river { own } else { level };
                    ClipVertex {
                        xy: DVec2::new(p.x.into(), p.y.into()),
                        world: ecef(ll.0, ll.1, height + WATER_LIFT_M + geoid),
                        shade: None,
                    }
                };
                let emitted = (|| -> Result<()> {
                    for t in triangles.as_chunks::<3>().0 {
                        let p = t.map(|i| points[i]);
                        let [r, g, b] = WATER_ALBEDO;
                        emit(&mut mesh, p.map(vertex), normal, [r, g, b, fetch], feature.extent, WATER)?;
                    }
                    if sea {
                        surf(&mut mesh, tile.key, polygon, feature.extent, &samples, level)?;
                    }
                    Ok(())
                })();
                if let Err(e) = emitted {
                    mesh.vertices.truncate(first);
                    return Err(e);
                }
                if mesh.vertices.len() > first {
                    mesh.stats.water += 1;
                }
                Ok(())
            })();
            match result {
                Ok(()) => (),
                Err(SceneryError::Limit(_)) => mesh.stats.limited += 1,
                Err(_) => mesh.stats.invalid += 1,
            }
        }
    }
    mesh.indices = crate::indices::compact(&mut mesh.vertices);
    (mesh.lamps, mesh.lamp_stats) = place_lamps(tile, surface, centre, &mut targets);
    (mesh.trees, mesh.tree_stats) = place_trees(tile, surface, centre, exclusions, &mut targets);
    if !mesh.vertices.is_empty() || !mesh.lamps.is_empty() || !mesh.trees.is_empty() {
        let mut low = DVec3::splat(f64::INFINITY);
        let mut high = DVec3::splat(f64::NEG_INFINITY);
        let lamp_tops = mesh.lamps.iter().map(|l| {
            let foot = DVec3::from_array(l.foot.map(f64::from));
            foot + normal * f64::from(l.height)
        });
        for p in mesh
            .vertices
            .iter()
            .map(|v| DVec3::from_array(v.position.map(f64::from)))
            .chain(mesh.lamps.iter().map(|l| DVec3::from_array(l.foot.map(f64::from))))
            .chain(lamp_tops)
            .chain(mesh.trees.iter().flat_map(|t| {
                let foot = DVec3::from_array(t.foot.map(f64::from));
                [foot, foot + normal * f64::from(t.height)]
            }))
        {
            low = low.min(p);
            high = high.max(p);
        }
        let centre = (low + high) * 0.5;
        // A lamp's pool of light reaches POOL_REACH of its heights around its foot.
        let pools =
            mesh.lamps.iter().map(|l| vfs_render::POOL_REACH * f64::from(l.height)).fold(0.0, f64::max);
        // And a tree's crown spreads round its trunk.
        let crowns = mesh.trees.iter().map(|t| f64::from(t.radius)).fold(0.0, f64::max);
        mesh.bounds = (mesh.centre + centre, centre.distance(high) + pools.max(crowns));
    }
    mesh.stamp = SurfaceStamp::new(surface, targets);
    mesh.build_micros = started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
    Ok(mesh)
}
