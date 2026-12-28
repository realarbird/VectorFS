//! One quadtree node's mesh: a regular grid in Web Mercator, lifted to ECEF from the shared
//! surface, with skirts hanging from its edges to hide cracks between levels of detail.

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use vfs_core::geodesy::to_ecef;
use vfs_core::types::TerrainSampler;
use vfs_world::error::WorldError;
use vfs_world::stream::ancestor;
use vfs_world::tiles::{CONTACT_ZOOM, TileKey, inverse_mercator_v};
use vfs_world::water_floors::FLOOR_ZOOM;
use vfs_world::{SurfaceSnapshot, WaterFloors};

/// Vertices along each edge. 32 cells, so each imagery texel row spans eight cells of 256 texels.
pub const GRID: usize = 33;
const EQUATOR_M: f64 = 40_075_016.686;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

pub struct Built {
    pub vertices: Vec<Vertex>,
    pub centre: DVec3,
    pub min_height: f32,
    pub max_height: f32,
    /// The elevation this mesh was built from, to tell when it is out of date.
    pub sources: Sources,
    /// The water floors it read, with their hashes (`floor_sources`).
    pub floors: Vec<(TileKey, Option<u64>)>,
    /// How far, metres, any of its grid's points lies from the strided grid's surface
    /// ([`coarse_surface_indices`]): what drawing it coarse into a shadow map would move it by.
    pub coarse_error: f32,
}

/// The source zoom of a node and its eight neighbours, row by row from the north-west, with
/// `None` past a pole. Edge normals sample the sides and bilinear samples at the corners reach
/// the diagonals, so a change to any of the nine changes the mesh.
pub type Sources = [Option<Option<u8>>; 9];
const CENTRE: usize = 4;

/// Latitude and longitude in radians at fraction `u` across the tile eastward and `v` southward.
pub fn grid_point(key: TileKey, u: f64, v: f64) -> (f64, f64) {
    let span = f64::from(1_u32 << key.z);
    let lat = inverse_mercator_v((f64::from(key.y) + v) / span);
    let lon = (f64::from(key.x) + u) / span * std::f64::consts::TAU - std::f64::consts::PI;
    (lat, lon)
}

/// Ground distance between neighbouring grid vertices at the node's centre.
pub fn spacing(key: TileKey) -> f64 {
    let (lat, _) = grid_point(key, 0.5, 0.5);
    EQUATOR_M * lat.cos() / f64::from(1_u32 << key.z) / (GRID - 1) as f64
}

pub fn ecef(lat: f64, lon: f64, height: f64) -> DVec3 {
    DVec3::from(to_ecef(lat, lon, height))
}

pub fn up(lat: f64, lon: f64) -> DVec3 {
    DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin())
}

/// The elevation tile this node wants: itself, or its ancestor at the contact zoom.
pub fn elevation_key(key: TileKey) -> TileKey {
    ancestor(key, CONTACT_ZOOM)
}

pub fn source_zoom(surface: &SurfaceSnapshot, key: TileKey) -> Option<u8> {
    let target = elevation_key(key);
    (0..=target.z).rev().find(|&z| surface.tiles().contains_key(&ancestor(target, z)))
}

pub fn sources(surface: &SurfaceSnapshot, key: TileKey) -> Sources {
    let n = 1_i64 << key.z;
    std::array::from_fn(|k| {
        let (dx, dy) = (k as i64 % 3 - 1, k as i64 / 3 - 1);
        let y = i64::from(key.y) + dy;
        (0..n).contains(&y).then(|| {
            let x = (i64::from(key.x) + dx).rem_euclid(n) as u32;
            source_zoom(surface, TileKey { z: key.z, x, y: y as u32 })
        })
    })
}

/// For the west, east, north and south edges, whether the neighbour's elevation is at least as
/// fine as the node's own, so edge normals may sample across it.
fn fine_edges(sources: &Sources) -> [bool; 4] {
    [3, 5, 1, 7].map(|k| sources[k].is_some_and(|zoom| Some(zoom) >= sources[CENTRE]))
}

/// Whether a mesh built from `built` stands on real elevation rather than the surface's fallback.
pub fn has_elevation(built: &Sources) -> bool {
    matches!(built[CENTRE], Some(Some(_)))
}

/// Whether a mesh built from `built` is out of date: any of the nine nodes it depends on has
/// gained or lost elevation since.
pub fn outdated(surface: &SurfaceSnapshot, key: TileKey, built: &Sources) -> bool {
    sources(surface, key) != *built
}

/// The water floors' tiles a node at `key` reads (vfs-world's `water_floors`), with their hashes
/// as they are now: the tile under it and those its edge samples reach past its sides. None for a
/// node coarser than the floors' tiles, which keeps its ground: its points lie tens of metres or
/// more apart, and it is drawn far off.
pub fn floor_sources(floors: &WaterFloors, key: TileKey) -> Vec<(TileKey, Option<u64>)> {
    if key.z < FLOOR_ZOOM {
        return Vec::new();
    }
    let n = f64::from(1_u32 << key.z);
    let step = 1.0 / (GRID - 1) as f64;
    let at =
        |fx: f64, fy: f64| WaterFloors::tile_at((f64::from(key.x) + fx) / n, (f64::from(key.y) + fy) / n);
    let mut keys =
        vec![at(0.5, 0.5), at(-step, 0.5), at(1.0 + step, 0.5), at(0.5, -step), at(0.5, 1.0 + step)];
    // The node's east and south edges lie on its neighbours' west and north ones, and where those
    // are a floor tile's, the points there are that tile's; and the edge samples at its corners
    // reach the tiles diagonally beyond them (`padded(-1, last)`, `padded(last, -1)` and those
    // past the south-east corner; Antigravity's review).
    keys.extend([at(1.0, 0.5), at(0.5, 1.0), at(1.0, 1.0)]);
    keys.extend([at(-step, 1.0), at(1.0, -step), at(1.0 + step, 1.0), at(1.0, 1.0 + step)]);
    keys.sort_unstable();
    keys.dedup();
    keys.into_iter().map(|k| (k, floors.hash(k))).collect()
}

pub fn build(surface: &SurfaceSnapshot, floors: &WaterFloors, key: TileKey) -> Result<Built, WorldError> {
    // Before the heights, so water that changes while they are worked out builds the node again.
    let floor_sources = floor_sources(floors, key);
    // A node none of whose floor tiles holds water reads none (a tile's water arriving changes
    // its hash from none, so the node is built again then).
    let held = floor_sources.iter().any(|(_, hash)| hash.is_some());
    let n = f64::from(1_u32 << key.z);
    // A point's height, held under the scenery's drawn water over it (render only).
    let hold = |fx: f64, fy: f64, lat: f64, lon: f64, height: f64| {
        if !held {
            return height;
        }
        let (u, v) = ((f64::from(key.x) + fx) / n, (f64::from(key.y) + fy) / n);
        floors.hold_ellipsoid(u, v, height, || surface.geoid(lat, lon))
    };
    let mut heights = surface.height_grid(key, GRID)?;
    if held {
        let last = (GRID - 1) as f64;
        for j in 0..GRID {
            for i in 0..GRID {
                let (fx, fy) = (i as f64 / last, j as f64 / last);
                let (lat, lon) = grid_point(key, fx, fy);
                let h = &mut heights[j * GRID + i];
                *h = hold(fx, fy, lat, lon, f64::from(*h)) as f32;
            }
        }
    }
    let (min_height, max_height) =
        heights.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &h| (lo.min(h), hi.max(h)));
    let (centre_lat, centre_lon) = grid_point(key, 0.5, 0.5);
    let centre = ecef(centre_lat, centre_lon, f64::from(0.5 * (min_height + max_height)));
    let last = (GRID - 1) as f64;

    let mut points = Vec::with_capacity(GRID * GRID);
    let mut ups = Vec::with_capacity(GRID * GRID);
    for j in 0..GRID {
        for i in 0..GRID {
            let (lat, lon) = grid_point(key, i as f64 / last, j as f64 / last);
            points.push(ecef(lat, lon, f64::from(heights[j * GRID + i])));
            ups.push(up(lat, lon));
        }
    }
    let at = |i: usize, j: usize| points[j * GRID + i];
    // Points just outside the node give edge vertices the same centred differences as the
    // interior, so neighbouring nodes agree on edge normals and shading has no seams. That holds
    // only where the neighbour's elevation is as fine as ours; mixing in a coarser ancestor's
    // heights would bend the edge, so there the edge extrapolates from inside instead.
    let zoom = key.z.min(CONTACT_ZOOM);
    let sources = sources(surface, key);
    let [west, east, north, south] = fine_edges(&sources);
    let side = GRID as isize;
    let padded = |i: isize, j: isize| {
        let inside = |k: isize| (0..side).contains(&k);
        if inside(i) && inside(j) {
            return at(i as usize, j as usize);
        }
        let sample = (i < 0 && west) || (i == side && east) || (j < 0 && north) || (j == side && south);
        if sample {
            let (fx, fy) = (i as f64 / last, j as f64 / last);
            let (lat, lon) = grid_point(key, fx, fy);
            let height = surface.drawn_ellipsoid(lat, lon, zoom);
            return ecef(lat, lon, hold(fx, fy, lat, lon, height));
        }
        // Continue the slope across the edge: the edge point plus its step inward, reversed.
        let (ei, ej) = (i.clamp(0, side - 1) as usize, j.clamp(0, side - 1) as usize);
        let (ii, ij) = ((ei as isize + ei as isize - i) as usize, (ej as isize + ej as isize - j) as usize);
        at(ei, ej) * 2.0 - at(ii, ij)
    };
    let mut vertices = Vec::with_capacity(GRID * GRID + 4 * GRID);
    for j in 0..GRID {
        for i in 0..GRID {
            let (x, y) = (i as isize, j as isize);
            let east = padded(x + 1, y) - padded(x - 1, y);
            let south = padded(x, y + 1) - padded(x, y - 1);
            let mut normal = south.cross(east).normalize_or(ups[j * GRID + i]);
            if normal.dot(ups[j * GRID + i]) < 0.0 {
                normal = -normal;
            }
            vertices.push(Vertex {
                position: (at(i, j) - centre).as_vec3().to_array(),
                normal: normal.as_vec3().to_array(),
                uv: [i as f32 / last as f32, j as f32 / last as f32],
            });
        }
    }
    let depth = spacing(key) * 4.0 + 10.0;
    for index in edge_indices() {
        let mut vertex = vertices[index as usize];
        let lowered = at(index as usize % GRID, index as usize / GRID) - ups[index as usize] * depth;
        vertex.position = (lowered - centre).as_vec3().to_array();
        vertices.push(vertex);
    }
    let coarse_error = coarse_error(&points) as f32;
    Ok(Built { vertices, centre, min_height, max_height, sources, floors: floor_sources, coarse_error })
}

/// Grid indices of the four edges, each running in one direction, in skirt vertex order.
fn edge_indices() -> impl Iterator<Item = u32> {
    let n = GRID as u32;
    let top = 0..n;
    let bottom = (0..n).map(move |i| (n - 1) * n + i);
    let left = (0..n).map(move |j| j * n);
    let right = (0..n).map(move |j| j * n + n - 1);
    top.chain(bottom).chain(left).chain(right)
}

/// How many of [`indices`] draw the grid itself; the skirts follow.
pub const SURFACE_INDICES: u32 = ((GRID - 1) * (GRID - 1) * 6) as u32;

/// Vertex stride for the coarse shadow surface: every second vertex along both axes (16x16 cells,
/// 512 triangles) over the same [`GRID`]x[`GRID`] vertex buffer.
pub const COARSE_STRIDE: usize = 2;
const _: () = assert!((GRID - 1).is_multiple_of(COARSE_STRIDE));

/// How many indices [`coarse_surface_indices`] returns: 16x16 cells, no skirts.
pub const COARSE_SURFACE_INDICES: u32 =
    (((GRID - 1) / COARSE_STRIDE) * ((GRID - 1) / COARSE_STRIDE) * 6) as u32;

/// The largest distance from a point of the `GRID` x `GRID` grid `points` (row by row) to the
/// surface of the strided grid over it, as [`coarse_surface_indices`] triangulates it: each
/// `COARSE_STRIDE` x `COARSE_STRIDE` cell as the triangles (a, c, b) and (b, c, d), a its north-west corner, b north-east, c
/// south-west, d south-east. The points on the strided grid lie on it; the others are measured
/// from the triangle under them, by their place in the cell.
pub fn coarse_error(points: &[DVec3]) -> f64 {
    debug_assert_eq!(points.len(), GRID * GRID);
    let at = |i: usize, j: usize| points[j * GRID + i];
    let mut worst: f64 = 0.0;
    for j in (0..GRID - 1).step_by(COARSE_STRIDE) {
        for i in (0..GRID - 1).step_by(COARSE_STRIDE) {
            let s = COARSE_STRIDE;
            let (a, b, c, d) = (at(i, j), at(i + s, j), at(i, j + s), at(i + s, j + s));
            for dj in 0..=s {
                for di in 0..=s {
                    let (u, v) = (di as f64 / s as f64, dj as f64 / s as f64);
                    let under = if u + v <= 1.0 {
                        a + (b - a) * u + (c - a) * v
                    } else {
                        d + (c - d) * (1.0 - u) + (b - d) * (1.0 - v)
                    };
                    worst = worst.max(at(i + di, j + dj).distance(under));
                }
            }
        }
    }
    worst
}

/// Triangles shared by every node: the grid, then a strip from each edge down to its skirt.
pub fn indices() -> Vec<u32> {
    let n = GRID as u32;
    let mut out = Vec::with_capacity((GRID - 1) * (GRID - 1) * 6 + 4 * (GRID - 1) * 6);
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = j * n + i;
            let (b, c, d) = (a + 1, a + n, a + n + 1);
            out.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let edges: Vec<u32> = edge_indices().collect();
    let skirt_base = n * n;
    for side in 0..4 {
        for k in 0..n - 1 {
            let e = side * n + k;
            let (a, b) = (edges[e as usize], edges[e as usize + 1]);
            let (c, d) = (skirt_base + e, skirt_base + e + 1);
            out.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    out
}

/// Strided surface triangles over the same [`GRID`]x[`GRID`] vertices, using only even rows and
/// columns, wound identically to [`indices`] and omitting skirts.
pub fn coarse_surface_indices() -> Vec<u32> {
    let n = GRID as u32;
    let step = COARSE_STRIDE as u32;
    let mut out = Vec::with_capacity(COARSE_SURFACE_INDICES as usize);
    for j in (0..n - 1).step_by(COARSE_STRIDE) {
        for i in (0..n - 1).step_by(COARSE_STRIDE) {
            let a = j * n + i;
            let (b, c, d) = (a + step, a + step * n, a + step * n + step);
            out.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use vfs_world::geoid::Geoid;

    fn empty_surface() -> SurfaceSnapshot {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        SurfaceSnapshot::new(Arc::new(Geoid::parse_pgm(&std::fs::read(path).expect("geoid")).expect("PGM")))
    }

    fn before_the_ground(icao: &str) -> (SurfaceSnapshot, vfs_world::airports::Airport) {
        let airport = vfs_world::airports::find_airport(icao).expect("airport");
        let mut surface = empty_surface();
        surface.set_airport(&airport).expect("its runways");
        (surface, airport)
    }

    /// Gate PG5 of docs/design/m8-plain-before-ground.md: with no tile the nodes round an airport
    /// are level, their edges too, and at its height.
    #[test]
    fn pg5_the_plain_before_the_ground_is_level() {
        for icao in ["KDEN", "KJAC", "SLLP"] {
            let (surface, airport) = before_the_ground(icao);
            let r = &airport.runways[0];
            for (north, zoom) in [(0.25, 14), (-0.25, 14), (0.5, 13), (-0.6, 11)] {
                let key = TileKey::at(r.lat + north * vfs_core::DEG, r.lon, zoom).expect("key");
                let built = build(&surface, &WaterFloors::default(), key).expect("a node");
                for j in 0..GRID {
                    for i in 0..GRID {
                        let v = &built.vertices[j * GRID + i];
                        let (lat, lon) =
                            grid_point(key, i as f64 / (GRID - 1) as f64, j as f64 / (GRID - 1) as f64);
                        let tilt = glam::Vec3::from(v.normal).as_dvec3().dot(up(lat, lon)).min(1.0).acos();
                        assert!(tilt.to_degrees() <= 2.0, "{icao} {key:?} {i} {j}: {tilt}");
                        let h = surface.drawn_ellipsoid(lat, lon, zoom) - surface.geoid(lat, lon);
                        assert!((h - r.elevation).abs() < 60.0, "{icao}: {h} m, its runway {}", r.elevation);
                    }
                }
            }
        }
    }

    /// Gate PG6: what a node costs before the ground, at the airport with the most runways.
    #[test]
    #[ignore = "gate PG6's time, before and after the change; by hand, in release, alone"]
    fn pg6_a_node_s_time_before_the_ground() {
        let most = vfs_world::catalogue::catalogue()
            .entries()
            .filter_map(|e| e.airport())
            .max_by_key(|a| a.runways.len())
            .expect("airports");
        let (surface, airport) = before_the_ground(&most.icao);
        let r = &airport.runways[0];
        let mut best = f64::INFINITY;
        for _ in 0..20 {
            let at = std::time::Instant::now();
            for zoom in 4..=14 {
                let key = TileKey::at(r.lat + 0.1 * vfs_core::DEG, r.lon, zoom).expect("key");
                std::hint::black_box(build(&surface, &WaterFloors::default(), key).expect("a node"));
            }
            best = best.min(at.elapsed().as_secs_f64() / 11.0);
        }
        println!("{} with {} runways: {:.3} ms a node", airport.icao, airport.runways.len(), best * 1e3);
    }

    #[test]
    fn grid_corners_are_the_tile_corners() {
        let key = TileKey::at(43.6 * vfs_core::DEG, -110.7 * vfs_core::DEG, 12).expect("key");
        let (north, west) = grid_point(key, 0.0, 0.0);
        let (south, east) = grid_point(key, 1.0, 1.0);
        let child = TileKey { z: 13, x: key.x * 2 + 1, y: key.y * 2 + 1 };
        let (child_south, child_east) = grid_point(child, 1.0, 1.0);
        assert!(north > south && east > west);
        assert!((south - child_south).abs() < 1e-12 && (east - child_east).abs() < 1e-12);
        let tile_m = EQUATOR_M * grid_point(key, 0.5, 0.5).0.cos() / 4096.0;
        assert!((spacing(key) * (GRID - 1) as f64 / tile_m - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_grid_comes_first_and_the_skirts_after_it() {
        let indices = indices();
        let grid = (GRID * GRID) as u32;
        let (surface, skirts) = indices.split_at(SURFACE_INDICES as usize);
        assert!(surface.iter().all(|&i| i < grid));
        assert!(skirts.chunks(3).all(|triangle| triangle.iter().any(|&i| i >= grid)));
        assert_eq!(skirts.len(), 4 * (GRID - 1) * 6);
    }

    #[test]
    fn coarse_surface_covers_the_same_square_on_even_vertices_with_same_winding() {
        let n = GRID as u32;
        let grid = n * n;
        let full_all = indices();
        let full = &full_all[..SURFACE_INDICES as usize];
        let coarse = coarse_surface_indices();
        assert_eq!(coarse.len(), COARSE_SURFACE_INDICES as usize);
        assert_eq!(COARSE_SURFACE_INDICES, 16 * 16 * 6);

        // No skirt indices; every referenced vertex lies on an even column and an even row.
        for &idx in &coarse {
            assert!(idx < grid, "coarse index {idx} reaches past surface vertices");
            let (col, row) = (idx % n, idx / n);
            assert_eq!(col % 2, 0, "column {col} is odd");
            assert_eq!(row % 2, 0, "row {row} is odd");
        }

        let signed_area_2 = |tri: &[u32; 3]| -> i64 {
            let xy = |idx: u32| ((idx % n) as i64, (idx / n) as i64);
            let ((ax, ay), (bx, by), (cx, cy)) = (xy(tri[0]), xy(tri[1]), xy(tri[2]));
            (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
        };
        let (full_tris, full_rem) = full.as_chunks::<3>();
        assert!(full_rem.is_empty());
        let (coarse_tris, coarse_rem) = coarse.as_chunks::<3>();
        assert!(coarse_rem.is_empty());
        let full_sign = signed_area_2(&full_tris[0]).signum();
        assert_ne!(full_sign, 0);
        let full_area: i64 = full_tris.iter().map(signed_area_2).sum();

        let cells_per_side = (GRID - 1) / COARSE_STRIDE;
        let mut cell_triangles = vec![0usize; cells_per_side * cells_per_side];
        let mut min_col = u32::MAX;
        let mut max_col = 0;
        let mut min_row = u32::MAX;
        let mut max_row = 0;
        let mut coarse_area = 0i64;
        for tri in coarse_tris {
            let area = signed_area_2(tri);
            assert_eq!(area.signum(), full_sign, "triangle {tri:?} has reversed winding");
            assert_eq!(area.abs(), (COARSE_STRIDE * COARSE_STRIDE) as i64);
            coarse_area += area;
            let cols = [tri[0] % n, tri[1] % n, tri[2] % n];
            let rows = [tri[0] / n, tri[1] / n, tri[2] / n];
            let c0 = *cols.iter().min().unwrap();
            let c1 = *cols.iter().max().unwrap();
            let r0 = *rows.iter().min().unwrap();
            let r1 = *rows.iter().max().unwrap();
            assert_eq!(c1 - c0, COARSE_STRIDE as u32);
            assert_eq!(r1 - r0, COARSE_STRIDE as u32);
            min_col = min_col.min(c0);
            max_col = max_col.max(c1);
            min_row = min_row.min(r0);
            max_row = max_row.max(r1);
            let cell = (r0 as usize / COARSE_STRIDE) * cells_per_side + (c0 as usize / COARSE_STRIDE);
            cell_triangles[cell] += 1;
        }
        assert_eq!(coarse_area, full_area);
        assert_eq!((min_col, max_col, min_row, max_row), (0, n - 1, 0, n - 1));
        assert!(cell_triangles.iter().all(|&count| count == 2));
    }

    /// A grid on a plane, tilted or not, lies on its strided surface; one point raised 7 m off it
    /// lies 7 m off, wherever it is in its cell; a point on the strided grid itself moves its
    /// triangles but stays on them.
    #[test]
    fn the_coarse_error_is_how_far_the_grid_strays_from_the_strided_surface() {
        let plane = |tilt: f64| -> Vec<DVec3> {
            (0..GRID * GRID)
                .map(|n| {
                    let (i, j) = ((n % GRID) as f64, (n / GRID) as f64);
                    DVec3::new(i * 50.0, j * 50.0, 1_000.0 + tilt * (3.0 * i - 2.0 * j))
                })
                .collect()
        };
        for tilt in [0.0, 1.0, 40.0] {
            assert!(coarse_error(&plane(tilt)) < 1e-6, "a plane tilted {tilt} strays");
        }
        for (i, j) in [(1, 0), (0, 1), (1, 1), (5, 7), (32, 31), (31, 32)] {
            let mut points = plane(1.0);
            points[j * GRID + i].z += 7.0;
            assert!((coarse_error(&points) - 7.0).abs() < 1e-6, "({i}, {j}): {}", coarse_error(&points));
        }
        // An even point raised: its cells' odd points now lie off the triangles it lifted, by half.
        let mut points = plane(0.0);
        points[2 * GRID + 2].z += 8.0;
        assert!((coarse_error(&points) - 4.0).abs() < 1e-6, "{}", coarse_error(&points));
    }

    #[test]
    fn mesh_spans_its_tile_with_skirts_below_the_edges() {
        let key = TileKey::at(43.6 * vfs_core::DEG, -110.7 * vfs_core::DEG, 14).expect("key");
        let built = build(&empty_surface(), &WaterFloors::default(), key).expect("mesh");
        assert_eq!(built.vertices.len(), GRID * GRID + 4 * GRID);
        assert_eq!(indices().iter().max().copied(), Some((built.vertices.len() - 1) as u32));
        let (lat, lon) = grid_point(key, 0.0, 0.0);
        let corner = DVec3::from_array(built.vertices[0].position.map(f64::from)) + built.centre;
        assert!(corner.distance(ecef(lat, lon, f64::from(built.min_height))) < 0.05);
        let skirt = DVec3::from_array(built.vertices[GRID * GRID].position.map(f64::from)) + built.centre;
        assert!(skirt.length() < corner.length() - spacing(key));
        assert_eq!(built.sources[CENTRE], Some(None));
    }

    /// Where the scenery draws water, a node holds its ground a tenth of a metre under it, as the
    /// water falls; elsewhere, and in a node coarser than the floors' tiles, the ground stands as
    /// it is. The node lists the floors it read with their hashes, and the water changing changes
    /// them.
    #[test]
    fn nodes_hold_their_ground_under_drawn_water() {
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        use vfs_world::water_floors::FloorTriangle;
        let tile = TileKey::at(42.35 * vfs_core::DEG, -71.05 * vfs_core::DEG, CONTACT_ZOOM).expect("key");
        let mut surface = empty_surface();
        surface
            .insert_tile(Arc::new(
                TerrainTile::from_heights(TileKey::new(0, 0, 0).unwrap(), vec![5.0; TILE_SIZE * TILE_SIZE])
                    .expect("tile"),
            ))
            .expect("insert");
        // A river over the tile's west half, its surface 2 m at the west edge and 3 m at the middle.
        let corner = |x: f32, y: f32| ([x, y], 2.0 + x / 2048.0);
        let quad = [corner(0.0, 0.0), corner(2048.0, 0.0), corner(2048.0, 4096.0), corner(0.0, 4096.0)];
        let river: Vec<FloorTriangle> = [[0, 1, 2], [0, 2, 3]]
            .map(|t| FloorTriangle { xy: t.map(|i| quad[i].0), msl: t.map(|i| quad[i].1), ocean: false })
            .to_vec();
        let floors = WaterFloors::default();
        floors.set(tile, river.clone());
        let node = TileKey { z: CONTACT_ZOOM + 1, x: tile.x * 2, y: tile.y * 2 };
        let (dry, wet) = (
            build(&surface, &WaterFloors::default(), node).expect("dry"),
            build(&surface, &floors, node).expect("wet"),
        );
        // The node east of it, whose west edge is the river's east bank.
        let bank = TileKey { x: node.x + 1, ..node };
        let beside = build(&surface, &floors, bank).expect("bank");
        let last = (GRID - 1) as f64;
        let msl = |b: &Built, key: TileKey, i: usize, j: usize| {
            let at = DVec3::from_array(b.vertices[j * GRID + i].position.map(f64::from)) + b.centre;
            let (lat, lon) = grid_point(key, i as f64 / last, j as f64 / last);
            at.length() - ecef(lat, lon, 0.0).length() - surface.geoid(lat, lon)
        };
        for j in 0..GRID {
            for i in 0..GRID {
                // The node is the tile's north-west quarter: its x runs over the river's 2 048 units,
                // its east edge on the river's bank.
                let water = 2.0 + i as f64 / last;
                let (d, w, b) = (msl(&dry, node, i, j), msl(&wet, node, i, j), msl(&beside, bank, i, j));
                assert!((d - 5.0).abs() < 0.02, "({i}, {j}) dry at {d}");
                assert!((w - (water - 0.1)).abs() < 0.02, "({i}, {j}) at {w} under {water}");
                let expected = if i == 0 { 2.9 } else { 5.0 };
                assert!((b - expected).abs() < 0.02, "({i}, {j}) beside at {b} for {expected}");
            }
        }
        assert!(wet.floors.contains(&(tile, floors.hash(tile))) && floors.hash(tile).is_some());
        assert_eq!(dry.floors.iter().filter(|(_, h)| h.is_some()).count(), 0);
        // The water changing changes what the node read; a coarse node reads none.
        let before = floor_sources(&floors, node);
        floors.set(tile, river[..1].to_vec());
        assert_ne!(floor_sources(&floors, node), before);
        assert!(floor_sources(&floors, TileKey { z: 13, x: tile.x / 2, y: tile.y / 2 }).is_empty());
    }

    #[test]
    fn neighbouring_nodes_agree_on_their_shared_edge_normals() {
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        let tile = TileKey::at(43.6 * vfs_core::DEG, -110.7 * vfs_core::DEG, CONTACT_ZOOM).expect("key");
        // Rolling ground, so one-sided and centred slopes differ at the edges.
        let heights = (0..TILE_SIZE * TILE_SIZE)
            .map(|n| {
                let (x, y) = ((n % TILE_SIZE) as f32, (n / TILE_SIZE) as f32);
                2000.0 + 40.0 * (x / 9.0).sin() + 25.0 * (y / 7.0).cos()
            })
            .collect();
        let mut surface = empty_surface();
        surface
            .insert_tile(Arc::new(TerrainTile::from_heights(tile, heights).expect("tile")))
            .expect("insert");
        let z = CONTACT_ZOOM + 1;
        let west = TileKey { z, x: tile.x * 2, y: tile.y * 2 };
        let east = TileKey { z, x: tile.x * 2 + 1, y: tile.y * 2 };
        let (west, east) = (
            build(&surface, &WaterFloors::default(), west).expect("west"),
            build(&surface, &WaterFloors::default(), east).expect("east"),
        );
        for j in 0..GRID {
            let a = DVec3::from_array(west.vertices[j * GRID + GRID - 1].normal.map(f64::from));
            let b = DVec3::from_array(east.vertices[j * GRID].normal.map(f64::from));
            assert!(a.angle_between(b) < 1e-4, "row {j}: edge normals differ by {} rad", a.angle_between(b));
        }
    }

    /// Once a node's own elevation and its eight neighbours' are resident (what `elevation_wants`
    /// asks for), no other tile arriving changes its mesh: not a finer one under it, a coarser one
    /// over it, nor one further out. So the ground a view settles on doesn't depend on what else
    /// earlier frames happened to ask for.
    #[test]
    fn a_node_with_its_own_and_its_neighbours_elevation_reads_no_other() {
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        // Ground that differs from tile to tile, so a read from any other tile would show.
        let rolling = |key: TileKey| {
            let seed = (key.z as f32) * 31.0 + (key.x % 97) as f32 * 7.0 + (key.y % 89) as f32 * 3.0;
            let heights = (0..TILE_SIZE * TILE_SIZE)
                .map(|n| {
                    let (x, y) = ((n % TILE_SIZE) as f32, (n / TILE_SIZE) as f32);
                    1500.0 + seed + 60.0 * ((x + seed) / 11.0).sin() + 35.0 * ((y - seed) / 13.0).cos()
                })
                .collect();
            Arc::new(TerrainTile::from_heights(key, heights).expect("tile"))
        };
        for z in [11, CONTACT_ZOOM] {
            let node = TileKey::at(43.6 * vfs_core::DEG, -110.7 * vfs_core::DEG, z).expect("key");
            let mut surface = empty_surface();
            for key in std::iter::once(node).chain(node.neighbours()) {
                surface.insert_tile(rolling(key)).expect("resident");
            }
            let before = build(&surface, &WaterFloors::default(), node).expect("mesh");
            let parent = TileKey { z: z - 1, x: node.x / 2, y: node.y / 2 };
            let child = TileKey { z: z + 1, x: node.x * 2 + 1, y: node.y * 2 };
            let beyond = TileKey { x: node.x + 2, y: node.y - 2, ..node };
            for key in [parent, child, beyond] {
                surface.insert_tile(rolling(key)).expect("arriving");
            }
            let after = build(&surface, &WaterFloors::default(), node).expect("mesh");
            assert!(!outdated(&surface, node, &before.sources), "z{z}");
            assert_eq!(
                bytemuck::cast_slice::<_, u8>(&before.vertices),
                bytemuck::cast_slice::<_, u8>(&after.vertices)
            );
        }
    }

    #[test]
    fn any_neighbour_gaining_elevation_outdates_the_mesh() {
        use vfs_world::tiles::{TILE_SIZE, TerrainTile};
        let flat = |key| {
            Arc::new(TerrainTile::from_heights(key, vec![2000.0; TILE_SIZE * TILE_SIZE]).expect("tile"))
        };
        // A node inside its coarse ancestor, so every neighbour falls back to the same tile.
        let coarse =
            TileKey::at(43.6 * vfs_core::DEG, -110.7 * vfs_core::DEG, CONTACT_ZOOM - 3).expect("key");
        let node = TileKey { z: CONTACT_ZOOM, x: coarse.x * 8 + 3, y: coarse.y * 8 + 3 };
        let east = TileKey { x: node.x + 1, ..node };
        let north_east = TileKey { x: node.x + 1, y: node.y - 1, ..node };
        // What is resident when the mesh is built, and what arrives after.
        let cases = [
            // East gains elevation beside a node that has its own: the edge starts sampling it.
            (vec![coarse, node], east),
            // Both used the ancestor, so the edge already sampled east, now from finer heights.
            (vec![coarse], east),
            // Only the diagonal changes, which bilinear samples at the corner reach.
            (vec![coarse, node], north_east),
        ];
        for (resident, arriving) in cases {
            let mut surface = empty_surface();
            for key in resident {
                surface.insert_tile(flat(key)).expect("resident");
            }
            let built = build(&surface, &WaterFloors::default(), node).expect("mesh");
            assert!(!outdated(&surface, node, &built.sources));
            surface.insert_tile(flat(arriving)).expect("arriving");
            assert_eq!(Some(source_zoom(&surface, node)), built.sources[CENTRE]);
            assert!(outdated(&surface, node, &built.sources), "{} arrived unnoticed", arriving.name());
        }
    }
}
