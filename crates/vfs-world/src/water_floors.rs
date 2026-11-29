//! Water floors (docs/design/water-ground.md): the drawn water's own surface, per z14 tile, under
//! which the terrain holds its drawn ground. The elevation and OpenStreetMap's water don't agree
//! everywhere: over Fort Point Channel, Boston, the ground stands above the drawn water over 55% of
//! the channel, so the terrain hid the water and the photograph showed. The scenery hands each
//! near tile's water triangles here as it builds them; the terrain reads them as it builds a node.
//! Render only: the surface, its samples, physics and replays never see them. The store stands
//! apart from `SurfaceSnapshot`, so a tile's water changing neither bumps the surface's revision
//! (which would wake every scenery tile) nor rebuilds terrain nodes it doesn't touch.

use crate::tiles::TileKey;
use std::{
    collections::BTreeMap,
    hash::{Hash, Hasher},
    sync::{
        Arc, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};

/// The zoom of the tiles floors are kept by: the scenery's.
pub const FLOOR_ZOOM: u8 = 14;
/// How far under the water's surface the ground is held.
pub const WATER_FLOOR_M: f64 = 0.1;
/// Piers and wharves built out over the sea lie inside its polygon, and the vector tiles' pier
/// areas aren't decoded yet: ground standing more than this over the sea keeps its height. A
/// stand-in until they are (Antigravity's review: per grid point, as one sea triangle can span
/// open water and a wharf's edge).
pub const PIER_RISE_M: f64 = 3.0;
/// A tile's 4 096 units, in cells of 512 for the lookup.
const EXTENT: f32 = 4096.0;
const CELLS: usize = 8;

/// One triangle of drawn water: its corners in its tile's 4 096 units, the water's surface there
/// over mean sea level, and whether it is the sea.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloorTriangle {
    pub xy: [[f32; 2]; 3],
    pub msl: [f32; 3],
    pub ocean: bool,
}

/// A tile's floors: its triangles, their boxes, which of them reach each cell, and a hash of them.
struct TileFloors {
    triangles: Vec<FloorTriangle>,
    boxes: Vec<[f32; 4]>,
    cells: Vec<Vec<u32>>,
    hash: u64,
}

impl TileFloors {
    fn new(triangles: Vec<FloorTriangle>) -> Self {
        let mut hasher = std::hash::DefaultHasher::new();
        for t in &triangles {
            for v in t.xy.iter().flatten().chain(&t.msl) {
                v.to_bits().hash(&mut hasher);
            }
            t.ocean.hash(&mut hasher);
        }
        let boxes: Vec<[f32; 4]> = triangles
            .iter()
            .map(|t| {
                let xs = t.xy.map(|p| p[0]);
                let ys = t.xy.map(|p| p[1]);
                [
                    xs.into_iter().fold(f32::INFINITY, f32::min),
                    ys.into_iter().fold(f32::INFINITY, f32::min),
                    xs.into_iter().fold(f32::NEG_INFINITY, f32::max),
                    ys.into_iter().fold(f32::NEG_INFINITY, f32::max),
                ]
            })
            .collect();
        let mut cells = vec![Vec::new(); CELLS * CELLS];
        let cell = |c: f32| ((c / EXTENT * CELLS as f32).floor().clamp(0.0, (CELLS - 1) as f32)) as usize;
        for (i, b) in boxes.iter().enumerate() {
            for cy in cell(b[1])..=cell(b[3]) {
                for cx in cell(b[0])..=cell(b[2]) {
                    cells[cy * CELLS + cx].push(i as u32);
                }
            }
        }
        Self { triangles, boxes, cells, hash: hasher.finish() }
    }

    /// The water over point `(x, y)` of the tile, the lowest where triangles overlap, and whether
    /// all of it there is the sea.
    fn water(&self, x: f32, y: f32) -> Option<(f64, bool)> {
        let cell = |c: f32| ((c / EXTENT * CELLS as f32).floor().clamp(0.0, (CELLS - 1) as f32)) as usize;
        let mut found: Option<(f64, bool)> = None;
        for &i in &self.cells[cell(y) * CELLS + cell(x)] {
            let b = self.boxes[i as usize];
            if x < b[0] || x > b[2] || y < b[1] || y > b[3] {
                continue;
            }
            let t = &self.triangles[i as usize];
            let [a, b, c] = t.xy.map(|p| [f64::from(p[0]), f64::from(p[1])]);
            let (px, py) = (f64::from(x), f64::from(y));
            let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
            if det.abs() < 1e-12 {
                continue;
            }
            let l0 = ((b[1] - c[1]) * (px - c[0]) + (c[0] - b[0]) * (py - c[1])) / det;
            let l1 = ((c[1] - a[1]) * (px - c[0]) + (a[0] - c[0]) * (py - c[1])) / det;
            let l2 = 1.0 - l0 - l1;
            const EDGE: f64 = -1e-6;
            // Written so a point of NaN is never inside.
            if !(l0 >= EDGE && l1 >= EDGE && l2 >= EDGE) {
                continue;
            }
            let msl = l0 * f64::from(t.msl[0]) + l1 * f64::from(t.msl[1]) + l2 * f64::from(t.msl[2]);
            found = Some(match found {
                Some((w, ocean)) => (w.min(msl), ocean && t.ocean),
                None => (msl, t.ocean),
            });
        }
        found
    }
}

/// The drawn water of the scenery's near tiles, shared by the scenery (which writes it) and the
/// terrain (which reads it).
#[derive(Default)]
pub struct WaterFloors {
    tiles: RwLock<BTreeMap<TileKey, Arc<TileFloors>>>,
    revision: AtomicU64,
}

impl std::fmt::Debug for WaterFloors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WaterFloors").field("revision", &self.revision()).finish_non_exhaustive()
    }
}

impl WaterFloors {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    /// Counts every change, so a reader can tell when to look again.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
    /// Replaces tile `key`'s water with `triangles` (none drops it). The same water again changes
    /// nothing, so a tile built again as it was doesn't rebuild the terrain under it.
    pub fn set(&self, key: TileKey, triangles: Vec<FloorTriangle>) {
        if key.z != FLOOR_ZOOM {
            return;
        }
        let mut tiles = self.tiles.write().unwrap_or_else(|p| p.into_inner());
        if triangles.is_empty() {
            if tiles.remove(&key).is_some() {
                self.revision.fetch_add(1, Ordering::AcqRel);
            }
            return;
        }
        let floors = TileFloors::new(triangles);
        if tiles.get(&key).is_some_and(|old| old.hash == floors.hash) {
            return;
        }
        tiles.insert(key, Arc::new(floors));
        self.revision.fetch_add(1, Ordering::AcqRel);
    }
    /// Keeps only the tiles `keep` holds.
    pub fn retain(&self, keep: impl Fn(&TileKey) -> bool) {
        let mut tiles = self.tiles.write().unwrap_or_else(|p| p.into_inner());
        let before = tiles.len();
        tiles.retain(|k, _| keep(k));
        if tiles.len() != before {
            self.revision.fetch_add(1, Ordering::AcqRel);
        }
    }
    /// A hash of tile `key`'s water, if it has any.
    pub fn hash(&self, key: TileKey) -> Option<u64> {
        self.tiles.read().unwrap_or_else(|p| p.into_inner()).get(&key).map(|t| t.hash)
    }
    /// The tile a point lies in, by its Web Mercator `u` and `v` (0 to 1 east and south).
    pub fn tile_at(u: f64, v: f64) -> TileKey {
        let n = f64::from(1_u32 << FLOOR_ZOOM);
        let cell = |c: f64| (c * n).floor().clamp(0.0, n - 1.0) as u32;
        TileKey { z: FLOOR_ZOOM, x: cell(u.rem_euclid(1.0)), y: cell(v) }
    }
    /// The ground at Web Mercator `(u, v)`, `msl` metres over mean sea level, held
    /// `WATER_FLOOR_M` under any drawn water over it: unless that is the sea and the ground
    /// stands more than `PIER_RISE_M` over it.
    pub fn hold(&self, u: f64, v: f64, msl: f64) -> f64 {
        self.hold_ellipsoid(u, v, msl, || 0.0)
    }
    /// [`Self::hold`] for a height over the ellipsoid, the geoid there worked out only where
    /// water lies.
    pub fn hold_ellipsoid(&self, u: f64, v: f64, height: f64, geoid: impl FnOnce() -> f64) -> f64 {
        let Some((water, ocean)) = self.water(u, v) else { return height };
        let geoid = geoid();
        let msl = height - geoid;
        if ocean && msl > water + PIER_RISE_M {
            return height;
        }
        msl.min(water - WATER_FLOOR_M) + geoid
    }
    /// The drawn water over Web Mercator `(u, v)`, the lowest where water overlaps, and whether all
    /// of it there is the sea.
    pub fn water(&self, u: f64, v: f64) -> Option<(f64, bool)> {
        let key = Self::tile_at(u, v);
        let floors = self.tiles.read().unwrap_or_else(|p| p.into_inner()).get(&key).cloned()?;
        let n = f64::from(1_u32 << FLOOR_ZOOM);
        let x = ((u.rem_euclid(1.0) * n - f64::from(key.x)) * f64::from(EXTENT)) as f32;
        let y = ((v * n - f64::from(key.y)) * f64::from(EXTENT)) as f32;
        floors.water(x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> TileKey {
        TileKey { z: 14, x: 4958, y: 6060 }
    }
    fn uv(key: TileKey, x: f64, y: f64) -> (f64, f64) {
        let n = f64::from(1_u32 << 14);
        ((f64::from(key.x) + x / 4096.0) / n, (f64::from(key.y) + y / 4096.0) / n)
    }
    /// A river square from (1 000, 1 000) to (2 000, 2 000), falling from 3 m on its west side to
    /// 2 m on its east.
    fn river() -> Vec<FloorTriangle> {
        let corner = |x: f32, y: f32| ([x, y], if x < 1500.0 { 3.0 } else { 2.0 });
        let quad =
            [corner(1000.0, 1000.0), corner(2000.0, 1000.0), corner(2000.0, 2000.0), corner(1000.0, 2000.0)];
        [[0, 1, 2], [0, 2, 3]]
            .map(|t| FloorTriangle { xy: t.map(|i| quad[i].0), msl: t.map(|i| quad[i].1), ocean: false })
            .to_vec()
    }

    /// Ground under the water is held a tenth of a metre under its surface, as the surface falls
    /// across it; ground already under it, and ground off it, keep their heights.
    #[test]
    fn ground_under_drawn_water_is_held_under_its_surface() {
        let floors = WaterFloors::new();
        floors.set(key(), river());
        let (u, v) = uv(key(), 1000.0, 1500.0);
        assert!((floors.hold(u, v, 5.0) - 2.9).abs() < 1e-6, "{}", floors.hold(u, v, 5.0));
        let (u, v) = uv(key(), 2000.0, 1500.0);
        assert!((floors.hold(u, v, 5.0) - 1.9).abs() < 1e-6);
        let (u, v) = uv(key(), 1500.0, 1500.0);
        assert!((floors.hold(u, v, 5.0) - 2.4).abs() < 1e-4);
        assert_eq!(floors.hold(u, v, -1.0), -1.0);
        let (u, v) = uv(key(), 900.0, 1500.0);
        assert_eq!(floors.hold(u, v, 5.0), 5.0);
        // No water at a point of NaN.
        assert_eq!(floors.water(f64::NAN, f64::NAN), None);
        // The next tile east, at the same place in it, has no water.
        let (u, v) = uv(TileKey { x: key().x + 1, ..key() }, 1500.0, 1500.0);
        assert_eq!(floors.hold(u, v, 5.0), 5.0);
    }

    /// The sea holds its ground under it, but not a pier or wharf standing more than 3 m over it.
    #[test]
    fn the_sea_leaves_piers_standing() {
        let floors = WaterFloors::new();
        let sea: Vec<FloorTriangle> =
            river().into_iter().map(|t| FloorTriangle { msl: [1.75; 3], ocean: true, ..t }).collect();
        floors.set(key(), sea);
        let (u, v) = uv(key(), 1500.0, 1500.0);
        assert!((floors.hold(u, v, 3.7) - 1.65).abs() < 1e-6);
        assert_eq!(floors.hold(u, v, 6.0), 6.0);
    }

    /// The same water again changes nothing; new water, or none, does, and only for its tile.
    #[test]
    fn only_a_change_counts() {
        let floors = WaterFloors::new();
        assert_eq!(floors.revision(), 0);
        floors.set(key(), river());
        let (revision, hash) = (floors.revision(), floors.hash(key()));
        assert!(revision > 0 && hash.is_some());
        floors.set(key(), river());
        assert_eq!((floors.revision(), floors.hash(key())), (revision, hash));
        let mut lower = river();
        lower[0].msl[0] = 2.5;
        floors.set(key(), lower);
        assert!(floors.revision() > revision && floors.hash(key()) != hash);
        let other = TileKey { y: key().y + 1, ..key() };
        assert_eq!(floors.hash(other), None);
        floors.retain(|k| *k == other);
        assert_eq!(floors.hash(key()), None);
        let revision = floors.revision();
        floors.set(key(), Vec::new());
        assert_eq!(floors.revision(), revision);
        // Only the scenery's zoom.
        floors.set(TileKey { z: 13, x: 2479, y: 3030 }, river());
        assert_eq!(floors.revision(), revision);
    }
}
