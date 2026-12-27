use crate::*;
use crate::{
    airside::{Airside, FoundBuildings, airside},
    lamps::place_lamps,
    roads::{Bridge, DECK_DEPTH_M, DECK_LIFT_M, DECK_RAISED_M, place_roads},
    trees::place_trees,
};
use bytemuck::{Pod, Zeroable};
use foldhash::fast::RandomState;
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use vfs_core::{
    geodesy::{WGS84_A, to_ecef},
    types::{TerrainQuality, TerrainSampler},
};
use vfs_world::{
    SurfaceSnapshot,
    stream::ancestor,
    tiles::{CONTACT_ZOOM, TileKey, inverse_mercator_v},
    vector::{
        Building, FAR_SEA_ZOOM, Geometry, Point, Polygon, VECTOR_ZOOM, VectorFeature, VectorTile, Water,
    },
};

/// What a vertex's surface is, in the fourth component of its normal: a building's 0 or less
/// (`storeys`).
pub const BUILDING: i8 = 0;
pub const WATER: i8 = 127;
/// Surf: a strip of the sea along its shore, drawn with the water (the shader's `surf`).
pub const SURF: i8 = 126;
/// How far out from the shore the surf reaches, metres, and how far over the sea it lies. Estimates.
const SURF_WIDTH_M: f64 = 40.0;
const SURF_LIFT_M: f64 = 0.05;
/// Surf breaks where waves come in over open water. A shore is judged in pieces at most
/// `SURF_PIECE_M` long by a three-ray fan out into the water (straight out and ±30°): if the
/// median of the three rays meets another shore or a pier within `SURF_FETCH_M`, the piece is
/// sheltered and its strip is left out. The median shelters a narrow harbour's headwall or alcove
/// whose straight-out normal points down a long channel, while leaving an open beach its surf when
/// a single headland or pier lies off to one side. Estimates.
const SURF_FETCH_M: f64 = 300.0;
const SURF_PIECE_M: f64 = 100.0;
const SURF_FAN_COS: f64 = 0.866_025_403_784_438_6;
const SURF_FAN_SIN: f64 = 0.5;
/// How far past a piece of the sea's edge other water must lie for the edge to be no shore: the
/// sea's polygon and a river's or a basin's meet along a shared line, give or take the mapping.
const SURF_JOIN_M: f64 = 4.0;
/// Where along a piece of the sea's edge, metres out from it (into the water) and in (onto the
/// land), something for waves to break on must lie for it to have surf: a beach, sand or rock
/// mapped there (`breaker_rings`). A quay, a seawall, a wharf's face or riprap mapped as nothing
/// but the coastline gets none: the water meets a wall, and waves there come back off it. A beach
/// polygon often stops short of the coastline, or crosses it, so either side counts. Estimates.
const SURF_BREAKER_M: [f64; 4] = [5.0, -3.0, -12.0, -30.0];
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
/// Buildings cast into coarser sun cascades (`c1`, ~7 m texels, where the resolve lifts receivers
/// by `1.5 * texel` ≈ 11 m along their normal) only when they clear that lift by enough to leave a
/// readable shadow: towers and mid-rise blocks from `TALL_SHADOW_HEIGHT_M` up, or wide landmarks
/// (`BIG_BOX_M2`, 5 000 m² — airport terminals, convention halls, arenas) from
/// `BIG_BOX_SHADOW_HEIGHT_M` up. Every building, bridge and pier still casts into `c0`.
pub(crate) const TALL_SHADOW_HEIGHT_M: f64 = 20.0;
pub(crate) const BIG_BOX_SHADOW_HEIGHT_M: f64 = 12.0;
pub(crate) fn casts_coarse_shadow(height: f64, area_m2: f64) -> bool {
    height >= TALL_SHADOW_HEIGHT_M || (height >= BIG_BOX_SHADOW_HEIGHT_M && area_m2 >= BIG_BOX_M2)
}
/// A building's facade (scenery.wgsl's `FACADE_BAY` and `FACADE_PANE`): punched windows in a
/// masonry wall, ribbon windows along each storey, a curtain wall all glass but its mullions and
/// slab edges, and sparse windows for houses, sheds and big boxes. The tiles say nothing of it, so
/// it goes by height: towers from `CURTAIN_HEIGHT_M` are mostly curtain walls, the rest ribbon
/// windows; blocks from `RIBBON_HEIGHT_M` sometimes ribbon windows (offices), mostly punched;
/// houses and big boxes sparse. Boston's downtown towers are glass, its three-deckers and brick
/// blocks punched. Estimates.
pub(crate) const PUNCHED: u8 = 0;
pub(crate) const RIBBON: u8 = 1;
pub(crate) const CURTAIN: u8 = 2;
pub(crate) const SPARSE: u8 = 3;
const CURTAIN_HEIGHT_M: f64 = 45.0;
const CURTAIN_SHARE: f64 = 0.8;
const RIBBON_HEIGHT_M: f64 = 20.0;
const RIBBON_SHARE: f64 = 0.3;
pub(crate) fn facade(height: f64, footprint_m2: f64, house: bool, seed: u64) -> u8 {
    let pick = unit_hash(seed, 7);
    if house || height <= HOUSE_HEIGHT_M || (footprint_m2 > BIG_BOX_M2 && height <= BIG_BOX_HEIGHT_M) {
        SPARSE
    } else if height >= CURTAIN_HEIGHT_M {
        if pick < CURTAIN_SHARE { CURTAIN } else { RIBBON }
    } else if height >= RIBBON_HEIGHT_M && pick < RIBBON_SHARE {
        RIBBON
    } else {
        PUNCHED
    }
}
/// A terminal's share of the night windows' full light: halls lit all night, behind glass. An
/// estimate.
const TERMINAL_WINDOWS: f32 = 1.0;
/// A hangar's ribbed metal where no colour is mapped: whites and greys, one of them blue. Its facade
/// is `SPARSE` with no share of light, which the shader draws without windows (`RIB_M`). Estimates.
const HANGAR_PALETTE: [[f32; 3]; 4] =
    [[0.55, 0.55, 0.54], [0.42, 0.43, 0.43], [0.30, 0.32, 0.34], [0.36, 0.41, 0.47]];
/// A building vertex's fourth albedo channel: its facade in the top two bits, the share of the
/// night windows' light in the six below.
fn facade_and_share(facade: u8, share: f32) -> f32 {
    (f32::from(facade) * 64.0 + (share.clamp(0.0, 1.0) * 63.0).round()) / 255.0
}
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
/// An L, six such corners, takes a cross-gabled roof: a main wing gabled as a house is and a side
/// wing at its pitch, its ridge lower, meeting the main roof in valleys (`pitched_roof` has the
/// cut). Roofing from `ROOF_PALETTE`: asphalt shingle greys and browns, red-brown, slate and painted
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

/// A building's storeys, metres, as the shader's `STOREY_M`, counted from its foundation: its
/// material, 0 to -99, holds where along the tile's up (`base`, metres from the tile's centre)
/// its foundation falls in a storey, in 49ths, and the shader starts its windows' storeys there.
/// From -50 down it also says the part stands on a raised base (`render_min_height`, a tower over
/// its podium, a bridge between buildings), whose lowest storey meets no street: it takes no
/// shopfronts (the shader's `panes`).
pub(crate) const STOREY_M: f64 = 3.2;
fn storeys(base: f64, raised: bool) -> i8 {
    let phase = ((base / STOREY_M).rem_euclid(1.0) * 49.0).round() as i8;
    -(phase + if raised { 50 } else { 0 })
}

/// A flat roof's roofing, hashed by building: white and light grey single-ply membranes (TPO,
/// PVC, weathered white), gravel ballast, mid grey, black rubber (EPDM) and tar and gravel,
/// linear albedos. A flat roof had been its walls' colour, a little darker, so a brick block
/// wore a brick-red roof; from the air, where a town is mostly roofs, it read as painted.
/// Estimates.
pub(crate) const FLAT_ROOF_PALETTE: [[f32; 3]; 6] = [
    [0.62, 0.62, 0.60],
    [0.42, 0.42, 0.40],
    [0.28, 0.27, 0.25],
    [0.18, 0.18, 0.17],
    [0.07, 0.07, 0.07],
    [0.09, 0.085, 0.08],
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

/// Roof dressing: a flat roof of `DRESSED_LEAST_M2` or more lies `PARAPET_M` under its building's
/// height, behind a parapet, the walls standing on past it. The parapet has no thickness: its inner
/// face, facing the roof in the walls' colour a little darker and with no windows, is culled from
/// outside, where the outer wall shows. A parapet of 0.76 m is the least the US building codes ask
/// where they ask for one; most stand nearer a metre. A building under three parapets tall has
/// none. Smaller roofs, which show less from the air, are left bare: a parapet takes two triangles
/// for every edge of the footprint, however small, and from 200 m² it had cost the scenery's GPU
/// budget (`MAX_RESIDENT_BYTES`) eight of the 77 tiles round KBOS it held. Estimates.
const PARAPET_M: f64 = 0.9;
const DRESSED_LEAST_M2: f64 = 1_000.0;

/// How much of a tile is built. Near the eye, all of it; past `FAR_DETAIL_M` (the pass chooses),
/// less of what a pixel can't show there, so the scenery's GPU budget holds the whole region:
/// round KBOS 87% of the triangles were in buildings under 6 m, houses, sheds and garages some
/// 20 triangles each, a pixel or two tall from 3 km. Far off, a house's pitched roof is a flat
/// one halfway up it, in its roofing's colour; a footprint under `FAR_LEAST_M2` isn't built; no
/// roof is dressed; and only main roads are kept, for their traffic at night, as the road decals
/// and side streets' traffic are drawn from tiles within 2.5 km alone (pass.rs's `ROAD_RANGE_M`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Detail {
    #[default]
    Near,
    Far,
}
/// The smallest footprint built far off: a garage or a shed, some 6 by 7 m. An estimate.
pub(crate) const FAR_LEAST_M2: f64 = 40.0;
/// Main roads, from tertiary up (roads.rs's ranks), are kept far off for their traffic.
const FAR_ROAD_RANK: u32 = 4;
/// A tile is built far off once its nearest point lies this far from the focus, give or take
/// `DETAIL_HYSTERESIS_M` either way of its detail now, so one on the line isn't built again and
/// again. Past the road decals' 2.5 km, so the side streets dropped aren't missed. Estimates.
pub(crate) const FAR_DETAIL_M: f64 = 3000.0;
const DETAIL_HYSTERESIS_M: f64 = 300.0;
/// The detail to build the tile at `key` at for a focus at `focus` (ECEF), from `now`, its detail
/// as last built, if any: far once its nearest point lies past `FAR_DETAIL_M`, crossing back only
/// `DETAIL_HYSTERESIS_M` past it. A far-sea tile has a builder of its own and no detail.
pub(crate) fn detail_for(key: TileKey, focus: DVec3, now: Option<Detail>) -> Detail {
    if key.z != 14 {
        return Detail::Near;
    }
    let centre = tile_centre(key);
    let corner = {
        let (lat, lon) = geo(key, DVec2::ZERO, 1);
        ecef(lat, lon, 0.0)
    };
    let nearest = centre.distance(focus) - centre.distance(corner);
    let line = match now {
        Some(Detail::Far) => FAR_DETAIL_M - DETAIL_HYSTERESIS_M,
        Some(Detail::Near) => FAR_DETAIL_M + DETAIL_HYSTERESIS_M,
        None => FAR_DETAIL_M,
    };
    if nearest > line { Detail::Far } else { Detail::Near }
}
const PARAPET_SHADE: f32 = 0.85;
/// Rooftop plant on every dressed roof, the air handlers, condensers and
/// fans of a building's heating and cooling: one box for each `PLANT_EACH_M2` of roof, up to
/// `PLANT_MOST`, each `PLANT_SIZE_M` across either way and `PLANT_HEIGHT_M` tall, along the
/// footprint's longest side, `PLANT_MARGIN_M` inside its edges and from one another, galvanised or
/// painted grey. A building from `OVERRUN_HEIGHT_M` up has its lifts' overrun and stair as well, a
/// bigger box in its walls' colour. Plant stands only wholly inside its tile, so a building across
/// two tiles never has half a box. Estimates.
const PLANT_EACH_M2: f64 = 1_000.0;
const PLANT_MOST: usize = 6;
const PLANT_SIZE_M: (f64, f64) = (2.0, 5.0);
const PLANT_HEIGHT_M: (f64, f64) = (1.2, 2.5);
const PLANT_MARGIN_M: f64 = 2.0;
const PLANT_ALBEDO: [f32; 3] = [0.42, 0.43, 0.43];
const OVERRUN_HEIGHT_M: f64 = 30.0;
/// Along the footprint's longest side, across it, and up.
const OVERRUN_SIZE_M: [f64; 3] = [7.0, 5.0, 3.5];
/// Places tried for each box before it is given up.
const PLANT_TRIES: u64 = 6;
/// A box's triangles: its top, its four sides and its bottom, so it is closed.
const BOX_TRIANGLES: usize = 12;
/// What roof dressing may bring a tile to: its footprints' own triangles, estimated at 3.5 a
/// vertex (two of wall, about one of roof and some to spare for pitched roofs), and then the
/// biggest roofs' dressing while it fits, short of `MAX_TILE_TRIANGLES` by room for the water,
/// bridges and piers that follow the buildings. Downtown Boston's densest tile is 104 000
/// triangles before any dressing.
const DRESSED_TRIANGLES: usize = BUILDING_TRIANGLES;
/// What a tile's buildings may keep of it: short of `MAX_TILE_TRIANGLES` by room for the water,
/// bridges and piers that follow them (docs/design/m8-full-tiles.md).
const BUILDING_TRIANGLES: usize = MAX_TILE_TRIANGLES - 8_192;
/// How many tiles' worth of triangles, corners and checks a tile's buildings may take before the
/// smallest are dropped: the fullest tile seen needs twice the triangles.
const BUILT_TILES: usize = 4;

/// One face of a pitched roof: three points in the tile's units with their heights above the
/// foundation, metres, and a point on the eaves' level inside the wing it covers, which it faces
/// away from. An end face closes a wing's end, an upright gable on a gable roof.
struct RoofFace {
    points: [(DVec2, f64); 3],
    inside: DVec2,
    end: bool,
}

/// A house's pitched roof: the eaves' height above the foundation, metres, its faces, its outline
/// for the walls (the footprint, in the tile's units, with any face corner on its sides) and its
/// roofing.
struct Pitched {
    eave: f64,
    faces: Vec<RoofFace>,
    outline: Vec<DVec2>,
    colour: [f32; 3],
}

/// A stable hash of `seed` and `salt`: SplitMix64's step and finalizer.
fn mixed(seed: u64, salt: u64) -> u64 {
    let mut h = seed.wrapping_add((salt + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

/// `mixed`, 0 to 1.
fn unit_hash(seed: u64, salt: u64) -> f64 {
    (mixed(seed, salt) >> 11) as f64 / (1_u64 << 53) as f64
}

/// How near a tile's edge a building's corner lies for the tile beyond to have it too, in 4096ths of a
/// tile: both carry a building 64 past their edges and cut it off there.
const SHARED_UNITS: i64 = 60;
/// How closely the middle of a building's cut is told where it has no such corner, in the same units.
const CUT_UNITS: i64 = 64;

/// The number a building goes by for its looks where an edge of its tile cuts it, the same in the tile
/// beyond: from the corner farthest west (then north) of those near every edge that cuts it, by its place
/// on the whole map. Its feature's id and its place in it are each tile's own
/// (docs/design/m8-cut-buildings.md).
pub(crate) fn cut_seed(key: TileKey, exterior: &[Point], extent: u32) -> Option<u64> {
    let e = i64::from(extent);
    let origin = [i64::from(key.x) * e, i64::from(key.y) * e];
    let place = |p: &Point| [origin[0] + i64::from(p.x), origin[1] + i64::from(p.y)];
    let past = |axis: usize, line: i64| move |p: &Point| place(p)[axis] >= line;
    let lines: Vec<(usize, i64)> = [(0, 0), (0, e), (1, 0), (1, e)]
        .map(|(axis, side)| (axis, origin[axis] + side))
        .into_iter()
        .filter(|&(axis, line)| {
            exterior.iter().any(past(axis, line)) && !exterior.iter().all(past(axis, line))
        })
        .collect();
    let &(axis, line) = lines.first()?;
    // The map's east edge is its west one.
    let round = |x: i64| x.rem_euclid(e << key.z) as u64;
    let near =
        |p: &[i64; 2]| lines.iter().all(|&(axis, line)| (p[axis] - line).abs() * 4096 < SHARED_UNITS * e);
    if let Some([x, y]) = exterior.iter().map(place).filter(near).min() {
        return Some(mixed(mixed(round(x), 0) ^ y as u64, 1));
    }
    let (mut first, mut last) = (f64::INFINITY, f64::NEG_INFINITY);
    for (p, q) in exterior.iter().zip(exterior.iter().cycle().skip(1)) {
        let (p, q) = (place(p), place(q));
        if (p[axis] >= line) != (q[axis] >= line) {
            let t = (line - p[axis]) as f64 / (q[axis] - p[axis]) as f64;
            let at = p[1 - axis] as f64 + t * (q[1 - axis] - p[1 - axis]) as f64;
            (first, last) = (first.min(at), last.max(at));
        }
    }
    let middle = ((first + last) / 2.0 * 4096.0 / (CUT_UNITS * e) as f64).floor() as i64;
    let line = if axis == 0 { round(line) } else { line as u64 };
    Some(mixed(mixed(line, 2 + axis as u64) ^ middle as u64, 1))
}

/// A four-cornered wing turned to start along a long side, with its length and width.
fn wing(c: [DVec2; 4]) -> ([DVec2; 4], f64, f64) {
    let long = |i: usize| c[i].distance(c[(i + 1) % 4]) + c[(i + 2) % 4].distance(c[(i + 3) % 4]);
    let k = if long(0) >= long(1) { 0 } else { 1 };
    let c = [0, 1, 2, 3].map(|i| c[(i + k) % 4]);
    let length = (c[0].distance(c[1]) + c[2].distance(c[3])) / 2.0;
    let width = (c[1].distance(c[2]) + c[3].distance(c[0])) / 2.0;
    (c, length, width)
}

/// The faces of a wing `c` (starting along a long side) roofed from its eaves up to a ridge
/// between `ends`, over the first and the second short side: the long sides' slopes and the ends.
fn wing_faces(faces: &mut Vec<RoofFace>, c: [DVec2; 4], eave: f64, ridge: f64, ends: [DVec2; 2]) {
    let inside = c.iter().sum::<DVec2>() / 4.0;
    let [e0, e1, e2, e3] = c.map(|p| (p, eave));
    let [r0, r1] = ends.map(|p| (p, ridge));
    for (points, end) in [
        ([e0, e1, r1], false),
        ([e0, r1, r0], false),
        ([e2, e3, r0], false),
        ([e2, r0, r1], false),
        ([e3, e0, r0], true),
        ([e1, e2, r1], true),
    ] {
        faces.push(RoofFace { points, inside, end });
    }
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
    if rings.len() != 1 || minimum > 0.0 {
        return None;
    }
    if area_m2 > ROOF_MAX_AREA_M2 || height > ROOF_MAX_HEIGHT_M {
        return None;
    }
    let ring: Vec<DVec2> = rings[0].iter().map(|p| DVec2::new(p.x.into(), p.y.into())).collect();
    let n = ring.len();
    if n != 4 && n != 6 {
        return None;
    }
    let at = |i: usize| ring[i % n];
    for i in 0..n {
        let (a, b) = ((at(i + n - 1) - at(i)).normalize(), (at(i + 1) - at(i)).normalize());
        if !a.is_finite() || !b.is_finite() || a.dot(b).abs() > ROOF_SQUARE_COS {
            return None;
        }
    }
    let pitch = (ROOF_PITCH_DEG.0 + (ROOF_PITCH_DEG.1 - ROOF_PITCH_DEG.0) * unit_hash(seed, 1)).to_radians();
    // The rise over a wing `width` tile units across, flatter where the height leaves no room.
    let rise = |width: f64| (width * scale / 2.0 * pitch.tan()).min(height - EAVE_LEAST_M);
    let colour = ROOF_PALETTE[(unit_hash(seed, 3) * ROOF_PALETTE.len() as f64) as usize % ROOF_PALETTE.len()];
    if n == 4 {
        let (c, length, width) = wing([0, 1, 2, 3].map(at));
        if length > ROOF_LONGEST * width || rise(width) < RISE_LEAST_M {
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
        let eave = height - rise(width);
        let mut faces = Vec::with_capacity(6);
        wing_faces(&mut faces, c, eave, height, [first, second]);
        return Some(Pitched { eave, faces, outline: ring, colour });
    }
    // An L: five corners turning with the ring and one, the inner corner, against it.
    let winding: f64 = (0..n).map(|i| at(i).perp_dot(at(i + 1))).sum();
    let inner: Vec<usize> =
        (0..n).filter(|&i| (at(i) - at(i + n - 1)).perp_dot(at(i + 1) - at(i)) * winding < 0.0).collect();
    let [r] = inner[..] else {
        return None;
    };
    // A cut from the inner corner along either side that meets it, on across to the far side,
    // leaves the main wing, a strip the L's whole length, and the side wing, its end the cut. The
    // main wing, the larger of the two cuts', is roofed as a house is, with gables; the side wing's
    // ridge runs from the gable over its far end to the cut. Where the cut is along the main wing's
    // eaves, the side wing, never the wider, has the lower ridge, which runs on into the main roof
    // until its slopes meet the main roof's in two valleys; across the main wing's end, it abuts it.
    let mut best: Option<(f64, Pitched)> = None;
    for reversed in [false, true] {
        let w = |i: usize| if reversed { at(r + n - i) } else { at(r + i) };
        let (d, e) = (w(0) - w(5), w(3) - w(2));
        let across = d.perp_dot(e);
        if across.abs() < 1e-9 {
            continue;
        }
        let (t, u) = ((w(2) - w(0)).perp_dot(e) / across, (w(2) - w(0)).perp_dot(d) / across);
        if t <= 0.0 || u <= 0.0 || u >= 1.0 {
            continue;
        }
        let cut = w(2) + e * u;
        let main = [cut, w(3), w(4), w(5)];
        let (c, length, width) = wing(main);
        // The cut lies along the main wing's last side, from its last corner to its first: one of
        // its long sides if the turned wing starts on its second side.
        let along_eaves = c[0] == main[1];
        let side = w(0).distance(cut);
        if length > ROOF_LONGEST * width || (along_eaves && side > width) || rise(width) < RISE_LEAST_M {
            continue;
        }
        let area =
            main.iter().zip(main.iter().cycle().skip(1)).map(|(a, b)| a.perp_dot(*b)).sum::<f64>().abs();
        if best.as_ref().is_some_and(|(a, _)| *a >= area) {
            continue;
        }
        let eave = height - rise(width);
        let (r0, r1) = ((c[3] + c[0]) / 2.0, (c[1] + c[2]) / 2.0);
        let mut faces = Vec::with_capacity(16);
        wing_faces(&mut faces, c, eave, height, [r0, r1]);
        // The side wing at the main one's pitch: its ridge stands as far above the eaves as the
        // main roof does that far in from them.
        let ridge = eave + rise(width) * side / width;
        let (far, near) = ((w(1) + w(2)) / 2.0, (w(0) + cut) / 2.0);
        let mut into = (cut - w(0)).perp().normalize();
        if into.dot(main.iter().sum::<DVec2>() / 4.0 - near) < 0.0 {
            into = -into;
        }
        let k = (if along_eaves { near + into * side / 2.0 } else { near }, ridge);
        // The main roof's face over the cut, a slope or the end, is open where the side wing's
        // roof meets it: a fan from the side wing's ridge's end around the face's corners from
        // the cut's far end to the inner corner.
        let [e0, _, e2, e3] = c.map(|p| (p, eave));
        let (r0, r1) = ((r0, height), (r1, height));
        let main_inside = faces[0].inside;
        let around = if along_eaves {
            faces.drain(2..4);
            // As wide as the main wing, the side wing's ridge meets the main one, splitting the
            // far slope's triangle there, and the fan's triangle along the ridge has no area.
            if side >= width * (1.0 - 1e-9) {
                let split = [[e0, r1, k], [e0, k, r0]].map(|points| RoofFace {
                    points,
                    inside: main_inside,
                    end: false,
                });
                faces.splice(1..2, split);
            }
            vec![e3, r0, r1, e2, (w(0), eave)]
        } else {
            // Off the end, the side wing is flush with a long side, from the cut's far end, and
            // its slope there runs on from the main one, the same eaves at the same pitch: its
            // ridge ends on the main gable's edge, where the main slope's triangle splits.
            faces.remove(4);
            let split =
                [[e0, r1, k], [k, r1, r0]].map(|points| RoofFace { points, inside: main_inside, end: false });
            faces.splice(1..2, split);
            vec![r0, e3, (w(0), eave)]
        };
        for pair in around.windows(2) {
            faces.push(RoofFace { points: [k, pair[0], pair[1]], inside: main_inside, end: !along_eaves });
        }
        let inside = (w(0) + w(1) + w(2) + cut) / 4.0;
        let (a, b, f) = ((w(1), eave), (w(2), eave), (far, ridge));
        for (points, end) in [
            ([a, (w(0), eave), k], false),
            ([a, k, f], false),
            ([(cut, eave), b, f], false),
            ([(cut, eave), f, k], false),
            ([a, b, f], true),
        ] {
            faces.push(RoofFace { points, inside, end });
        }
        // The cut's far end splits the wall it meets, between `w(2)` and `w(3)`.
        let mut outline = ring.clone();
        outline.insert(if reversed { (r + n - 3) % n } else { (r + 2) % n } + 1, cut);
        best = Some((area, Pitched { eave, faces, outline, colour }));
    }
    best.map(|(_, pitched)| pitched)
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
    /// The share of the night windows' full light its wall gives off, by the building's height,
    /// in the albedo's fourth component's low six bits. For water, that whole component: how far
    /// the wind runs over it as a share of the open sea's, for its whitecaps; water gives off no
    /// window light.
    pub fn windows(&self) -> f32 {
        if self.material() <= BUILDING {
            f32::from(self.albedo[3] % 64) / 63.0
        } else {
            f32::from(self.albedo[3]) / 255.0
        }
    }
    /// Where a building's foundation falls in a storey, 0 to 1, and whether the part stands on a
    /// raised base, from its material as the shader decodes it (`storeys`); for water, none.
    pub fn storey_phase(&self) -> (f64, bool) {
        if self.material() > BUILDING {
            return (0.0, false);
        }
        let v = (f64::from(self.material()) / 127.0 * -127.0).round();
        let raised = v >= 49.5;
        ((v - if raised { 50.0 } else { 0.0 }) / 49.0, raised)
    }
    /// A building's facade, in the albedo's fourth component's top two bits (`facade`).
    pub fn facade(&self) -> u8 {
        if self.material() <= BUILDING { self.albedo[3] / 64 } else { 0 }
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
    /// Its rooftop plant's.
    pub plant_triangles: usize,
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
    /// Shore edges of the sea given surf, and pieces of shore left without as sheltered.
    pub surf: usize,
    pub sheltered: usize,
    /// Pieces of the sea's edge left without surf as other water carries on past them: where the
    /// sea meets a river, a basin or a lake mapped as its own polygon, which is no shore.
    pub joined: usize,
    /// Pieces of the sea's shore left without surf as nothing is mapped at the water's edge for
    /// waves to break on, no beach, sand or rock: a quay, a seawall or a wharf's face.
    pub quays: usize,
    /// Building polygons given a pitched roof.
    pub pitched: usize,
    /// Pieces of bridges' decks laid (roads.rs's `bridges`).
    pub decks: usize,
    /// Piers and wharves laid over the water (`piers`).
    pub piers: usize,
    /// Flat roofs dressed with a parapet, and the boxes of plant on them.
    pub parapets: usize,
    pub plant: usize,
    /// Building polygons too small to build far off (`Detail::Far`).
    pub far_skipped: usize,
}
#[derive(Debug)]
pub struct BuildingMesh {
    pub key: TileKey,
    /// How much of the tile was built.
    pub detail: Detail,
    pub generation: String,
    pub content_hash: String,
    pub centre: DVec3,
    /// Height of `centre` above mean sea level, metres (`-geoid` at the tile centre, since
    /// `centre` sits on the WGS84 ellipsoid at height 0). Adding a tree's foot along the tile
    /// zenith recovers the tree's MSL height without tile rebuilds.
    pub centre_msl: f32,
    /// Conservative ECEF bounding sphere, computed by the CPU worker.
    pub bounds: (DVec3, f64),
    pub vertices: Vec<BuildingVertex>,
    pub indices: BuildingIndices,
    /// Elements before this are tall buildings (cast into coarser cascades too); from it to
    /// `water_first` are lower buildings, bridges and piers.
    pub low_first: usize,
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
    /// Road surfaces, laid as decals on the ground, minor roads first.
    pub roads: Vec<RoadSegment>,
    pub road_stats: RoadStats,
    pub stamp: SurfaceStamp,
    /// The neighbouring tiles its bridges' decks and its sea's surf looked to, there or not: the
    /// tile is to be built again when one of them arrives or changes.
    pub neighbours: Vec<TileKey>,
    /// Its airport buildings as they were told from the tiles at hand: the tile is to be built again when
    /// its neighbours tell them otherwise.
    pub(crate) airside: FoundBuildings,
    /// Its drawn water, surf left out, for the terrain to hold its ground under
    /// (vfs-world's `water_floors`).
    pub floors: Vec<vfs_world::water_floors::FloorTriangle>,
    /// The most triangles it may take at this point of its building.
    pub(crate) room: usize,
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
            + self.roads.len() * size_of::<RoadSegment>()
    }
    pub fn bytes(&self) -> usize {
        self.vertices.capacity() * size_of::<BuildingVertex>()
            + self.indices.capacity_bytes()
            + self.parts.capacity() * size_of::<BuildingPart>()
            + self.lamps.capacity() * size_of::<StreetLamp>()
            + self.trees.capacity() * size_of::<Tree>()
            + self.roads.capacity() * size_of::<RoadSegment>()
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
    fn new(surface: &SurfaceSnapshot, targets: Dependencies) -> Self {
        // A point's height is the finest raster present over it, sampled bilinearly, its texels
        // past that raster's edges taken from its neighbours at its zoom where they are present
        // (`SurfaceSnapshot::dem_height`). So each contact tile under a sampled point depends on
        // its rasters from its own down to the first present, absent ones included as a finer one
        // arriving takes over, and on that raster's eight neighbours. Coarser rasters can't change
        // it while that one stands. Recording every ancestor of every tile round each point, as
        // this did, rebuilt tiles on their own final ground each time a coarse raster arrived.
        let mut keys = BTreeSet::new();
        for c in targets.centres {
            let anchor =
                (0..=c.z).rev().find(|&z| surface.tiles().contains_key(&ancestor(c, z))).unwrap_or(0);
            keys.extend((anchor..=c.z).map(|z| ancestor(c, z)));
            let (a, n) = (ancestor(c, anchor), 1_i64 << anchor);
            for dy in -1..=1 {
                let y = i64::from(a.y) + dy;
                if !(0..n).contains(&y) {
                    continue;
                }
                for dx in -1..=1 {
                    keys.insert(TileKey {
                        z: anchor,
                        x: (i64::from(a.x) + dx).rem_euclid(n) as u32,
                        y: y as u32,
                    });
                }
            }
        }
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
/// The contact-zoom elevation tile under point `p` of tile `key`. A point a unit or more inside a
/// contact-zoom tile is on that tile (the round trip through latitude and longitude errs by some
/// 1e-15 of a tile's 1/4096 unit; `points_inside_a_tile_are_on_its_contact_tile`), so only points
/// near or past its edges take the trigonometry.
pub(crate) fn contact_tile(key: TileKey, p: Point, extent: u32) -> Option<TileKey> {
    let inside = |c: i32| c >= 1 && i64::from(c) < i64::from(extent) - 1;
    if key.z == CONTACT_ZOOM && inside(p.x) && inside(p.y) {
        return Some(key);
    }
    let (lat, lon) = geo(key, DVec2::new(f64::from(p.x), f64::from(p.y)), extent);
    TileKey::at(lat, lon, CONTACT_ZOOM).ok()
}
/// The contact-zoom tiles under the points a tile's scenery samples the ground at
/// (`SurfaceStamp::new` works out which rasters they stand on).
#[derive(Debug, Default)]
pub(crate) struct Dependencies {
    centres: BTreeSet<TileKey>,
}
pub(crate) fn dependency_keys(key: TileKey, p: Point, extent: u32, targets: &mut Dependencies) {
    if let Some(k) = contact_tile(key, p, extent) {
        targets.centres.insert(k);
    }
}
/// [`dependency_keys`] for a point anywhere in or about tile `key`, not on its grid: exact where
/// rounding it to the grid could carry it across a contact tile's edge (Antigravity's review), and
/// as cheap a unit or more inside one.
pub(crate) fn dependency_near(key: TileKey, at: DVec2, extent: u32, targets: &mut Dependencies) {
    if let Some(k) = contact_tile_near(key, at, extent) {
        targets.centres.insert(k);
    }
}
/// [`contact_tile`] for a point off the grid.
pub(crate) fn contact_tile_near(key: TileKey, at: DVec2, extent: u32) -> Option<TileKey> {
    let inside = |c: f64| c >= 1.0 && c < f64::from(extent) - 1.0;
    if key.z == CONTACT_ZOOM && inside(at.x) && inside(at.y) {
        return Some(key);
    }
    let (lat, lon) = geo(key, at, extent);
    TileKey::at(lat, lon, CONTACT_ZOOM).ok()
}
/// [`dependency_keys`] for a point given by latitude and longitude.
pub(crate) fn dependency_at(lat: f64, lon: f64, targets: &mut Dependencies) {
    if let Ok(k) = TileKey::at(lat, lon, CONTACT_ZOOM) {
        targets.centres.insert(k);
    }
}
/// The lowest ground at `ll` (where it is `here` metres above mean sea level) and at eight points
/// [`RIVER_REACH_M`] around it, but never under the sea's level: a river can't lie below the sea it
/// runs into, and one that low by a coast is tidal, at the sea's level. Near the sea the lowest
/// ground found is often the sea floor (the elevation's bathymetry), metres down, and a river's
/// surface would sag to it where it meets the sea. (Rivers in polders, under the sea's level
/// inland, would stand too high; none lie in the regions here.) The points are placed by
/// latitude and longitude, so neighbouring tiles find the same height for a vertex they share.
fn lowest_near(
    surface: &SurfaceSnapshot,
    (lat, lon): (f64, f64),
    here: f64,
    missing: &mut bool,
    targets: &mut Dependencies,
) -> f64 {
    let dlat = RIVER_REACH_M / WGS84_A;
    let dlon = dlat / lat.cos().max(1e-6);
    (0..8)
        .fold(here, |low, i| {
            let (s, c) = (f64::from(i) * std::f64::consts::FRAC_PI_4).sin_cos();
            let (lat, lon) = (lat + dlat * s, lon + dlon * c);
            dependency_at(lat, lon, targets);
            let sample = surface.sample_height(lat, lon);
            *missing |= sample.quality == TerrainQuality::Stale;
            low.min(sample.height_msl)
        })
        .max(SEA_LEVEL_M)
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
fn clean(r: &[Point], positive: bool, most: usize) -> Result<Vec<Point>> {
    if r.len() < 3 || r.len() > most {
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
/// Whether segments `a`-`b` and `c`-`d`, of different rings, meet only at an end they share: a hole
/// touching the exterior or another hole at one vertex, as a simplified coast's islands do.
pub(crate) fn touch_at_end(a: Point, b: Point, c: Point, d: Point) -> bool {
    let (p, u, v) = if a == c {
        (a, b, d)
    } else if a == d {
        (a, b, c)
    } else if b == c {
        (b, a, d)
    } else if b == d {
        (b, a, c)
    } else {
        return false;
    };
    // In i128, as `cross` is: the differences reach 2^32, their products 2^64.
    let (ux, uy) = (i128::from(u.x) - i128::from(p.x), i128::from(u.y) - i128::from(p.y));
    let (vx, vy) = (i128::from(v.x) - i128::from(p.x), i128::from(v.y) - i128::from(p.y));
    // Not along one line, or along it but away from each other: they share the end alone.
    ux * vy - uy * vx != 0 || ux * vx + uy * vy < 0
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
    /// The most vertices one polygon may have, its holes' too.
    polygon: usize,
    /// Whether rings may touch one another at a vertex they share (`touch_at_end`).
    touching: bool,
}
impl Budget {
    /// A z14 tile's.
    fn tile() -> Self {
        Self {
            vertices: MAX_TILE_FOOTPRINT_VERTICES,
            tests: MAX_TOPOLOGY_TESTS,
            polygon: MAX_POLYGON_VERTICES,
            touching: false,
        }
    }
    /// A z14 tile's buildings', which are all built before the smallest are dropped.
    fn buildings() -> Self {
        let tile = Self::tile();
        Self { vertices: BUILT_TILES * tile.vertices, tests: BUILT_TILES * tile.tests, ..tile }
    }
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
    if n > budget.polygon {
        return Err(SceneryError::Limit("polygon vertices"));
    }
    budget.vertices = budget.vertices.checked_sub(n).ok_or(SceneryError::Limit("tile footprint vertices"))?;
    let mut rings = vec![clean(&p.exterior, true, budget.polygon)?];
    for hole in &p.holes {
        rings.push(clean(hole, false, budget.polygon)?);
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
            if intersects(a, b, c, d) && !(budget.touching && r != s && touch_at_end(a, b, c, d)) {
                return Err(SceneryError::Invalid("intersecting rings"));
            }
        }
    }
    // Which rings each vertex is on, where rings may touch: a vertex two share lies on both, so
    // its place inside or out is on the line and says nothing.
    let mut on_rings: BTreeMap<(i32, i32), usize> = BTreeMap::new();
    if budget.touching && rings.len() > 1 {
        let n: usize = rings.iter().map(Vec::len).sum();
        budget.test(n)?;
        for ring in &rings {
            for p in ring.iter().map(|p| (p.x, p.y)).collect::<BTreeSet<_>>() {
                *on_rings.entry(p).or_default() += 1;
            }
        }
    }
    for h in 1..rings.len() {
        // Rings that don't touch can't cross either, so one vertex places the whole hole. Rings
        // that touch could cross through a vertex they share, which the segment test can't see,
        // so every vertex of the hole's own is placed.
        let own: Vec<Point> = if budget.touching {
            rings[h].iter().copied().filter(|p| on_rings.get(&(p.x, p.y)) == Some(&1)).collect()
        } else {
            vec![rings[h][0]]
        };
        if own.is_empty() {
            return Err(SceneryError::Invalid("hole without a vertex of its own"));
        }
        for p in own {
            let p = DVec2::new(p.x.into(), p.y.into());
            budget.test(rings[0].len())?;
            if !contains(&rings[0], p) {
                return Err(SceneryError::Invalid("hole outside exterior"));
            }
            for (other, ring) in rings.iter().enumerate().skip(1) {
                if other != h {
                    budget.test(ring.len())?;
                    if contains(ring, p) {
                        return Err(SceneryError::Invalid("nested holes"));
                    }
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
    // Rings that touch share a vertex earcut merges, and one in line with two others can be left
    // out, so the count is fewer; the area and the triangles' places below still hold them to the
    // polygon.
    if triangles.len() % 3 != 0
        || (!budget.touching && triangles.len() / 3 != points.len() + 2 * holes.len() - 2)
    {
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
    // The shader takes a triangle's first vertex as where its wall stands from (`base`), and a
    // wall's triangles start at its foot (a wall is cut to the tile before it is split, so its
    // triangles keep their foot corners); where clipping reshaped one, a gable's, its lowest point
    // leads.
    if polygon.len() != 3 || polygon.iter().zip(&tri).any(|(a, b)| a.xy != b.xy) {
        let up = mesh.centre.normalize();
        let lowest = (0..polygon.len())
            .min_by(|&a, &b| polygon[a].world.dot(up).total_cmp(&polygon[b].world.dot(up)))
            .unwrap_or(0);
        polygon.rotate_left(lowest);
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
        if mesh.vertices.len() / 3 >= mesh.room {
            return Err(SceneryError::Limit("tile triangles"));
        }
        for v in t {
            let position = (v.world - mesh.centre).as_vec3();
            if !position.is_finite() || !normal.is_finite() {
                return Err(SceneryError::Invalid("nonfinite mesh"));
            }
            mesh.vertices.push(BuildingVertex {
                position: position.to_array(),
                normal: packed_normal(normal, material),
                albedo: packed_albedo([colour[0], colour[1], colour[2], v.shade.unwrap_or(colour[3])]),
            });
        }
        count += 1;
    }
    Ok(count)
}
/// A vertex's normal in 127ths, with its surface's `material` after it.
fn packed_normal(normal: DVec3, material: i8) -> [i8; 4] {
    let n = normal.to_array().map(|c| (c * 127.0).round().clamp(-127.0, 127.0) as i8);
    [n[0], n[1], n[2], material]
}
fn packed_albedo(colour: [f32; 4]) -> [u8; 4] {
    colour.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
}
/// A water polygon's points, by their tile coordinates: where they are (latitude and longitude),
/// the geoid's height there over the ellipsoid, and the water's own level there.
type WaterSamples = BTreeMap<(i32, i32), ((f64, f64), f64, f64)>;

/// What shelters the sea's shores in `tile` from the waves, in its 4 096 units: every water
/// polygon's shores (its edges not cut by its tile's edge, which are open water) and every pier's
/// outline, in the tile and in each of its eight neighbours that the surf's fetch from the tile's
/// sea reaches into. Until 29 November only the sea polygon's own shores and the tile's piers
/// counted, so a sliver of a harbour at a tile's edge, whose far shores lie in the next tile, met
/// nothing and was given surf all round, as in the KBOS marina view's sheet of foam. The
/// neighbours looked to are added to `looked`, present or not, so the tile is built again when
/// one arrives or changes.
fn shelter_walls(
    tile: &VectorTile,
    neighbours: &[&VectorTile],
    looked: &mut Vec<TileKey>,
) -> Vec<(DVec2, DVec2)> {
    const EXTENT: f64 = 4096.0;
    let usable = |f: &&VectorFeature<Water>| {
        f.extent > 0
            && f.extent <= 1 << 20
            && f.attributes.intermittent != Some(true)
            && f.attributes.brunnel.as_deref() != Some("tunnel")
    };
    // One tile's walls, offset into `tile`'s units.
    let walls_of = |from: &VectorTile, offset: DVec2, walls: &mut Vec<(DVec2, DVec2)>| {
        for feature in from.water.iter().filter(usable) {
            let e = i64::from(feature.extent);
            let scale = EXTENT / feature.extent as f64;
            let cut = |u: i32, v: i32| u == v && (u <= 0 || i64::from(u) >= e);
            let Geometry::Polygons(polygons) = &feature.geometry else { continue };
            for ring in polygons.iter().flat_map(|p| std::iter::once(&p.exterior).chain(&p.holes)) {
                for (k, p) in ring.iter().enumerate() {
                    let q = &ring[(k + 1) % ring.len()];
                    if !(cut(p.x, q.x) || cut(p.y, q.y)) {
                        let point = |p: &Point| DVec2::new(p.x.into(), p.y.into()) * scale + offset;
                        walls.push((point(p), point(q)));
                    }
                }
            }
        }
        for pier in from.piers.iter().filter(|f| f.extent > 0 && f.extent <= 1 << 20) {
            let scale = EXTENT / f64::from(pier.extent);
            let Geometry::Polygons(polygons) = &pier.geometry else { continue };
            for ring in polygons.iter().map(|p| &p.exterior) {
                for (k, p) in ring.iter().enumerate() {
                    let q = &ring[(k + 1) % ring.len()];
                    let point = |p: &Point| DVec2::new(p.x.into(), p.y.into()) * scale + offset;
                    walls.push((point(p), point(q)));
                }
            }
        }
    };
    // The tile's sea, and how far the waves' fetch reaches past it. A tile without sea needs no
    // walls.
    let mut sea = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
    for feature in tile.water.iter().filter(usable).filter(|f| f.attributes.class.as_deref() == Some("ocean"))
    {
        let scale = EXTENT / feature.extent as f64;
        let Geometry::Polygons(polygons) = &feature.geometry else { continue };
        for p in polygons.iter().flat_map(|p| &p.exterior) {
            let at = DVec2::new(p.x.into(), p.y.into()) * scale;
            sea = (sea.0.min(at), sea.1.max(at));
        }
    }
    let mut walls = Vec::new();
    if sea.0.x > sea.1.x {
        return walls;
    }
    walls_of(tile, DVec2::ZERO, &mut walls);
    let reach = SURF_FETCH_M / crate::roads::unit_m(tile.key);
    let (low, high) = (sea.0 - DVec2::splat(reach), sea.1 + DVec2::splat(reach));
    let n = 1_i64 << tile.key.z;
    for dy in -1_i64..=1 {
        for dx in -1_i64..=1 {
            let y = i64::from(tile.key.y) + dy;
            if (dx, dy) == (0, 0) || !(0..n).contains(&y) {
                continue;
            }
            let offset = DVec2::new(dx as f64, dy as f64) * EXTENT;
            let (a, b) = (offset, offset + DVec2::splat(EXTENT));
            if a.x > high.x || b.x < low.x || a.y > high.y || b.y < low.y {
                continue;
            }
            let key =
                TileKey { z: tile.key.z, x: (i64::from(tile.key.x) + dx).rem_euclid(n) as u32, y: y as u32 };
            if !looked.contains(&key) {
                looked.push(key);
            }
            if let Some(other) = neighbours.iter().find(|t| t.key == key) {
                walls_of(other, offset, &mut walls);
            }
        }
    }
    walls
}

/// What lies round the sea in a tile, for its surf, in 4 096 units: what shelters its shores
/// ([`shelter_walls`]) and all the water drawn.
struct Surroundings<'a> {
    walls: &'a [(DVec2, DVec2)],
    water: &'a crate::roads::WaterRings,
    /// The beaches, sand and rock that waves break on ([`breaker_rings`]).
    breakers: &'a crate::roads::WaterRings,
}

/// `tile`'s beaches, sand and rock (the landcover layer's `sand` and `rock`), rings in 4 096 units,
/// where waves break and surf can show (`SURF_BREAKER_M`).
fn breaker_rings(tile: &VectorTile) -> crate::roads::WaterRings {
    tile.landcover
        .iter()
        .filter(|f| {
            f.extent > 0
                && f.extent <= 1 << 20
                && matches!(f.attributes.class.as_deref(), Some("sand") | Some("rock"))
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
/// The surf along the shore of the sea `polygon` (its points' samples in `samples`, its surface
/// `level` metres above mean sea level): along each edge of its rings, a strip `SURF_WIDTH_M` into
/// the water, `SURF_LIFT_M` over it, its fourth albedo channel the distance out as a share of the
/// width. Edges the tile's clipping made, along or past its sides, are not shores and get none.
/// The water lies on the side of each edge its exterior's winding says, for holes too, which wind
/// the other way. Sheltered shores get none (`SURF_FETCH_M`): `around`'s walls, the tile's and its
/// neighbours' shores and piers ([`shelter_walls`]), are what shelter them. Nor does a piece with
/// other water just past it (`SURF_JOIN_M`), where the sea meets a river or a basin, nor one with
/// no beach, sand or rock at its edge for waves to break on (`SURF_BREAKER_M`), a quay's.
fn surf(
    mesh: &mut BuildingMesh,
    key: TileKey,
    polygon: &Polygon,
    extent: u32,
    samples: &WaterSamples,
    level: f64,
    around: &Surroundings,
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
    // What shelters a shore, in this feature's units.
    let point = |p: &Point| DVec2::new(p.x.into(), p.y.into());
    let to_feature = e / 4096.0;
    let walls: Vec<(DVec2, DVec2)> =
        around.walls.iter().map(|&(a, b)| (a * to_feature, b * to_feature)).collect();
    // How far straight out from `o` along unit `d` the water meets a wall, units.
    let fetch = |o: DVec2, d: DVec2| {
        walls.iter().fold(f64::INFINITY, |nearest, &(a, b)| {
            let (ab, ao) = (b - a, o - a);
            let denominator = d.perp_dot(ab);
            if denominator.abs() < 1e-12 {
                return nearest;
            }
            let t = ab.perp_dot(ao) / denominator;
            let s = d.perp_dot(ao) / denominator;
            if t > 1e-3 && (0.0..=1.0).contains(&s) { nearest.min(t) } else { nearest }
        })
    };
    for ring in std::iter::once(&polygon.exterior).chain(&polygon.holes) {
        for (k, &p) in ring.iter().enumerate() {
            let q = ring[(k + 1) % ring.len()];
            if cut(p.x, q.x) || cut(p.y, q.y) {
                continue;
            }
            let (a, b2) = (point(&p), point(&q));
            let along = b2 - a;
            if along.length_squared() == 0.0 {
                continue;
            }
            let out = DVec2::new(-along.y, along.x).normalize() * fill;
            let side = DVec2::new(-out.y, out.x);
            let fan =
                [out, out * SURF_FAN_COS + side * SURF_FAN_SIN, out * SURF_FAN_COS - side * SURF_FAN_SIN];
            let inward = out * width;
            let (gp, gq) = (samples[&(p.x, p.y)].1, samples[&(q.x, q.y)].1);
            let pieces = ((along.length() * unit_m / SURF_PIECE_M).ceil() as usize).max(1);
            let mut drawn = 0;
            for i in 0..pieces {
                let (t0, t1) = (i as f64 / pieces as f64, (i + 1) as f64 / pieces as f64);
                let middle = a + along * ((t0 + t1) / 2.0);
                // No shore where other water carries on past the edge (the tile's water rings
                // are in 4 096 units).
                let beyond = (middle - out * (SURF_JOIN_M / unit_m)) * (4096.0 / e);
                if crate::roads::in_water(around.water, beyond) {
                    mesh.stats.joined += 1;
                    continue;
                }
                // Nothing for waves to break on: a quay's, a seawall's.
                let breaks = SURF_BREAKER_M.iter().any(|&m| {
                    crate::roads::in_water(around.breakers, (middle + out * (m / unit_m)) * (4096.0 / e))
                });
                if !breaks {
                    mesh.stats.quays += 1;
                    continue;
                }
                let origin = middle + out * 1e-2;
                let mut fetches = fan.map(|d| fetch(origin, d));
                fetches.sort_by(f64::total_cmp);
                if fetches[1] * unit_m < SURF_FETCH_M {
                    mesh.stats.sheltered += 1;
                    continue;
                }
                let (pa, pb) = (a + along * t0, a + along * t1);
                let (ga, gb) = (gp + (gq - gp) * t0, gp + (gq - gp) * t1);
                let quad =
                    [at(pa, ga, 0.0), at(pb, gb, 0.0), at(pb + inward, gb, 1.0), at(pa + inward, ga, 1.0)];
                drawn += emit(mesh, [quad[0], quad[1], quad[2]], up, [r, g, b, 0.0], extent, SURF)?
                    + emit(mesh, [quad[0], quad[2], quad[3]], up, [r, g, b, 0.0], extent, SURF)?;
            }
            mesh.stats.surf += usize::from(drawn > 0);
        }
    }
    Ok(())
}
/// Piers and wharves (the vector tiles' pier areas, vfs-world's `VectorTile::piers`): built out
/// over the water, whose polygons don't leave them out, so the scenery's water covered them as it
/// did the bridges. Each is a flat deck `PIER_DECK_M` over the higher of the ground's median
/// round its outline and the sea's drawn level (the elevation under a pier is mostly the water's,
/// flattened), its sides down to `PIER_FOOT_M` under the lowest ground round it, and by the coast
/// under the sea, into the water: weathered
/// timber and concrete, with no windows. Estimates.
const PIER_DECK_M: f64 = 1.5;
const PIER_FOOT_M: f64 = 1.0;
/// A pier whose lowest ground is within this of the sea's level is taken for one by the coast.
const PIER_COAST_M: f64 = 10.0;
const PIER_ALBEDO: [f32; 3] = [0.22, 0.20, 0.18];
fn piers(
    mesh: &mut BuildingMesh,
    tile: &VectorTile,
    surface: &SurfaceSnapshot,
    exclusions: &[ExclusionPolygon],
    normal: DVec3,
    budget: &mut Budget,
    targets: &mut Dependencies,
) {
    let colour = [PIER_ALBEDO[0], PIER_ALBEDO[1], PIER_ALBEDO[2], facade_and_share(0, 0.0)];
    for feature in &tile.piers {
        if feature.extent == 0 || feature.extent > 1 << 20 {
            mesh.stats.invalid += 1;
            continue;
        }
        let Geometry::Polygons(polygons) = &feature.geometry else { continue };
        for polygon in polygons {
            let first = mesh.vertices.len();
            let result = (|| -> Result<()> {
                let Topology { rings, points, triangles } = topology(polygon, budget)?;
                let bound = i64::from(feature.extent) * 16;
                if points.iter().any(|p| i64::from(p.x).abs() > bound || i64::from(p.y).abs() > bound) {
                    return Err(SceneryError::Limit("pier coordinates"));
                }
                let mut samples = BTreeMap::new();
                let mut grounds = Vec::with_capacity(points.len());
                let mut missing = false;
                for &p in &points {
                    dependency_keys(tile.key, p, feature.extent, targets);
                    let ll = geo(tile.key, DVec2::new(p.x.into(), p.y.into()), feature.extent);
                    let sample = surface.sample_height(ll.0, ll.1);
                    missing |= sample.quality == TerrainQuality::Stale;
                    samples.insert((p.x, p.y), (ll, sample.height_ellipsoid - sample.height_msl));
                    grounds.push(sample.height_msl);
                }
                if missing {
                    mesh.stats.missing_surface += 1;
                    return Ok(());
                }
                if samples.values().any(|(ll, _)| exclusions.iter().any(|mask| mask.contains(ll.0, ll.1))) {
                    return Ok(());
                }
                grounds.sort_by(f64::total_cmp);
                let middle = grounds[grounds.len() / 2];
                let sea = SEA_LEVEL_M + WATER_LIFT_M;
                // The sides reach a metre under the lowest ground round it, and under the sea's
                // drawn level by the coast, where the sea holds its ground under it, so they never
                // stop short over the water (Antigravity's review).
                let lowest = grounds[0];
                let foot = if lowest < sea + PIER_COAST_M { lowest.min(sea) } else { lowest } - PIER_FOOT_M;
                let deck = middle.max(sea) + PIER_DECK_M;
                let vertex = |p: Point, h: f64| {
                    let (ll, geoid) = samples[&(p.x, p.y)];
                    ClipVertex {
                        xy: DVec2::new(p.x.into(), p.y.into()),
                        world: ecef(ll.0, ll.1, h + geoid),
                        shade: None,
                    }
                };
                for t in triangles.as_chunks::<3>().0 {
                    let p = t.map(|i| points[i]);
                    emit(mesh, p.map(|p| vertex(p, deck)), normal, colour, feature.extent, BUILDING)?;
                }
                for ring in &rings {
                    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)).take(ring.len()) {
                        let (ba, bb, ta, tb) =
                            (vertex(*a, foot), vertex(*b, foot), vertex(*a, deck), vertex(*b, deck));
                        let side = normal.cross(bb.world - ba.world).normalize_or_zero();
                        emit(mesh, [ba, ta, bb], side, colour, feature.extent, BUILDING)?;
                        emit(mesh, [bb, ta, tb], side, colour, feature.extent, BUILDING)?;
                    }
                }
                Ok(())
            })();
            match result {
                Ok(()) => mesh.stats.piers += usize::from(mesh.vertices.len() > first),
                Err(e) => {
                    mesh.vertices.truncate(first);
                    if matches!(e, SceneryError::Limit(_)) {
                        mesh.stats.limited += 1;
                        if matches!(e, SceneryError::Limit("tile triangles")) {
                            return;
                        }
                    } else {
                        mesh.stats.invalid += 1;
                    }
                }
            }
        }
    }
}

/// A bridge deck's concrete, linear, and its window share: none, so no panes (scenery.wgsl).
const DECK_ALBEDO: [f32; 3] = [0.30, 0.29, 0.27];
/// Bridges' decks (roads.rs's `bridges`): along each run, a slab under its top, its half width
/// each side of the line, mitred at bends, `DECK_DEPTH_M` deep, where it stands over the ground by
/// more than `DECK_RAISED_M` at either end of a piece. Pieces inside an exclusion mask are left out.
/// A piece that fails is taken back out whole and counted, as a building is; once the tile's
/// triangles run out, no more pieces are laid, and what the tile already holds stays.
/// Returns how many pieces it laid; the pier lines' decks (`pier_lines`) are laid by it too, in
/// their own colour.
fn decks(
    mesh: &mut BuildingMesh,
    bridges: &[Bridge],
    exclusions: &[ExclusionPolygon],
    albedo: [f32; 3],
) -> usize {
    const EXTENT: u32 = 4096;
    let key = mesh.key;
    let colour = [albedo[0], albedo[1], albedo[2], facade_and_share(0, 0.0)];
    let mut laid = 0;
    for bridge in bridges {
        let p = &bridge.points;
        // Each point's way across the deck, its half width, mitred where the line bends.
        let across: Vec<DVec2> = (0..p.len())
            .map(|i| {
                let way = |a: usize, b: usize| (p[b].at - p[a].at).normalize_or_zero();
                let (before, after) =
                    ((i > 0).then(|| way(i - 1, i)), (i + 1 < p.len()).then(|| way(i, i + 1)));
                let along = match (before, after) {
                    (Some(a), Some(b)) => (a + b).try_normalize().unwrap_or(b),
                    (Some(d), None) | (None, Some(d)) => d,
                    (None, None) => DVec2::X,
                };
                let mitre = after.or(before).map_or(1.0, |d| 1.0 / along.dot(d).max(0.5));
                along.perp() * bridge.half * mitre
            })
            .collect();
        for i in 1..p.len() {
            let (a, b) = (p[i - 1], p[i]);
            if (a.msl - a.ground).max(b.msl - b.ground) <= DECK_LIFT_M + DECK_RAISED_M {
                continue;
            }
            let middle = geo(key, (a.at + b.at) / 2.0, EXTENT);
            if exclusions.iter().any(|mask| mask.contains(middle.0, middle.1)) {
                continue;
            }
            let corner = |point: &crate::roads::DeckPoint, side: DVec2, depth: f64| {
                let xy = point.at + side;
                let (lat, lon) = geo(key, xy, EXTENT);
                ClipVertex { xy, world: ecef(lat, lon, point.msl + point.geoid - depth), shade: None }
            };
            // Its corners, one side then the other, on top and underneath.
            let (wa, wb) = (across[i - 1], across[i]);
            let ring = |depth: f64| {
                [corner(&a, wa, depth), corner(&b, wb, depth), corner(&b, -wb, depth), corner(&a, -wa, depth)]
            };
            let (top, bottom) = (ring(0.0), ring(DECK_DEPTH_M));
            let upward = up(middle.0, middle.1);
            let side = ((top[0].world + top[1].world) - (top[2].world + top[3].world)).normalize_or_zero();
            let side = (side - upward * side.dot(upward)).normalize_or_zero();
            let faces = [
                ([top[0], top[1], top[2], top[3]], upward),
                ([bottom[0], bottom[1], bottom[2], bottom[3]], -upward),
                ([top[0], top[1], bottom[1], bottom[0]], side),
                ([top[3], top[2], bottom[2], bottom[3]], -side),
            ];
            let first = mesh.vertices.len();
            let drawn = faces.iter().try_fold(0, |drawn, (q, normal)| {
                Ok::<_, SceneryError>(
                    drawn
                        + emit(mesh, [q[0], q[1], q[2]], *normal, colour, EXTENT, BUILDING)?
                        + emit(mesh, [q[0], q[2], q[3]], *normal, colour, EXTENT, BUILDING)?,
                )
            });
            match drawn {
                Ok(drawn) => laid += usize::from(drawn > 0),
                Err(e) => {
                    mesh.vertices.truncate(first);
                    if matches!(e, SceneryError::Limit(_)) {
                        mesh.stats.limited += 1;
                        return laid;
                    }
                    mesh.stats.invalid += 1;
                }
            }
        }
    }
    laid
}

/// Piers and docks mapped as lines (the transportation layer's class `pier`), most of them a
/// marina's floating docks: as the piers' areas, the water covered them. Each is a deck
/// `PIER_LINE_HALF_M` each side of its line, `PIER_LINE_DECK_M` over the higher of the ground's
/// median along it and the sea's drawn level, laid as the bridges' decks are (`decks`) with the
/// piers' colour; their slab, 1.5 m deep, reaches under the water. Estimates.
const PIER_LINE_HALF_M: f64 = 1.5;
const PIER_LINE_DECK_M: f64 = 1.0;
fn pier_lines(
    tile: &VectorTile,
    surface: &SurfaceSnapshot,
    targets: &mut Dependencies,
) -> (Vec<Bridge>, usize) {
    const EXTENT: f64 = 4096.0;
    let key = tile.key;
    let (lat, _) = geo(key, DVec2::splat(0.5), 1);
    let unit_m = std::f64::consts::TAU * WGS84_A * lat.cos() / f64::from(1_u32 << key.z) / EXTENT;
    let sea = SEA_LEVEL_M + WATER_LIFT_M;
    let (mut runs, mut missing) = (Vec::new(), 0);
    for (index, feature) in tile.transportation.iter().enumerate() {
        if feature.attributes.class.as_deref() != Some("pier")
            || feature.extent == 0
            || feature.extent > 1 << 20
        {
            continue;
        }
        let Geometry::Lines(lines) = &feature.geometry else { continue };
        let scale = EXTENT / f64::from(feature.extent);
        'lines: for (line, points) in lines.iter().enumerate() {
            let mut samples = Vec::with_capacity(points.len());
            for p in points {
                let at = DVec2::new(p.x.into(), p.y.into()) * scale;
                let (lat, lon) = geo(key, at, EXTENT as u32);
                dependency_at(lat, lon, targets);
                let sample = surface.sample_height(lat, lon);
                if sample.quality == TerrainQuality::Stale {
                    missing += 1;
                    continue 'lines;
                }
                samples.push((at, sample.height_msl, sample.height_ellipsoid - sample.height_msl));
            }
            if samples.len() < 2 {
                continue;
            }
            let mut grounds: Vec<f64> = samples.iter().map(|s| s.1).collect();
            grounds.sort_by(f64::total_cmp);
            let deck = grounds[grounds.len() / 2].max(sea) + PIER_LINE_DECK_M;
            let mut along_m = 0.0;
            let mut deck_points = Vec::with_capacity(samples.len());
            for (i, &(at, _, geoid)) in samples.iter().enumerate() {
                if i > 0 {
                    along_m += at.distance(samples[i - 1].0) * unit_m;
                }
                // The deck stands clear of the ground under it, so `decks` lays every piece.
                deck_points.push(crate::roads::DeckPoint {
                    at,
                    along_m,
                    msl: deck,
                    ground: f64::NEG_INFINITY,
                    geoid,
                });
            }
            runs.push(Bridge { feature: index, line, half: PIER_LINE_HALF_M / unit_m, points: deck_points });
        }
    }
    (runs, missing)
}

/// Synchronous CPU routine for the dedicated scenery worker (or deterministic offline tests).
/// No GPU work, network, or terrain publication occurs here. Invalid polygons are counted/skipped.
/// A footprint's area, m²: its exterior's less its holes', from its rings in the feature's units,
/// `scale` metres a unit.
fn footprint_m2(exterior: &[Point], holes: &[Vec<Point>], scale: f64) -> f64 {
    (area(exterior).abs() - holes.iter().map(|h| area(h).abs()).sum::<i128>()) as f64 * 0.5 * scale * scale
}

/// How many boxes of plant a dressed roof of `area_m2` takes, its lift overrun aside.
fn plant_count(area_m2: f64) -> usize {
    if area_m2 < DRESSED_LEAST_M2 {
        0
    } else {
        ((area_m2 / PLANT_EACH_M2).round() as usize).clamp(1, PLANT_MOST)
    }
}

/// Which building parts' flat roofs are dressed with a parapet and plant, as (feature, part) in
/// `tile.buildings`: those big enough, while the tile stays under `DRESSED_TRIANGLES` with its
/// footprints' estimated triangles. Parts that cross the tile's edges come first, so the tiles
/// either side agree unless one has no room at all; then the biggest roofs. Whether a part's roof
/// is flat is known only as it is built, so a part that gets a pitched roof keeps the room it was
/// given.
pub(crate) fn dressed_roofs(tile: &VectorTile) -> BTreeSet<(usize, usize)> {
    let mut base = 0_usize;
    let mut candidates = Vec::new();
    for (index, feature) in tile.buildings.iter().enumerate() {
        if feature.attributes.hide_3d == Some(true) || feature.extent == 0 || feature.extent > 1 << 20 {
            continue;
        }
        let Geometry::Polygons(polygons) = &feature.geometry else {
            continue;
        };
        let e = i64::from(feature.extent);
        let (lat, _) = geo(tile.key, DVec2::splat(f64::from(feature.extent) / 2.0), feature.extent);
        let scale = 40_075_016.686 * lat.cos() / (16384.0 * f64::from(feature.extent));
        for (part, polygon) in polygons.iter().enumerate() {
            let points = || polygon.exterior.iter().chain(polygon.holes.iter().flatten());
            let n = points().count();
            base += n * 7 / 2;
            let area_m2 = footprint_m2(&polygon.exterior, &polygon.holes, scale);
            if area_m2 < DRESSED_LEAST_M2 {
                continue;
            }
            let across = points().any(|p| {
                let (x, y) = (i64::from(p.x), i64::from(p.y));
                x <= 0 || y <= 0 || x >= e || y >= e
            });
            // Its parapet, two triangles an edge, and its plant with an overrun to spare.
            let cost = 2 * n + BOX_TRIANGLES * (plant_count(area_m2) + 1);
            candidates.push(Dressing { across, area_m2, part: (index, part), cost });
        }
    }
    choose_dressing(candidates, DRESSED_TRIANGLES.saturating_sub(base))
}

/// A roof that may be dressed: whether its building crosses the tile's edges, its area, m², its
/// (feature, part) and the triangles its dressing takes at most.
pub(crate) struct Dressing {
    pub across: bool,
    pub area_m2: f64,
    pub part: (usize, usize),
    pub cost: usize,
}

/// The roofs dressed in `room` triangles: those across the tile's edges first, then the biggest,
/// each while it fits.
pub(crate) fn choose_dressing(mut candidates: Vec<Dressing>, mut room: usize) -> BTreeSet<(usize, usize)> {
    candidates.sort_by(|a, b| {
        b.across.cmp(&a.across).then(b.area_m2.total_cmp(&a.area_m2)).then(a.part.cmp(&b.part))
    });
    let mut dressed = BTreeSet::new();
    for c in candidates {
        if c.cost <= room {
            room -= c.cost;
            dressed.insert(c.part);
        }
    }
    dressed
}

/// A box of rooftop plant: its centre and half its size along the footprint's longest side and
/// across it, in the feature's units, its height, metres, and whether it is a lift overrun.
struct PlantBox {
    centre: DVec2,
    half: DVec2,
    height: f64,
    overrun: bool,
}

/// Whether the segments `a`-`b` and `c`-`d` cross, touching aside.
fn segments_cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    side(c, d, a) * side(c, d, b) < 0.0 && side(a, b, c) * side(a, b, d) < 0.0
}

/// The plant on a dressed roof over `rings` (in the feature's units, `scale` metres a unit, its
/// tile `extent` units across), `area_m2` of it, with a lift overrun if the building is `tall`,
/// placed by `seed`; and the direction along the footprint's longest side the boxes lie along.
/// Each box is tried at `PLANT_TRIES` places and kept at the first where it stands wholly inside
/// the tile and the footprint, `PLANT_MARGIN_M` from its edges and the other boxes.
fn rooftop_plant(
    rings: &[Vec<Point>],
    scale: f64,
    extent: u32,
    area_m2: f64,
    tall: bool,
    seed: u64,
) -> (DVec2, Vec<PlantBox>) {
    let xy: Vec<Vec<DVec2>> =
        rings.iter().map(|r| r.iter().map(|p| DVec2::new(p.x.into(), p.y.into())).collect()).collect();
    let edges = || xy.iter().flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)).take(r.len()));
    let exterior = &xy[0];
    let Some((a, b)) = exterior
        .iter()
        .zip(exterior.iter().cycle().skip(1))
        .take(exterior.len())
        .max_by(|x, y| x.0.distance_squared(*x.1).total_cmp(&y.0.distance_squared(*y.1)))
    else {
        return (DVec2::X, Vec::new());
    };
    let along = (*b - *a).normalize_or_zero();
    if along == DVec2::ZERO {
        return (DVec2::X, Vec::new());
    }
    let across = along.perp();
    let (lo, hi) = exterior.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| {
            let q = DVec2::new(p.dot(along), p.dot(across));
            (lo.min(q), hi.max(q))
        },
    );
    let margin = PLANT_MARGIN_M / scale;
    let e = f64::from(extent);
    let between = |range: (f64, f64), t: f64| range.0 + (range.1 - range.0) * t;
    let mut boxes: Vec<PlantBox> = Vec::new();
    for k in 0..usize::from(tall) + plant_count(area_m2) {
        let overrun = tall && k == 0;
        for attempt in 0..PLANT_TRIES {
            let h = |i: u64| unit_hash(seed, 100 + k as u64 * 64 + attempt * 8 + i);
            let (half, height) = if overrun {
                (DVec2::new(OVERRUN_SIZE_M[0], OVERRUN_SIZE_M[1]) / (2.0 * scale), OVERRUN_SIZE_M[2])
            } else {
                (
                    DVec2::new(between(PLANT_SIZE_M, h(2)), between(PLANT_SIZE_M, h(3))) / (2.0 * scale),
                    between(PLANT_HEIGHT_M, h(4)),
                )
            };
            // An overrun is tried first at the footprint's middle.
            let s = if overrun && attempt == 0 { DVec2::splat(0.5) } else { DVec2::new(h(0), h(1)) };
            let q = lo + (hi - lo) * s;
            let centre = along * q.x + across * q.y;
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .map(|(i, j)| centre + along * (half.x * i) + across * (half.y * j));
            // Its corners inside the tile and the footprint, clear of the footprint's edges; no
            // corner of the footprint near it, and no edge through it (an edge through a box
            // crosses a diagonal); and clear of the boxes already placed.
            let inside = corners.iter().all(|&p| {
                p.x >= 0.0
                    && p.y >= 0.0
                    && p.x <= e
                    && p.y <= e
                    && contains(&rings[0], p)
                    && !rings[1..].iter().any(|hole| contains(hole, p))
                    && edges().all(|(a, b)| crate::roads::segment_distance(p, *a, *b) >= margin)
            });
            let clear = xy.iter().flatten().all(|v| {
                let d = *v - centre;
                d.dot(along).abs() > half.x + margin || d.dot(across).abs() > half.y + margin
            });
            let uncut = edges().all(|(a, b)| {
                !segments_cross(*a, *b, corners[0], corners[2])
                    && !segments_cross(*a, *b, corners[1], corners[3])
            });
            let apart =
                boxes.iter().all(|o| o.centre.distance(centre) >= o.half.length() + half.length() + margin);
            if inside && clear && uncut && apart {
                boxes.push(PlantBox { centre, half, height, overrun });
                break;
            }
        }
    }
    (along, boxes)
}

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
    build_scenery(tile, &[], surface, exclusions)
}

/// Like [`build_buildings_with_exclusions`], with any of the eight tiles round `tile` at its zoom,
/// whose bridges' ramps may reach into it (roads.rs's `bridges`); the others are ignored. The
/// mesh's `neighbours` are those its bridges looked to.
pub fn build_scenery(
    tile: &VectorTile,
    neighbours: &[&VectorTile],
    surface: &SurfaceSnapshot,
    exclusions: &[ExclusionPolygon],
) -> Result<BuildingMesh> {
    build_scenery_at(tile, neighbours, surface, exclusions, Detail::Near)
}

/// A building part's vertices in its tile's mesh, before they are sorted.
struct Span {
    at: std::ops::Range<usize>,
    /// Whether it casts a shadow in the coarse cascades.
    coarse: bool,
    /// The ground it stands on, an airport building's the whole's (airside.rs).
    ground_m2: f64,
    /// Whether an edge of its tile cuts it.
    cut: bool,
    /// Its outline's box, west, north, east and south, as shares of the tile.
    bounds: [f64; 4],
    parapet: bool,
    /// Its boxes of plant.
    plant: usize,
    pitched: bool,
}

/// How much each of a tile's building parts counts: the ground it stands on times the height of its
/// top. A part that another stands on counts at least as that one, or a tower could outlast its
/// podium: one whose box the other's middle is in, and that starts lower. One that an edge of the tile
/// cuts counts for more than any other, or half of it would be left in the next tile
/// (docs/design/m8-cut-buildings.md).
fn sizes(spans: &[Span], parts: &[BuildingPart]) -> Vec<f64> {
    let size = |(s, p): (&Span, &BuildingPart)| if s.cut { f64::INFINITY } else { s.ground_m2 * p.height };
    let mut sizes: Vec<f64> = spans.iter().zip(parts).map(size).collect();
    // From the highest start down, so that what a part passes on already holds what stands on it.
    let mut raised: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].min_height > 0.0).collect();
    raised.sort_by(|&a, &b| parts[b].min_height.total_cmp(&parts[a].min_height));
    for above in raised {
        let (top, whole) = (&parts[above], sizes[above]);
        let [x0, y0, x1, y1] = spans[above].bounds;
        let (x, y) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        for ((size, span), part) in sizes.iter_mut().zip(spans).zip(parts) {
            let [x0, y0, x1, y1] = span.bounds;
            if part.min_height < top.min_height && (x0..=x1).contains(&x) && (y0..=y1).contains(&y) {
                *size = size.max(whole);
            }
        }
    }
    sizes
}

/// Where a tile's buildings come to more than `BUILDING_TRIANGLES`, the smallest are dropped until
/// they don't. Taken in the map's order, the last didn't fit whatever they were: a third to a half
/// of the ground built on in the fullest tiles by Los Angeles and Haneda, and all their water and
/// bridges (docs/design/m8-full-tiles.md).
fn drop_the_smallest(mesh: &mut BuildingMesh, spans: &mut Vec<Span>) {
    let mut over = (mesh.vertices.len() / 3).saturating_sub(BUILDING_TRIANGLES);
    if over == 0 {
        return;
    }
    let (size, starts) = (sizes(spans, &mesh.parts), |i: usize| mesh.parts[i].min_height);
    let mut by_size: Vec<usize> = (0..spans.len()).collect();
    // Of two alike, what stands on the other goes first.
    by_size
        .sort_by(|&a, &b| size[a].total_cmp(&size[b]).then(starts(b).total_cmp(&starts(a))).then(b.cmp(&a)));
    let mut dropped = vec![false; spans.len()];
    for i in by_size {
        if over == 0 {
            break;
        }
        dropped[i] = true;
        over = over.saturating_sub(spans[i].at.len() / 3);
        mesh.stats.limited += 1;
    }
    let mut kept = Vec::with_capacity(3 * BUILDING_TRIANGLES);
    for ((span, part), _) in spans.iter_mut().zip(&mut mesh.parts).zip(&dropped).filter(|(_, d)| !**d) {
        let first = kept.len();
        kept.extend_from_slice(&mesh.vertices[span.at.clone()]);
        (span.at, part.first_index) = (first..kept.len(), first);
    }
    mesh.vertices = kept;
    let mut gone = dropped.iter();
    spans.retain(|_| gone.next() != Some(&true));
    let mut gone = dropped.iter();
    mesh.parts.retain(|_| gone.next() != Some(&true));
}

/// Like [`build_scenery`], at `detail`.
pub fn build_scenery_at(
    tile: &VectorTile,
    neighbours: &[&VectorTile],
    surface: &SurfaceSnapshot,
    exclusions: &[ExclusionPolygon],
    detail: Detail,
) -> Result<BuildingMesh> {
    let far = detail == Detail::Far;
    if tile.key.z != 14 || TileKey::new(tile.key.z, tile.key.x, tile.key.y).is_err() {
        return Err(SceneryError::Invalid("vector tile key"));
    }
    let started = std::time::Instant::now();
    let (lat, lon) = geo(tile.key, DVec2::splat(0.5), 1);
    let centre = ecef(lat, lon, 0.0);
    let normal = up(lat, lon);
    let mut mesh = BuildingMesh {
        key: tile.key,
        detail,
        generation: tile.generation.clone(),
        content_hash: tile.content_hash.clone(),
        centre,
        centre_msl: -surface.geoid(lat, lon) as f32,
        bounds: (centre, 0.0),
        vertices: Vec::new(),
        indices: BuildingIndices::None,
        low_first: 0,
        water_first: 0,
        parts: Vec::new(),
        stats: MeshStats::default(),
        lamps: Vec::new(),
        lamp_stats: LampStats::default(),
        trees: Vec::new(),
        tree_stats: TreeStats::default(),
        roads: Vec::new(),
        road_stats: RoadStats::default(),
        stamp: SurfaceStamp::new(surface, Dependencies::default()),
        neighbours: Vec::new(),
        airside: FoundBuildings::new(),
        floors: Vec::new(),
        room: MAX_TILE_TRIANGLES,
        build_micros: 0,
    };
    let active_exclusions: Vec<&ExclusionPolygon> = if exclusions.is_empty() {
        Vec::new()
    } else if let Some((lat_min, lat_max, lon_min, lon_max)) = tile_building_bounds(tile) {
        exclusions.iter().filter(|mask| mask.may_overlap_bounds(lat_min, lat_max, lon_min, lon_max)).collect()
    } else {
        Vec::new()
    };
    let mut budget = Budget::buildings();
    let mut targets = Dependencies::default();
    // No roof is dressed far off, so its scan of the tile's footprints is skipped (Antigravity's
    // note).
    let dressed_roofs = if far { BTreeSet::new() } else { dressed_roofs(tile) };
    let airside = airside(tile, neighbours);
    mesh.airside.clone_from(&airside);
    // Each emitted building part's range, for dropping the smallest where they don't all fit, and for
    // partitioning tall buildings ahead of low ones after the loop.
    let mut building_spans: Vec<Span> = Vec::new();
    mesh.room = BUILT_TILES * MAX_TILE_TRIANGLES;
    for (index, feature) in tile.buildings.iter().enumerate() {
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
        for (part, polygon) in polygons.iter().enumerate() {
            let result = (|| -> Result<()> {
                // A courtyard's corner may touch a wall, or lie in line with two others: 40 of the 41
                // buildings refused round sixteen airports, a concourse at Denver among them
                // (docs/design/m8-refused-outlines.md).
                budget.touching = true;
                let outline = topology(polygon, &mut budget);
                budget.touching = false;
                let Topology { rings, points, triangles } = outline?;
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
                    let sample = surface.sample_height(ll.0, ll.1);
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
                let airside = airside.get(&(index, part)).copied();
                let height = airside.map_or(height, |found| found.kind.height(height, found.area_m2));
                // An airport building's looks go by the whole's first piece, whichever tile this one is in.
                let (id, first_part) = airside
                    .map_or((feature.id.unwrap_or(u64::from(feature.ordinal)), part), |found| found.first);
                let ground_m2 = airside.map_or(area_m2, |found| found.area_m2);
                let airside = airside.map(|found| found.kind);
                if minimum >= height {
                    return Err(SceneryError::Invalid("minimum height above roof"));
                }
                if far && area_m2 < FAR_LEAST_M2 {
                    mesh.stats.far_skipped += 1;
                    return Ok(());
                }
                let across = cut_seed(tile.key, &polygon.exterior, feature.extent);
                let cut = across.filter(|_| airside.is_none());
                let id = cut.unwrap_or(id);
                let seed = cut.unwrap_or(id ^ ((first_part as u64) << 48));
                let pitched =
                    pitched_roof(&rings, scale, area_m2, minimum, height, seed).filter(|_| airside.is_none());
                let house = pitched.is_some();
                // Far off, a house's roof is flat, halfway up its pitched one, in its roofing's
                // colour.
                let far_roof = pitched.as_ref().filter(|_| far).map(|p| ((p.eave + height) / 2.0, p.colour));
                let pitched = pitched.filter(|_| !far);
                let height_drawn = far_roof.map_or(height, |r| r.0);
                let windows = match airside {
                    Some(Airside::Terminal) => facade_and_share(CURTAIN, TERMINAL_WINDOWS),
                    Some(Airside::Hangar) => facade_and_share(SPARSE, 0.0),
                    None => facade_and_share(
                        facade(height - minimum, area_m2, house, seed),
                        window_share(height - minimum, area_m2),
                    ),
                };
                // A house with no mapped colour is sided, lighter than the masonry palette.
                let colour = match (house, &feature.attributes.colour) {
                    (false, None) if airside == Some(Airside::Hangar) => {
                        HANGAR_PALETTE[(unit_hash(seed, 4) * HANGAR_PALETTE.len() as f64) as usize
                            % HANGAR_PALETTE.len()]
                    }
                    (true, None) => {
                        HOUSE_PALETTE
                            [(unit_hash(seed, 4) * HOUSE_PALETTE.len() as f64) as usize % HOUSE_PALETTE.len()]
                    }
                    _ => albedo(&feature.attributes, id),
                };
                // The walls stand to the eaves under a pitched roof.
                let top = pitched.as_ref().map_or(height_drawn, |p| p.eave);
                // A dressed flat roof lies behind its parapet.
                let dressed = pitched.is_none()
                    && !far
                    && area_m2 >= DRESSED_LEAST_M2
                    && height - minimum >= 3.0 * PARAPET_M
                    && dressed_roofs.contains(&(index, part));
                let roof_level = if dressed { height - PARAPET_M } else { height_drawn };
                let shade = |k: f32| [colour[0] * k, colour[1] * k, colour[2] * k, windows];
                let first = mesh.vertices.len();
                // A point `h` up from the foundation: a footprint corner's on its sampled ground,
                // so walls and roofs meet; a roof's point between corners on the first corner's.
                let (_, geoid) = samples[&(rings[0][0].x, rings[0][0].y)];
                // Walls take each corner top and bottom twice and roofs share their corners, so
                // each point's position is kept (by its exact inputs, so it is the same position).
                let placed = std::cell::RefCell::new(HashMap::with_hasher(RandomState::default()));
                let point = |xy: DVec2, h: f64| {
                    let world =
                        *placed.borrow_mut().entry([xy.x, xy.y, h].map(f64::to_bits)).or_insert_with(|| {
                            let corner = (xy.x as i32, xy.y as i32);
                            let ((lat, lon), geoid) = match samples.get(&corner) {
                                Some(&sample) if xy == DVec2::new(corner.0.into(), corner.1.into()) => sample,
                                _ => (geo(tile.key, xy, feature.extent), geoid),
                            };
                            ecef(lat, lon, foundation + h + geoid)
                        });
                    ClipVertex { xy, world, shade: None }
                };
                let vertex = |p: Point, h: f64| point(DVec2::new(p.x.into(), p.y.into()), h);
                let storeys =
                    storeys((vertex(rings[0][0], 0.0).world - mesh.centre).dot(normal), minimum > 0.0);
                let mut roof = 0;
                let mut floor = 0;
                let mut walls = 0;
                let mut plant = 0;
                let mut boxes = 0;
                let emitted = (|| -> Result<()> {
                    if let Some(pitched) = &pitched {
                        let [r, g, b] = pitched.colour;
                        // Each face, flat shaded: the slopes and the ends, sloping on a hip roof
                        // and upright gables on a gable one, all facing out of their wing.
                        for face in &pitched.faces {
                            // A face of no area, a hip roof's on a square or where a side wing's
                            // ridge meets the main one, is so on the house's own level ground,
                            // not quite on the curved Earth's.
                            let [p, q, o] =
                                face.points.map(|(xy, h)| DVec3::new(xy.x * scale, xy.y * scale, h));
                            if (q - p).cross(o - p).length_squared() < 1e-12 {
                                continue;
                            }
                            let triangle = face.points.map(|(xy, h)| point(xy, h));
                            let [p, q, o] = triangle.map(|v| v.world);
                            let mut n = (q - p).cross(o - p).normalize();
                            if ((p + q + o) / 3.0 - point(face.inside, pitched.eave).world).dot(n) < 0.0 {
                                n = -n;
                            }
                            let gable = face.end && n.dot(normal).abs() < 0.1;
                            let paint = if gable { shade(1.0) } else { [r, g, b, windows] };
                            let count = emit(&mut mesh, triangle, n, paint, feature.extent, storeys)?;
                            if gable {
                                walls += count;
                            } else {
                                roof += count;
                            }
                        }
                    }
                    // A flat roof, and a floor under a raised base.
                    let flat = if pitched.is_some() { &[][..] } else { triangles.as_chunks::<3>().0 };
                    let [r, g, b] = far_roof.map_or(
                        FLAT_ROOF_PALETTE[(unit_hash(seed, 5) * FLAT_ROOF_PALETTE.len() as f64) as usize
                            % FLAT_ROOF_PALETTE.len()],
                        |r| r.1,
                    );
                    for t in flat {
                        let p = t.map(|i| points[i]);
                        roof += emit(
                            &mut mesh,
                            p.map(|p| vertex(p, roof_level)),
                            normal,
                            [r, g, b, windows],
                            feature.extent,
                            storeys,
                        )?;
                        if minimum > 0.0 {
                            floor += emit(
                                &mut mesh,
                                p.map(|p| vertex(p, minimum)),
                                -normal,
                                shade(0.6),
                                feature.extent,
                                storeys,
                            )?;
                        }
                    }
                    // The walls, around a pitched roof's outline: its footprint with any corner of
                    // its faces on the footprint's sides, so each wall meets the roof edge to edge.
                    let outlines: Vec<Vec<DVec2>> = match &pitched {
                        Some(pitched) => vec![pitched.outline.clone()],
                        None => rings
                            .iter()
                            .map(|ring| ring.iter().map(|p| DVec2::new(p.x.into(), p.y.into())).collect())
                            .collect(),
                    };
                    for ring in &outlines {
                        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)).take(ring.len()) {
                            // Cut to the tile before it is split in two, so both its triangles
                            // start at its foot: cut after, the one that lost its foot corner
                            // started up the wall, and its street storey's shops with it.
                            let Some((a, b)) = clip_segment(*a, *b, f64::from(feature.extent)) else {
                                continue;
                            };
                            let (ba, bb, ta, tb) =
                                (point(a, minimum), point(b, minimum), point(a, top), point(b, top));
                            let wall = normal.cross(bb.world - ba.world).normalize();
                            walls +=
                                emit(&mut mesh, [ba, ta, bb], wall, shade(1.0), feature.extent, storeys)?;
                            walls +=
                                emit(&mut mesh, [bb, ta, tb], wall, shade(1.0), feature.extent, storeys)?;
                        }
                    }
                    if dressed {
                        // The parapet's inner face, no windows on it.
                        let [r, g, b] = colour.map(|c| c * PARAPET_SHADE);
                        for ring in &outlines {
                            for (a, b2) in ring.iter().zip(ring.iter().cycle().skip(1)).take(ring.len()) {
                                let (ra, rb, ta, tb) = (
                                    point(*a, roof_level),
                                    point(*b2, roof_level),
                                    point(*a, height),
                                    point(*b2, height),
                                );
                                let inward = -normal.cross(rb.world - ra.world).normalize();
                                walls += emit(
                                    &mut mesh,
                                    [ra, rb, ta],
                                    inward,
                                    [r, g, b, 0.0],
                                    feature.extent,
                                    storeys,
                                )?;
                                walls += emit(
                                    &mut mesh,
                                    [rb, tb, ta],
                                    inward,
                                    [r, g, b, 0.0],
                                    feature.extent,
                                    storeys,
                                )?;
                            }
                        }
                        let (along, placed_boxes) = rooftop_plant(
                            &rings,
                            scale,
                            feature.extent,
                            area_m2,
                            height - minimum >= OVERRUN_HEIGHT_M,
                            seed,
                        );
                        let across = along.perp();
                        for (k, b) in placed_boxes.iter().enumerate() {
                            let paint = if b.overrun {
                                let [r, g, b] = colour.map(|c| c * PARAPET_SHADE);
                                [r, g, b, 0.0]
                            } else {
                                let v = 0.85 + 0.3 * unit_hash(seed, 60 + k as u64) as f32;
                                [PLANT_ALBEDO[0] * v, PLANT_ALBEDO[1] * v, PLANT_ALBEDO[2] * v, 0.0]
                            };
                            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                                .map(|(i, j)| b.centre + along * (b.half.x * i) + across * (b.half.y * j));
                            let low = corners.map(|xy| point(xy, roof_level));
                            let high = corners.map(|xy| point(xy, roof_level + b.height));
                            let extent = feature.extent;
                            for (tri, n) in [
                                ([high[0], high[1], high[2]], normal),
                                ([high[0], high[2], high[3]], normal),
                                ([low[0], low[1], low[2]], -normal),
                                ([low[0], low[2], low[3]], -normal),
                            ] {
                                plant += emit(&mut mesh, tri, n, paint, extent, storeys)?;
                            }
                            let middle = point(b.centre, roof_level).world;
                            for i in 0..4 {
                                let j = (i + 1) % 4;
                                let mut side = normal.cross(low[j].world - low[i].world).normalize();
                                if side.dot(low[i].world - middle) < 0.0 {
                                    side = -side;
                                }
                                plant +=
                                    emit(&mut mesh, [low[i], low[j], high[i]], side, paint, extent, storeys)?;
                                plant += emit(
                                    &mut mesh,
                                    [low[j], high[j], high[i]],
                                    side,
                                    paint,
                                    extent,
                                    storeys,
                                )?;
                            }
                        }
                        boxes = placed_boxes.len();
                    }
                    Ok(())
                })();
                if let Err(e) = emitted {
                    mesh.vertices.truncate(first);
                    return Err(e);
                }
                let end = mesh.vertices.len();
                if end > first {
                    building_spans.push(Span {
                        at: first..end,
                        coarse: casts_coarse_shadow(height, area_m2),
                        ground_m2,
                        cut: across.is_some(),
                        bounds: rings[0].iter().fold(
                            [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY],
                            |[x0, y0, x1, y1], p| {
                                let [x, y] = [p.x, p.y].map(|v| f64::from(v) / f64::from(feature.extent));
                                [x0.min(x), y0.min(y), x1.max(x), y1.max(y)]
                            },
                        ),
                        parapet: dressed,
                        plant: boxes,
                        pitched: pitched.is_some(),
                    });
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
                        plant_triangles: plant,
                    });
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
    drop_the_smallest(&mut mesh, &mut building_spans);
    // The piers and water have a tile's own.
    let mut budget = Budget::tile();
    mesh.room = MAX_TILE_TRIANGLES;
    mesh.stats.buildings = mesh.parts.chunk_by(|a, b| a.ordinal == b.ordinal).count();
    mesh.stats.polygons = mesh.parts.len();
    for span in &building_spans {
        mesh.stats.parapets += usize::from(span.parapet);
        mesh.stats.plant += span.plant;
        mesh.stats.pitched += usize::from(span.pitched);
    }
    // Tall buildings first, then lower buildings (with bridges and piers following before
    // `water_first`), so coarse shadow cascades draw `0..low_first` with zero extra GPU memory.
    debug_assert_eq!(building_spans.len(), mesh.parts.len());
    debug_assert_eq!(
        building_spans
            .iter()
            .try_fold(0_usize, |cursor, s| (s.at.start == cursor && !s.at.is_empty()).then_some(s.at.end)),
        Some(mesh.vertices.len()),
        "building_spans must tile 0..mesh.vertices.len() without gaps or overlaps"
    );
    let tall_elements: usize = building_spans.iter().filter(|s| s.coarse).map(|s| s.at.len()).sum();
    if tall_elements > 0 && tall_elements < mesh.vertices.len() {
        let mut tall = Vec::with_capacity(mesh.vertices.len());
        let mut low = Vec::with_capacity(mesh.vertices.len() - tall_elements);
        for (part, span) in mesh.parts.iter_mut().zip(&building_spans) {
            let slice = &mesh.vertices[span.at.clone()];
            if span.coarse {
                part.first_index = tall.len();
                tall.extend_from_slice(slice);
            } else {
                part.first_index = tall_elements + low.len();
                low.extend_from_slice(slice);
            }
        }
        tall.extend_from_slice(&low);
        mesh.vertices = tall;
    }
    mesh.low_first = tall_elements;
    // Bridges' decks and piers with the buildings, before the water they stand over.
    let bridges = crate::roads::bridges(tile, neighbours, surface, &mut targets);
    mesh.stats.decks += decks(&mut mesh, &bridges.runs, exclusions, DECK_ALBEDO);
    let (docks, missing) = pier_lines(tile, surface, &mut targets);
    mesh.stats.missing_surface += missing;
    mesh.stats.piers += decks(&mut mesh, &docks, exclusions, PIER_ALBEDO);
    piers(&mut mesh, tile, surface, exclusions, normal, &mut budget, &mut targets);
    mesh.neighbours = bridges.neighbours;
    // Water after every building, so its triangles are one run at the end of the tile's mesh;
    // compacting keeps their order.
    mesh.water_first = mesh.vertices.len();
    // The tile's water drawn, in 4 096 units: where the sea's edge meets other water it is no shore.
    let water_rings = crate::roads::water_rings(tile);
    let breakers = breaker_rings(tile);
    let walls = shelter_walls(tile, neighbours, &mut mesh.neighbours);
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
                    let sample = surface.sample_height(ll.0, ll.1);
                    missing |= sample.quality == TerrainQuality::Stale;
                    let own = if river {
                        lowest_near(surface, ll, sample.height_msl, &mut missing, &mut targets)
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
                // The water's surface over mean sea level at a point.
                let surface_msl = |p: Point| {
                    let (_, _, own) = samples[&(p.x, p.y)];
                    (if river { own } else { level }) + WATER_LIFT_M
                };
                let vertex = |p: Point| {
                    let (ll, geoid, _) = samples[&(p.x, p.y)];
                    ClipVertex {
                        xy: DVec2::new(p.x.into(), p.y.into()),
                        world: ecef(ll.0, ll.1, surface_msl(p) + geoid),
                        shade: None,
                    }
                };
                // Each triangle drawn, for the terrain to hold its ground under.
                let mut floors = Vec::new();
                let scale = 4096.0 / feature.extent as f32;
                let emitted = (|| -> Result<()> {
                    for t in triangles.as_chunks::<3>().0 {
                        let p = t.map(|i| points[i]);
                        let [r, g, b] = WATER_ALBEDO;
                        if emit(&mut mesh, p.map(vertex), normal, [r, g, b, fetch], feature.extent, WATER)?
                            > 0
                        {
                            floors.push(vfs_world::water_floors::FloorTriangle {
                                xy: p.map(|q| [q.x as f32 * scale, q.y as f32 * scale]),
                                msl: p.map(|q| surface_msl(q) as f32),
                                ocean: sea,
                            });
                        }
                    }
                    if sea {
                        surf(
                            &mut mesh,
                            tile.key,
                            polygon,
                            feature.extent,
                            &samples,
                            level,
                            &Surroundings { walls: &walls, water: &water_rings, breakers: &breakers },
                        )?;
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
                mesh.floors.append(&mut floors);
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
    (mesh.lamps, mesh.lamp_stats) = place_lamps(tile, surface, centre, &bridges.runs, &mut targets);
    (mesh.trees, mesh.tree_stats) = place_trees(tile, surface, centre, exclusions, &mut targets);
    (mesh.roads, mesh.road_stats) =
        place_roads(tile, surface, centre, exclusions, &bridges.runs, &mut targets);
    if far {
        mesh.roads.retain(|r| r.rank() >= FAR_ROAD_RANK);
    }
    mesh.road_stats.missing_surface += bridges.missing;
    if !mesh.vertices.is_empty() || !mesh.lamps.is_empty() || !mesh.trees.is_empty() || !mesh.roads.is_empty()
    {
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
            .chain(mesh.roads.iter().flat_map(|r| {
                [r.start, r.end].map(|p| DVec3::from_array(p.map(f64::from))).into_iter().flat_map(|p| {
                    [p - normal * crate::roads::ROAD_BOX_M, p + normal * crate::roads::ROAD_BOX_M]
                })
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
        // And a road's capsule its half width round its line.
        let roads = mesh.roads.iter().map(|r| f64::from(r.half)).fold(0.0, f64::max);
        mesh.bounds = (mesh.centre + centre, centre.distance(high) + pools.max(crowns).max(roads));
    }
    mesh.stamp = SurfaceStamp::new(surface, targets);
    mesh.build_micros = started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
    Ok(mesh)
}

/// The open sea past the near region (docs/design/far-ocean.md), from a far-sea tile: its water of
/// class `ocean`, flat at high water as the near tiles' sea is, without surf. It is cut along the
/// z14 grid, each cell a z14 tile's square, so no piece is wider than a z14 tile; set on the
/// ellipsoid at every vertex, it sags under its level between them by a near tile's few centimetres
/// at most, where a whole far triangle, up to 29 km across, would sag 16 m. The cells of `near`, the
/// near region's z14 tiles, are left out: their sea is the near tiles' own, with its exact shore
/// and surf, and the two meet along the cells' edges at one level.
pub fn build_far_sea(
    tile: &VectorTile,
    surface: &SurfaceSnapshot,
    near: &BTreeSet<TileKey>,
) -> Result<BuildingMesh> {
    if tile.key.z != FAR_SEA_ZOOM || TileKey::new(tile.key.z, tile.key.x, tile.key.y).is_err() {
        return Err(SceneryError::Invalid("far sea tile key"));
    }
    let started = std::time::Instant::now();
    let (lat, lon) = geo(tile.key, DVec2::splat(0.5), 1);
    let centre = ecef(lat, lon, 0.0);
    let mut mesh = BuildingMesh {
        key: tile.key,
        detail: Detail::Near,
        generation: tile.generation.clone(),
        content_hash: tile.content_hash.clone(),
        centre,
        centre_msl: -surface.geoid(lat, lon) as f32,
        bounds: (centre, 0.0),
        vertices: Vec::new(),
        indices: BuildingIndices::None,
        low_first: 0,
        water_first: 0,
        parts: Vec::new(),
        stats: MeshStats::default(),
        lamps: Vec::new(),
        lamp_stats: LampStats::default(),
        trees: Vec::new(),
        tree_stats: TreeStats::default(),
        roads: Vec::new(),
        road_stats: RoadStats::default(),
        // The sea's level needs the geoid alone, no elevation.
        stamp: SurfaceStamp::new(surface, Dependencies::default()),
        neighbours: Vec::new(),
        airside: FoundBuildings::new(),
        floors: Vec::new(),
        room: MAX_TILE_TRIANGLES,
        build_micros: 0,
    };
    let cells = 1_u32 << (VECTOR_ZOOM - FAR_SEA_ZOOM);
    let open = |cx: u32, cy: u32| {
        !near.contains(&TileKey { z: VECTOR_ZOOM, x: tile.key.x * cells + cx, y: tile.key.y * cells + cy })
    };
    // A z10 tile's coast is one polygon round a whole bay: 2 201 vertices with 24 islands round
    // Boston, 3 013 with 16 over Massachusetts Bay. Checking its rings costs the square of that.
    let mut budget = Budget {
        vertices: MAX_TILE_FOOTPRINT_VERTICES,
        tests: FAR_SEA_TOPOLOGY_TESTS,
        polygon: FAR_SEA_POLYGON_VERTICES,
        // Its islands touch the shore or each other at a vertex here and there (12 times round
        // those two), as simplification leaves them.
        touching: true,
    };
    let [r, g, b] = WATER_ALBEDO;
    for feature in &tile.water {
        let a = &feature.attributes;
        if a.class.as_deref() != Some("ocean")
            || a.intermittent == Some(true)
            || a.brunnel.as_deref() == Some("tunnel")
        {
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
        let size = f64::from(feature.extent) / f64::from(cells);
        // The cells a span of the tile's coordinates crosses, inside the tile.
        let span = |low: f64, high: f64| {
            let n = f64::from(cells);
            ((low / size).floor().clamp(0.0, n) as u32)..((high / size).ceil().clamp(0.0, n) as u32)
        };
        for polygon in polygons {
            let result = (|| -> Result<()> {
                let Topology { points, triangles, .. } = topology(polygon, &mut budget)?;
                let bound = i64::from(feature.extent) * 16;
                if points.iter().any(|p| i64::from(p.x).abs() > bound || i64::from(p.y).abs() > bound) {
                    return Err(SceneryError::Limit("water coordinates"));
                }
                let first = mesh.vertices.len();
                let emitted = (|| -> Result<()> {
                    for t in triangles.as_chunks::<3>().0 {
                        let p = t.map(|i| DVec2::new(points[i].x.into(), points[i].y.into()));
                        let (low, high) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
                        for cy in span(low.y, high.y) {
                            for cx in span(low.x, high.x) {
                                if !open(cx, cy) {
                                    continue;
                                }
                                let corner = DVec2::new(f64::from(cx), f64::from(cy)) * size;
                                let piece = clip_to(&p, corner, corner + size);
                                sea_piece(&mut mesh, &piece, feature.extent, surface, [r, g, b, 1.0])?;
                            }
                        }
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
    if !mesh.vertices.is_empty() {
        let (low, high) = mesh
            .vertices
            .iter()
            .map(|v| DVec3::from_array(v.position.map(f64::from)))
            .fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(low, high), p| {
                (low.min(p), high.max(p))
            });
        let middle = (low + high) * 0.5;
        mesh.bounds = (mesh.centre + middle, middle.distance(high));
    }
    mesh.build_micros = started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
    Ok(mesh)
}
/// The part of the segment from `a` to `b` in the square from 0 to `e`: an end inside is kept as
/// it is, one made by a cut lies exactly on it. None where the segment misses the square or only
/// touches it at a point.
fn clip_segment(a: DVec2, b: DVec2, e: f64) -> Option<(DVec2, DVec2)> {
    let d = b - a;
    // Where the segment enters and leaves, and the cut each is made by (axis, edge).
    let (mut enter, mut leave) = ((0.0, None), (1.0, None));
    for axis in 0..2 {
        for (edge, keep_greater) in [(0.0, true), (e, false)] {
            if d[axis] == 0.0 {
                if (keep_greater && a[axis] < edge) || (!keep_greater && a[axis] > edge) {
                    return None;
                }
                continue;
            }
            let t = (edge - a[axis]) / d[axis];
            if (d[axis] > 0.0) == keep_greater {
                if t > enter.0 {
                    enter = (t, Some((axis, edge)));
                }
            } else if t < leave.0 {
                leave = (t, Some((axis, edge)));
            }
        }
    }
    if enter.0 >= leave.0 {
        return None;
    }
    let at = |(t, cut): (f64, Option<(usize, f64)>), end: DVec2| match cut {
        None => end,
        Some((axis, edge)) => {
            let mut v = a + d * t;
            v[axis] = edge;
            v.clamp(DVec2::ZERO, DVec2::splat(e))
        }
    };
    Some((at(enter, a), at(leave, b)))
}
/// The convex `polygon` cut to the rectangle from `low` to `high`. A point made on a cut lies
/// exactly on it.
fn clip_to(polygon: &[DVec2], low: DVec2, high: DVec2) -> Vec<DVec2> {
    let mut out = polygon.to_vec();
    for (axis, edge, keep_greater) in
        [(0, low.x, true), (0, high.x, false), (1, low.y, true), (1, high.y, false)]
    {
        let input = std::mem::take(&mut out);
        let inside = |v: DVec2| if keep_greater { v[axis] >= edge } else { v[axis] <= edge };
        for (i, &a) in input.iter().enumerate() {
            let b = input[(i + 1) % input.len()];
            if inside(a) {
                out.push(a);
            }
            if inside(a) != inside(b) {
                let mut v = a.lerp(b, (edge - a[axis]) / (b[axis] - a[axis]));
                v[axis] = edge;
                out.push(v);
            }
        }
        if out.len() < 3 {
            return Vec::new();
        }
    }
    out
}
/// Lays the convex `piece` of a far-sea tile's sea (in its coordinates, of `extent`) on the
/// ellipsoid at high water, each vertex at its own height over it and facing its own up.
fn sea_piece(
    mesh: &mut BuildingMesh,
    piece: &[DVec2],
    extent: u32,
    surface: &SurfaceSnapshot,
    colour: [f32; 4],
) -> Result<()> {
    let at: Vec<(DVec3, DVec3)> = piece
        .iter()
        .map(|&p| {
            let (lat, lon) = geo(mesh.key, p, extent);
            (ecef(lat, lon, SEA_LEVEL_M + WATER_LIFT_M + surface.geoid(lat, lon)), up(lat, lon))
        })
        .collect();
    for i in 1..at.len().saturating_sub(1) {
        let mut t = [at[0], at[i], at[i + 1]];
        let geometric = (t[1].0 - t[0].0).cross(t[2].0 - t[0].0);
        if geometric.length_squared() < 1e-14 {
            continue;
        }
        if geometric.dot(t[0].1) < 0.0 {
            t.swap(1, 2);
        }
        if mesh.vertices.len() / 3 >= mesh.room {
            return Err(SceneryError::Limit("tile triangles"));
        }
        for (world, normal) in t {
            let position = (world - mesh.centre).as_vec3();
            if !position.is_finite() || !normal.is_finite() {
                return Err(SceneryError::Invalid("nonfinite mesh"));
            }
            mesh.vertices.push(BuildingVertex {
                position: position.to_array(),
                normal: packed_normal(normal, WATER),
                albedo: packed_albedo(colour),
            });
        }
    }
    Ok(())
}
