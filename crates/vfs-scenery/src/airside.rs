//! Airport buildings, told by where they stand: the tiles don't say what a building is, but a big
//! low one beside an apron is a terminal, a hangar or a cargo shed
//! (docs/design/m8-airport-buildings.md). A tile's edge cuts buildings, and the apron or the gate is
//! often on its other side, so a building is judged whole, from its tile and the tiles around it.

use crate::mesh::geo;
use glam::DVec2;
use std::collections::{BTreeMap, BTreeSet};
use vfs_world::vector::{Geometry, Point, VectorTile};

/// What an airport building is dressed as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Airside {
    /// One with a gate at its walls.
    Terminal,
    /// A hangar or a cargo shed.
    Hangar,
}

/// The least footprint, metres squared: under it are sheds and stands.
const LEAST_M2: f64 = 800.0;
/// The tallest, metres: over it are control towers, hotels and offices.
const TALLEST_M: f64 = 30.0;
/// How near an apron's edge its walls come, metres.
const APRON_M: f64 = 20.0;
/// How near a gate's mark its walls come, metres, where it's a terminal.
const GATE_M: f64 = 40.0;
/// The height the tiles give a building nobody has mapped a height for, metres.
const UNMAPPED_M: f64 = 5.0;

impl Airside {
    /// The height it's drawn at, metres, of a footprint of `area_m2` that the tiles put at `mapped`.
    /// Estimates, where nobody has mapped one: a jet's hangar is as tall as its tail.
    pub(crate) fn height(self, mapped: f64, area_m2: f64) -> f64 {
        if mapped != UNMAPPED_M {
            return mapped;
        }
        match self {
            Self::Terminal => 12.0,
            Self::Hangar => (4.0 + 0.12 * area_m2.sqrt()).clamp(5.0, 18.0),
        }
    }
}

/// An airport building, or this tile's piece of one: what it is, and the whole's footprint and first
/// piece, by which every piece looks the same whichever tile holds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Found {
    pub kind: Airside,
    pub area_m2: f64,
    /// The first piece's feature, by its number or its place in its tile, and its part.
    pub first: (u64, usize),
}

/// The airport buildings of a tile, by (feature, part) in its buildings.
pub(crate) type FoundBuildings = BTreeMap<(usize, usize), Found>;

/// A polygon's rings in metres from the judged tile's corner, and the box round them.
struct Shape {
    rings: Vec<Vec<DVec2>>,
    low: DVec2,
    high: DVec2,
}

impl Shape {
    fn new<'a>(rings: impl Iterator<Item = &'a Vec<Point>>, frame: Frame) -> Option<Self> {
        let rings: Vec<Vec<DVec2>> =
            rings.map(|ring| ring.iter().map(|&p| frame.place(p)).collect()).collect();
        let exterior = rings.first().filter(|ring: &&Vec<DVec2>| ring.len() >= 3)?;
        let low = exterior.iter().copied().fold(DVec2::INFINITY, DVec2::min);
        let high = exterior.iter().copied().fold(DVec2::NEG_INFINITY, DVec2::max);
        Some(Self { rings, low, high })
    }

    /// The footprint less its courtyards inside `tile`, metres squared: tiles overlap by a strip, and
    /// each counts its own ground only.
    fn area_in(&self, tile: Square) -> f64 {
        let ring = |r: &Vec<DVec2>| {
            let mut r = r.clone();
            for side in 0..4 {
                r = tile.cut(&r, side);
            }
            edges(&r).map(|(a, b)| a.perp_dot(b)).sum::<f64>().abs() / 2.0
        };
        ring(&self.rings[0]) - self.rings[1..].iter().map(ring).sum::<f64>()
    }

    /// The stretches of the tile's edge `side` inside it, metres along it, in order.
    fn stretches(&self, tile: Square, side: usize) -> Vec<(f64, f64)> {
        let (axis, at) = tile.side(side);
        let mut crossings: Vec<f64> = self
            .rings
            .iter()
            .flat_map(|ring| edges(ring))
            .filter(|(a, b)| (a[axis] > at) != (b[axis] > at))
            .map(|(a, b)| a[1 - axis] + (at - a[axis]) * (b[1 - axis] - a[1 - axis]) / (b[axis] - a[axis]))
            .collect();
        crossings.sort_by(f64::total_cmp);
        // A closed ring crosses a line an even number of times: in, then out.
        crossings.as_chunks::<2>().0.iter().map(|&[a, b]| (a, b)).collect()
    }

    /// Whether `p` lies in it: an odd number of its rings' edges to one side.
    fn contains(&self, p: DVec2) -> bool {
        let crosses = |(a, b): (DVec2, DVec2)| {
            (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
        };
        self.rings.iter().flat_map(|r| edges(r)).filter(|&e| crosses(e)).count() % 2 == 1
    }

    /// Whether `p` lies in it or within `reach` of its edges.
    fn near_point(&self, p: DVec2, reach: f64) -> bool {
        let away = (self.low - p).max(p - self.high);
        away.max_element() <= reach
            && (self.contains(p)
                || self.rings.iter().flat_map(|r| edges(r)).any(|(a, b)| to_edge(p, a, b) <= reach))
    }

    /// Whether the two overlap or come within `reach` of each other.
    fn near(&self, other: &Self, reach: f64) -> bool {
        let gap = (self.low - other.high).max(other.low - self.high);
        if gap.max_element() > reach {
            return false;
        }
        let all = |shape: &Self| shape.rings.iter().flat_map(|r| edges(r)).collect::<Vec<_>>();
        let (mine, others) = (all(self), all(other));
        self.contains(other.rings[0][0])
            || other.contains(self.rings[0][0])
            || mine.iter().any(|&(a, b)| {
                others.iter().any(|&(c, d)| {
                    crossing(a, b, c, d)
                        || to_edge(a, c, d) <= reach
                        || to_edge(b, c, d) <= reach
                        || to_edge(c, a, b) <= reach
                        || to_edge(d, a, b) <= reach
                })
            })
    }
}

/// Where a tile's points lie, in metres from the judged tile's corner.
#[derive(Clone, Copy)]
struct Frame {
    corner: DVec2,
    unit_m: f64,
}

impl Frame {
    fn place(self, p: Point) -> DVec2 {
        self.corner + DVec2::new(p.x.into(), p.y.into()) * self.unit_m
    }
}

/// A tile's own ground: its corner and how wide it is, metres, by the judged tile's scale.
#[derive(Clone, Copy)]
struct Square {
    corner: DVec2,
    wide: f64,
    /// Its own metres to one of the judged tile's, squared: what an area by that scale comes to.
    area: f64,
}

/// How a tile's neighbour lies over each of its sides: west, east, north, south. The side across is
/// the other of its pair.
const OVER: [(i64, i64); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

impl Square {
    /// The axis the side is fixed on, and where.
    fn side(self, side: usize) -> (usize, f64) {
        let axis = side / 2;
        (axis, self.corner[axis] + if side % 2 == 1 { self.wide } else { 0.0 })
    }

    /// `ring` cut to the tile's half of the side.
    fn cut(self, ring: &[DVec2], side: usize) -> Vec<DVec2> {
        let (axis, at) = self.side(side);
        let within = |p: DVec2| if side % 2 == 1 { p[axis] <= at } else { p[axis] >= at };
        let mut out = Vec::with_capacity(ring.len() + 2);
        for (a, b) in edges(ring) {
            if within(a) {
                out.push(a);
            }
            if within(a) != within(b) {
                out.push(a + (b - a) * ((at - a[axis]) / (b[axis] - a[axis])));
            }
        }
        out
    }
}

/// A ring's edges, its last point joined to its first.
fn edges(ring: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
}

/// How far `p` is from the edge `a` to `b`.
fn to_edge(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let along = b - a;
    let length = along.length_squared();
    let t = if length > 0.0 { ((p - a).dot(along) / length).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + along * t)
}

/// Whether the edges `a` to `b` and `c` to `d` cross.
fn crossing(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// A footprint that may be an airport building or a piece of one.
struct Piece {
    /// Its feature and part in its tile's buildings.
    at: (usize, usize),
    /// Its height as the tiles have it, by which it's told from others at a tile's edge.
    height: Option<u64>,
    shape: Shape,
    area_m2: f64,
    /// The stretches of each of its tile's sides inside it.
    crosses: [Vec<(f64, f64)>; 4],
    /// Its feature's number, or its place in its tile without one.
    id: u64,
}

/// Whether the tile has an apron.
fn has_apron(tile: &VectorTile) -> bool {
    tile.aeroways.iter().any(|way| {
        way.attributes.class.as_deref() == Some("apron") && matches!(way.geometry, Geometry::Polygons(_))
    })
}

fn usable(extent: u32) -> bool {
    extent > 0 && extent <= 1 << 20
}

/// The footprints of `tile` low enough, standing on the ground and not too small by themselves where no
/// edge cuts them; `cut` for only those its edges cut.
fn pieces(tile: &VectorTile, square: Square, cut: bool) -> Vec<Piece> {
    let mut out = Vec::new();
    for (index, feature) in tile.buildings.iter().enumerate() {
        let attributes = &feature.attributes;
        if attributes.hide_3d == Some(true)
            || !usable(feature.extent)
            || attributes.render_min_height.is_some_and(|h| h > 0.0)
            || attributes.render_height.is_some_and(|h| h > TALLEST_M)
        {
            continue;
        }
        let Geometry::Polygons(polygons) = &feature.geometry else { continue };
        let frame = Frame { corner: square.corner, unit_m: square.wide / f64::from(feature.extent) };
        for (part, polygon) in polygons.iter().enumerate() {
            // Most are houses, told by the box round them before any more is worked out.
            let (low, high) = polygon
                .exterior
                .iter()
                .map(|&p| frame.place(p))
                .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(low, high), p| (low.min(p), high.max(p)));
            let crossing = (0..4).any(|side| {
                let (axis, at) = square.side(side);
                low[axis] <= at && high[axis] > at
            });
            if !crossing && (cut || (high - low).element_product() < LEAST_M2) {
                continue;
            }
            let rings = std::iter::once(&polygon.exterior).chain(&polygon.holes);
            let Some(shape) = Shape::new(rings, frame) else { continue };
            let crosses = [0, 1, 2, 3].map(|side| shape.stretches(square, side));
            if cut && crosses.iter().all(Vec::is_empty) {
                continue;
            }
            out.push(Piece {
                at: (index, part),
                height: attributes.render_height.map(f64::to_bits),
                area_m2: shape.area_in(square) * square.area,
                id: feature.id.unwrap_or(u64::from(feature.ordinal)),
                shape,
                crosses,
            });
        }
    }
    out
}

/// The airport buildings of `tile`, by (feature, part) in `tile.buildings`, with those of the eight
/// tiles around it that are at hand.
pub(crate) fn airside(tile: &VectorTile, neighbours: &[&VectorTile]) -> FoundBuildings {
    let mut found = BTreeMap::new();
    if !has_apron(tile) && !neighbours.iter().any(|t| has_apron(t)) {
        return found;
    }
    let across = 1_i64 << tile.key.z;
    let own_wide = |t: &VectorTile| 40_075_016.686 * geo(t.key, DVec2::splat(0.5), 1).0.cos() / across as f64;
    let wide = own_wide(tile);
    // The tiles by how they lie from this one, east and south, the antimeridian no edge.
    let around: BTreeMap<(i64, i64), (&VectorTile, Square)> = std::iter::once(tile)
        .chain(neighbours.iter().copied())
        .map(|t| {
            let east =
                (i64::from(t.key.x) - i64::from(tile.key.x) + across / 2).rem_euclid(across) - across / 2;
            let south = i64::from(t.key.y) - i64::from(tile.key.y);
            let corner = DVec2::new(east as f64, south as f64) * wide;
            ((east, south), (t, Square { corner, wide, area: (own_wide(t) / wide).powi(2) }))
        })
        .collect();
    let mut aprons = Vec::new();
    let mut gates = Vec::new();
    for (t, square) in around.values() {
        for way in t.aeroways.iter().filter(|way| usable(way.extent)) {
            let frame = Frame { corner: square.corner, unit_m: wide / f64::from(way.extent) };
            match (way.attributes.class.as_deref(), &way.geometry) {
                (Some("apron"), Geometry::Polygons(polygons)) => aprons.extend(
                    polygons
                        .iter()
                        .filter_map(|p| Shape::new(std::iter::once(&p.exterior).chain(&p.holes), frame)),
                ),
                (Some("gate"), Geometry::Points(points)) => {
                    gates.extend(points.iter().map(|&p| frame.place(p)));
                }
                _ => {}
            }
        }
    }
    let mine = pieces(tile, around[&(0, 0)].1, false);
    // The neighbours' cut pieces, once one is asked for.
    let mut others: BTreeMap<(i64, i64), Vec<Piece>> = BTreeMap::new();
    if mine.iter().any(|p| p.crosses.iter().any(|stretches| !stretches.is_empty())) {
        for (&at, (t, square)) in around.iter().filter(|(at, _)| **at != (0, 0)) {
            others.insert(at, pieces(t, *square, true));
        }
    }
    let mut judged = BTreeSet::new();
    for first in 0..mine.len() {
        if !judged.insert(first) {
            continue;
        }
        // The whole: this piece and those joined to it over the tiles' edges.
        let mut whole = vec![((0, 0), first)];
        let mut next = 0;
        while let Some(&(at, index)) = whole.get(next) {
            next += 1;
            let of = |at: (i64, i64)| if at == (0, 0) { Some(&mine) } else { others.get(&at) };
            let piece = &of(at).expect("a tile a piece came from")[index];
            for (side, over) in OVER.iter().enumerate() {
                let stretches = &piece.crosses[side];
                if stretches.is_empty() {
                    continue;
                }
                let beside = (at.0 + over.0, at.1 + over.1);
                for (i, other) in of(beside).into_iter().flatten().enumerate() {
                    let joins =
                        other.height == piece.height && same_stretches(stretches, &other.crosses[side ^ 1]);
                    if joins && !whole.contains(&(beside, i)) {
                        whole.push((beside, i));
                    }
                }
            }
        }
        // In the same order from whichever tile it's judged.
        whole.sort_by_key(|&(at, i)| (around[&at].0.key, i));
        let parts: Vec<&Piece> =
            whole.iter().map(|&(at, i)| if at == (0, 0) { &mine[i] } else { &others[&at][i] }).collect();
        judged.extend(whole.iter().filter(|(at, _)| *at == (0, 0)).map(|&(_, i)| i));
        let area_m2: f64 = parts.iter().map(|p| p.area_m2).sum();
        if area_m2 < LEAST_M2
            || !parts.iter().any(|p| aprons.iter().any(|apron| p.shape.near(apron, APRON_M)))
        {
            continue;
        }
        let gate = parts.iter().any(|p| gates.iter().any(|&g| p.shape.near_point(g, GATE_M)));
        let kind = if gate { Airside::Terminal } else { Airside::Hangar };
        for &(_, i) in whole.iter().filter(|(at, _)| *at == (0, 0)) {
            found.insert(mine[i].at, Found { kind, area_m2, first: (parts[0].id, parts[0].at.1) });
        }
    }
    found
}

/// Whether two footprints cross an edge at the same place: both inside it over half the shorter's length.
fn same_stretches(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    let length = |stretches: &[(f64, f64)]| stretches.iter().map(|s| s.1 - s.0).sum::<f64>();
    let both: f64 =
        a.iter().flat_map(|a| b.iter().map(move |b| (a.1.min(b.1) - a.0.max(b.0)).max(0.0))).sum();
    both > 0.0 && both > 0.5 * length(a).min(length(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_world::{
        tiles::TileKey,
        vector::{Aeroway, Building, Polygon, VectorFeature, decode_tile},
    };

    const EXTENT: u32 = 4096;

    /// Metres to a tile unit at Logan: 0.441.
    fn unit_m() -> f64 {
        let (lat, _) = geo(empty().key, DVec2::splat(2048.0), EXTENT);
        40_075_016.686 * lat.cos() / (16384.0 * f64::from(EXTENT))
    }

    fn empty() -> VectorTile {
        decode_tile(TileKey { z: 14, x: 4960, y: 6059 }, "test", &[]).unwrap()
    }

    /// A rectangle `w` by `h` metres, its corner `x`, `y` metres into the tile.
    fn rectangle([x, y, w, h]: [f64; 4]) -> Vec<Point> {
        let at =
            |x: f64, y: f64| Point { x: (x / unit_m()).round() as i32, y: (y / unit_m()).round() as i32 };
        vec![at(x, y), at(x + w, y), at(x + w, y + h), at(x, y + h)]
    }

    fn polygon(exterior: Vec<Point>, holes: Vec<Vec<Point>>) -> Geometry {
        Geometry::Polygons(vec![Polygon { exterior, holes }])
    }

    fn building(tile: &mut VectorTile, at: [f64; 4], height: Option<f64>) {
        tile.buildings.push(VectorFeature {
            id: Some(tile.buildings.len() as u64),
            ordinal: 0,
            extent: EXTENT,
            geometry: polygon(rectangle(at), Vec::new()),
            attributes: Building { render_height: height, ..Building::default() },
        });
    }

    fn way(tile: &mut VectorTile, class: &str, geometry: Geometry) {
        tile.aeroways.push(VectorFeature {
            id: None,
            ordinal: 0,
            extent: EXTENT,
            geometry,
            attributes: Aeroway { class: Some(class.into()), reference: None },
        });
    }

    fn gate(tile: &mut VectorTile, x: f64, y: f64) {
        let at = rectangle([x, y, 1.0, 1.0])[0];
        way(tile, "gate", Geometry::Points(vec![at]));
    }

    /// An apron 200 m square, 500 m into the tile.
    fn apron(tile: &mut VectorTile) {
        way(tile, "apron", polygon(rectangle([500.0, 500.0, 200.0, 200.0]), Vec::new()));
    }

    fn kind(at: [f64; 4], height: Option<f64>, more: impl Fn(&mut VectorTile)) -> Option<Airside> {
        let mut tile = empty();
        apron(&mut tile);
        building(&mut tile, at, height);
        more(&mut tile);
        airside(&tile, &[]).get(&(0, 0)).map(|f| f.kind)
    }

    #[test]
    fn a_big_low_building_beside_an_apron_is_an_airport_building() {
        let none = |_: &mut VectorTile| {};
        // 40 by 40 m, its wall 15 m and 25 m from the apron, and on it.
        assert_eq!(kind([715.0, 550.0, 40.0, 40.0], Some(9.0), none), Some(Airside::Hangar));
        assert_eq!(kind([725.0, 550.0, 40.0, 40.0], Some(9.0), none), None);
        assert_eq!(kind([580.0, 580.0, 40.0, 40.0], Some(9.0), none), Some(Airside::Hangar));
        // One that holds the whole apron, and one lying across it with no corner in it.
        assert_eq!(kind([400.0, 400.0, 400.0, 400.0], Some(9.0), none), Some(Airside::Hangar));
        assert_eq!(kind([450.0, 580.0, 300.0, 40.0], Some(9.0), none), Some(Airside::Hangar));
        // Off the apron's corner by 15 m each way, 21 m away: its box is near enough and it isn't.
        assert_eq!(kind([715.0, 715.0, 40.0, 40.0], Some(9.0), none), None);
        // 27 by 27 m is 729 m², 29 by 29 m 841.
        assert_eq!(kind([705.0, 550.0, 27.0, 27.0], Some(9.0), none), None);
        assert_eq!(kind([705.0, 550.0, 29.0, 29.0], Some(9.0), none), Some(Airside::Hangar));
        assert_eq!(kind([705.0, 550.0, 40.0, 40.0], Some(30.0), none), Some(Airside::Hangar));
        assert_eq!(kind([705.0, 550.0, 40.0, 40.0], Some(31.0), none), None);
        // One nobody gave any height is still one, and a part on a raised base or hidden isn't.
        assert_eq!(kind([705.0, 550.0, 40.0, 40.0], None, none), Some(Airside::Hangar));
        let raised = |t: &mut VectorTile| t.buildings[0].attributes.render_min_height = Some(4.0);
        assert_eq!(kind([705.0, 550.0, 40.0, 40.0], Some(9.0), raised), None);
        let hidden = |t: &mut VectorTile| t.buildings[0].attributes.hide_3d = Some(true);
        assert_eq!(kind([705.0, 550.0, 40.0, 40.0], Some(9.0), hidden), None);
        // Only an apron makes one: not a taxiway or the airport's own ground, with an apron elsewhere.
        let mut tile = empty();
        way(&mut tile, "apron", polygon(rectangle([1500.0, 1500.0, 200.0, 200.0]), Vec::new()));
        building(&mut tile, [705.0, 550.0, 40.0, 40.0], Some(9.0));
        for class in ["aerodrome", "taxiway", "runway"] {
            way(&mut tile, class, polygon(rectangle([500.0, 500.0, 200.0, 200.0]), Vec::new()));
        }
        assert!(airside(&tile, &[]).is_empty());
    }

    /// An apron's hole isn't apron: a building in the middle of a wide one stands apart from it.
    #[test]
    fn a_building_in_an_aprons_hole_goes_by_the_holes_edge() {
        let ring = |hole: [f64; 4]| {
            let mut tile = empty();
            let outside = rectangle([400.0, 400.0, 400.0, 400.0]);
            way(&mut tile, "apron", polygon(outside, vec![rectangle(hole)]));
            building(&mut tile, [580.0, 580.0, 40.0, 40.0], Some(9.0));
            airside(&tile, &[]).len()
        };
        assert_eq!(ring([500.0, 500.0, 200.0, 200.0]), 0);
        assert_eq!(ring([570.0, 570.0, 60.0, 60.0]), 1);
    }

    #[test]
    fn a_gate_at_its_walls_makes_it_a_terminal() {
        let at = [715.0, 550.0, 40.0, 40.0];
        assert_eq!(kind(at, Some(9.0), |t| gate(t, 680.0, 570.0)), Some(Airside::Terminal));
        assert_eq!(kind(at, Some(9.0), |t| gate(t, 670.0, 570.0)), Some(Airside::Hangar));
        assert_eq!(kind(at, Some(9.0), |t| gate(t, 735.0, 570.0)), Some(Airside::Terminal));
        // A gate alone, with no apron, says nothing.
        let mut tile = empty();
        building(&mut tile, at, Some(9.0));
        gate(&mut tile, 720.0, 570.0);
        assert!(airside(&tile, &[]).is_empty());
    }

    #[test]
    fn only_a_height_nobody_mapped_is_replaced() {
        assert_eq!(Airside::Terminal.height(5.0, 77_000.0), 12.0);
        assert_eq!(Airside::Terminal.height(5.1, 77_000.0), 5.1);
        assert_eq!(Airside::Hangar.height(9.0, 10_000.0), 9.0);
        assert_eq!(Airside::Hangar.height(5.0, 2_500.0), 10.0);
        assert_eq!(Airside::Hangar.height(5.0, 40_000.0), 18.0);
        assert!((Airside::Hangar.height(5.0, 800.0) - 7.394).abs() < 1e-3);
    }

    /// The tile at Logan and one `east`, `south` of it, both empty.
    fn beside(east: i64, south: i64) -> VectorTile {
        let key = empty().key;
        let at = |v: u32, by: i64| u32::try_from(i64::from(v) + by).unwrap();
        decode_tile(TileKey { z: 14, x: at(key.x, east), y: at(key.y, south) }, "test", &[]).unwrap()
    }

    /// A tile's width, metres.
    fn wide() -> f64 {
        unit_m() * f64::from(EXTENT)
    }

    /// A building lying over this tile's eastern edge: `mine` metres of it here and `theirs` in the
    /// next, 40 m deep, each tile holding 28 m past its edge as the real ones do.
    fn over_the_edge(mine: f64, theirs: f64, heights: [Option<f64>; 2]) -> [VectorTile; 2] {
        let (mut here, mut next) = (empty(), beside(1, 0));
        building(&mut here, [wide() - mine, 550.0, mine + theirs.min(28.0), 40.0], heights[0]);
        building(&mut next, [-mine.min(28.0), 550.0, mine.min(28.0) + theirs, 40.0], heights[1]);
        [here, next]
    }

    fn both([here, next]: &[VectorTile; 2]) -> [Option<Found>; 2] {
        [airside(here, &[next]), airside(next, &[here])].map(|f| f.get(&(0, 0)).copied())
    }

    #[test]
    fn a_building_over_a_tiles_edge_is_judged_whole_from_both_sides() {
        let low = Some(9.0);
        // 10 m of it here, 400 m², and 60 m in the next tile, where the apron is, at its far end.
        let mut tiles = over_the_edge(10.0, 60.0, [low; 2]);
        way(&mut tiles[1], "apron", polygon(rectangle([70.0, 500.0, 200.0, 200.0]), Vec::new()));
        let [a, b] = both(&tiles).map(|f| f.expect("an airport building"));
        assert_eq!((a.kind, b.kind), (Airside::Hangar, Airside::Hangar));
        // Its area is the whole's, the strip both tiles hold counted once.
        assert!((a.area_m2 - 2800.0).abs() < 25.0 && (a.area_m2 - b.area_m2).abs() < 3.0, "{a:?} {b:?}");
        // Alone, this side's piece is too small, and the other's is still one.
        assert!(airside(&tiles[0], &[]).is_empty());
        assert_eq!(airside(&tiles[1], &[]).len(), 1);
        // A gate this side makes both a terminal.
        gate(&mut tiles[0], wide() - 40.0, 570.0);
        assert_eq!(both(&tiles).map(|f| f.map(|f| f.kind)), [Some(Airside::Terminal); 2]);
        // Another building of its height, over the edge 100 m along, isn't joined to it.
        let mut two = over_the_edge(10.0, 60.0, [low; 2]);
        building(&mut two[1], [-10.0, 700.0, 70.0, 40.0], low);
        two[1].buildings.remove(0);
        way(&mut two[1], "apron", polygon(rectangle([70.0, 650.0, 200.0, 200.0]), Vec::new()));
        assert_eq!(both(&two).map(|f| f.is_some()), [false, true]);
        // Both sides name the same first piece, which gives the whole its looks.
        let mut tiles = over_the_edge(10.0, 60.0, [low; 2]);
        way(&mut tiles[1], "apron", polygon(rectangle([70.0, 500.0, 200.0, 200.0]), Vec::new()));
        (tiles[0].buildings[0].id, tiles[1].buildings[0].id) = (Some(7), Some(9));
        assert_eq!(both(&tiles).map(|f| f.map(|f| f.first)), [Some((7, 0)); 2]);
        // Two buildings of other heights meet at the edge and aren't one.
        let mut apart = over_the_edge(10.0, 60.0, [Some(12.0), low]);
        way(&mut apart[1], "apron", polygon(rectangle([70.0, 500.0, 200.0, 200.0]), Vec::new()));
        assert_eq!(both(&apart).map(|f| f.is_some()), [false, true]);
    }

    /// A U whose arms cross the tile's edge, and a shed over it between them, 5 m from either.
    #[test]
    fn a_shed_between_a_us_arms_isnt_part_of_it() {
        let low = Some(9.0);
        let (mut here, mut next) = (empty(), beside(1, 0));
        let corner = wide() - 60.0;
        building(&mut here, [corner, 500.0, 88.0, 20.0], low);
        let mut u = rectangle([corner, 500.0, 88.0, 20.0]);
        let at = |x: f64, y: f64| rectangle([x, y, 1.0, 1.0])[0];
        u.splice(3.., [at(corner + 20.0, 520.0), at(corner + 20.0, 560.0), at(corner + 88.0, 560.0)]);
        u.extend([at(corner + 88.0, 580.0), at(corner, 580.0)]);
        here.buildings[0].geometry = polygon(u, Vec::new());
        // Its arms go on 40 m into the next tile, and the shed there is 30 by 30 m, a third of it here.
        building(&mut here, [wide() - 10.0, 525.0, 38.0, 30.0], low);
        building(&mut next, [-28.0, 500.0, 68.0, 20.0], low);
        building(&mut next, [-28.0, 560.0, 68.0, 20.0], low);
        building(&mut next, [-10.0, 525.0, 30.0, 30.0], low);
        way(&mut here, "apron", polygon(rectangle([corner - 120.0, 500.0, 100.0, 80.0]), Vec::new()));
        let (a, b) = (airside(&here, &[&next]), airside(&next, &[&here]));
        assert_eq!(a.keys().collect::<Vec<_>>(), [&(0, 0)], "{a:?}");
        assert_eq!(b.keys().collect::<Vec<_>>(), [&(0, 0), &(1, 0)], "{b:?}");
        // 60 by 80 m less the yard's 40 by 40, and two arms of 40 by 20, to a quarter of a unit (0.11 m)
        // along its 520 m of walls. The shed would add 900.
        assert!(a.values().chain(b.values()).all(|f| (f.area_m2 - 4800.0).abs() < 60.0), "{a:?} {b:?}");
    }

    #[test]
    fn an_apron_in_the_next_tile_counts_where_it_lies() {
        // The building's wall is 10 m from this tile's edge, and the apron starts 5 m past it, or 15.
        for (south, starts, near) in [(0, 5.0, true), (0, 15.0, false), (1, 5.0, true), (1, 15.0, false)] {
            let mut here = empty();
            let (east, over) = (1 - south, wide() - 50.0);
            let at = if south == 0 { [over, 550.0, 40.0, 40.0] } else { [550.0, over, 40.0, 40.0] };
            building(&mut here, at, Some(9.0));
            let mut next = beside(east, south);
            let apron =
                if south == 0 { [starts, 500.0, 200.0, 200.0] } else { [500.0, starts, 200.0, 200.0] };
            way(&mut next, "apron", polygon(rectangle(apron), Vec::new()));
            assert_eq!(airside(&here, &[&next]).len(), usize::from(near), "{south} {starts}");
            // The same apron in a tile on another side is nowhere near.
            let mut far = beside(-east, -south);
            far.aeroways = std::mem::take(&mut next.aeroways);
            assert!(airside(&here, &[&far]).is_empty());
        }
    }

    /// Every airport building in the cached tiles, for checking against the design note's script: from
    /// `VFS_TILE_DIR` as tests.rs's `measure_the_cached_tiles` reads it, into `VFS_AIRSIDE_OUT`.
    #[test]
    #[ignore = "reads a local tile cache"]
    fn list_the_cached_tiles_airport_buildings() {
        use std::fmt::Write as _;
        let (Ok(root), Ok(out)) = (std::env::var("VFS_TILE_DIR"), std::env::var("VFS_AIRSIDE_OUT")) else {
            panic!("set VFS_TILE_DIR and VFS_AIRSIDE_OUT");
        };
        let mut tiles = BTreeMap::new();
        for x in std::fs::read_dir(&root).unwrap().flatten() {
            for y in std::fs::read_dir(x.path()).unwrap().flatten() {
                let name = y.file_name().to_string_lossy().into_owned();
                let Some(Ok(ty)) = name.strip_suffix(".vft").map(str::parse) else { continue };
                let tx = x.file_name().to_string_lossy().parse().unwrap();
                let bytes = std::fs::read(y.path()).unwrap();
                let n = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
                let key = TileKey { z: 14, x: tx, y: ty };
                tiles.insert((tx, ty), decode_tile(key, "list", &bytes[4 + n..]).unwrap());
            }
        }
        let mut text = String::new();
        for (&(x, y), tile) in &tiles {
            let around: Vec<&VectorTile> =
                tile.key.neighbours().filter_map(|k| tiles.get(&(k.x, k.y))).collect();
            for ((index, part), found) in airside(tile, &around) {
                let feature = &tile.buildings[index];
                let Geometry::Polygons(polygons) = &feature.geometry else { unreachable!() };
                let (id, p) = (feature.id.unwrap_or(0), polygons[part].exterior[0]);
                writeln!(text, "{x} {y} {id} {} {} {:?} {:.0}", p.x, p.y, found.kind, found.area_m2).unwrap();
            }
        }
        std::fs::write(out, text).unwrap();
    }
}
