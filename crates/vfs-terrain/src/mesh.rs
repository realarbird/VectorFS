//! One quadtree node's mesh: a regular grid in Web Mercator, lifted to ECEF from the shared
//! surface, with skirts hanging from its edges to hide cracks between levels of detail.

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use vfs_core::geodesy::to_ecef;
use vfs_world::SurfaceSnapshot;
use vfs_world::error::WorldError;
use vfs_world::stream::ancestor;
use vfs_world::tiles::{CONTACT_ZOOM, TileKey, inverse_mercator_v};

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
    /// Deepest elevation tile the heights came from, if any was resident.
    pub source_zoom: Option<u8>,
}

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

pub fn build(surface: &SurfaceSnapshot, key: TileKey) -> Result<Built, WorldError> {
    let heights = surface.height_grid(key, GRID)?;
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
    let mut vertices = Vec::with_capacity(GRID * GRID + 4 * GRID);
    for j in 0..GRID {
        for i in 0..GRID {
            let east = at((i + 1).min(GRID - 1), j) - at(i.saturating_sub(1), j);
            let south = at(i, (j + 1).min(GRID - 1)) - at(i, j.saturating_sub(1));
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
    Ok(Built { vertices, centre, min_height, max_height, source_zoom: source_zoom(surface, key) })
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use vfs_world::geoid::Geoid;

    fn empty_surface() -> SurfaceSnapshot {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        SurfaceSnapshot::new(Arc::new(Geoid::parse_pgm(&std::fs::read(path).expect("geoid")).expect("PGM")))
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
    fn mesh_spans_its_tile_with_skirts_below_the_edges() {
        let key = TileKey::at(43.6 * vfs_core::DEG, -110.7 * vfs_core::DEG, 14).expect("key");
        let built = build(&empty_surface(), key).expect("mesh");
        assert_eq!(built.vertices.len(), GRID * GRID + 4 * GRID);
        assert_eq!(indices().iter().max().copied(), Some((built.vertices.len() - 1) as u32));
        let (lat, lon) = grid_point(key, 0.0, 0.0);
        let corner = DVec3::from_array(built.vertices[0].position.map(f64::from)) + built.centre;
        assert!(corner.distance(ecef(lat, lon, f64::from(built.min_height))) < 0.05);
        let skirt = DVec3::from_array(built.vertices[GRID * GRID].position.map(f64::from)) + built.centre;
        assert!(skirt.length() < corner.length() - spacing(key));
        assert_eq!(built.source_zoom, None);
    }
}
