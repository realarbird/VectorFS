use crate::{MAX_POLYGON_VERTICES, Result, SceneryError};
use glam::DVec2;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Maximum number of active building exclusion polygons allowed on a [`crate::SceneryLink`].
pub const MAX_EXCLUSIONS: usize = 512;

/// Geodetic footprint polygon (`(lat_rad, lon_rad)` ring, unclosed, at least 3 vertices) inside
/// which OSM building extrusions are suppressed so authored 3D airport/landmark models do not
/// double-render over extruded footprints. Water polygons are never excluded.
#[derive(Clone, Debug, PartialEq)]
pub struct ExclusionPolygon {
    ring: Vec<(f64, f64)>,
    lat_min: f64,
    lat_max: f64,
    lon_min: f64,
    lon_max: f64,
    wraps_antimeridian: bool,
}

impl ExclusionPolygon {
    /// Builds a validated exclusion polygon from geodetic `(lat_rad, lon_rad)` vertices.
    /// A duplicate closing vertex (`first == last`) is stripped automatically.
    pub fn new(mut ring: Vec<(f64, f64)>) -> Result<Self> {
        if ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        if ring.len() < 3 {
            return Err(SceneryError::Invalid("exclusion polygon needs at least 3 vertices"));
        }
        if ring.len() > MAX_POLYGON_VERTICES {
            return Err(SceneryError::Limit("exclusion polygon vertices"));
        }
        let mut lat_min = f64::INFINITY;
        let mut lat_max = f64::NEG_INFINITY;
        let mut lon_min = f64::INFINITY;
        let mut lon_max = f64::NEG_INFINITY;
        for &(lat, lon) in &ring {
            if !lat.is_finite() || !lon.is_finite() || lat.abs() > FRAC_PI_2 || lon.abs() > PI {
                return Err(SceneryError::Invalid("exclusion polygon coordinate out of range"));
            }
            lat_min = lat_min.min(lat);
            lat_max = lat_max.max(lat);
            lon_min = lon_min.min(lon);
            lon_max = lon_max.max(lon);
        }
        let wraps_antimeridian = (lon_max - lon_min) > PI
            || ring
                .iter()
                .zip(ring.iter().cycle().skip(1))
                .take(ring.len())
                .any(|(a, b)| (b.1 - a.1).abs() > PI);
        let (ref_lat, ref_lon) = ring[0];
        let local = project_ring(&ring, ref_lat, ref_lon);
        if signed_area(&local).abs() <= 1e-18 {
            return Err(SceneryError::Invalid("degenerate exclusion polygon"));
        }
        Ok(Self { ring, lat_min, lat_max, lon_min, lon_max, wraps_antimeridian })
    }

    /// The validated unclosed `(lat_rad, lon_rad)` ring vertices.
    pub fn ring(&self) -> &[(f64, f64)] {
        &self.ring
    }

    /// Conservative geodetic bounding-box check used to skip tiles far from this exclusion.
    pub(crate) fn may_overlap_bounds(&self, lat_min: f64, lat_max: f64, lon_min: f64, lon_max: f64) -> bool {
        if self.lat_max < lat_min || self.lat_min > lat_max {
            return false;
        }
        if !self.wraps_antimeridian
            && (lon_max - lon_min) <= PI
            && (self.lon_max < lon_min || self.lon_min > lon_max)
        {
            return false;
        }
        true
    }

    /// Whether the point at `lat`, `lon` (radians) lies inside this polygon.
    pub(crate) fn contains(&self, lat: f64, lon: f64) -> bool {
        if !self.may_overlap_bounds(lat, lat, lon, lon) {
            return false;
        }
        let (ref_lat, ref_lon) = self.ring[0];
        let ring = project_ring(&self.ring, ref_lat, ref_lon);
        ray_cast_inside(project_ring(&[(lat, lon)], ref_lat, ref_lon)[0], &ring)
    }

    /// Returns `true` when this exclusion polygon overlaps the solid area or boundary of a
    /// building polygon defined by `exterior` and optional courtyard `holes` (all `(lat_rad, lon_rad)`).
    pub(crate) fn intersects_polygon(&self, exterior: &[(f64, f64)], holes: &[Vec<(f64, f64)>]) -> bool {
        if exterior.len() < 3 {
            return false;
        }
        let (mut e_lat_min, mut e_lat_max) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut e_lon_min, mut e_lon_max) = (f64::INFINITY, f64::NEG_INFINITY);
        for &(lat, lon) in exterior {
            e_lat_min = e_lat_min.min(lat);
            e_lat_max = e_lat_max.max(lat);
            e_lon_min = e_lon_min.min(lon);
            e_lon_max = e_lon_max.max(lon);
        }
        if !self.may_overlap_bounds(e_lat_min, e_lat_max, e_lon_min, e_lon_max) {
            return false;
        }

        let (ref_lat, ref_lon) = self.ring[0];
        let a = project_ring(&self.ring, ref_lat, ref_lon);
        let ext = project_ring(exterior, ref_lat, ref_lon);
        let hole_rings: Vec<Vec<DVec2>> =
            holes.iter().filter(|h| h.len() >= 3).map(|h| project_ring(h, ref_lat, ref_lon)).collect();

        // 1. Any edge intersection between the exclusion polygon and the building exterior or holes.
        if rings_edges_intersect(&a, &ext) || hole_rings.iter().any(|h| rings_edges_intersect(&a, h)) {
            return true;
        }
        // 2. Building exterior lies inside the exclusion polygon.
        if ext.iter().any(|&p| point_in_ring(p, &a)) {
            return true;
        }
        // 3. Exclusion polygon lies inside the building exterior and not strictly inside a courtyard hole.
        a.iter().any(|&p| point_in_ring(p, &ext) && !hole_rings.iter().any(|h| point_strictly_in_ring(p, h)))
    }
}

fn wrap_dlon(dlon: f64) -> f64 {
    let wrapped = (dlon + PI).rem_euclid(TAU) - PI;
    if wrapped == -PI && dlon > 0.0 { PI } else { wrapped }
}

fn project_ring(ring: &[(f64, f64)], ref_lat: f64, ref_lon: f64) -> Vec<DVec2> {
    let cos_lat = ref_lat.cos().max(1e-6);
    ring.iter().map(|&(lat, lon)| DVec2::new(wrap_dlon(lon - ref_lon) * cos_lat, lat - ref_lat)).collect()
}

fn signed_area(ring: &[DVec2]) -> f64 {
    0.5 * ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .take(ring.len())
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum::<f64>()
}

fn orient(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn point_on_segment(p: DVec2, a: DVec2, b: DVec2) -> bool {
    const EPS: f64 = 1e-12;
    let ab = b - a;
    let len = ab.length();
    if len <= EPS {
        return p.distance(a) <= EPS;
    }
    if orient(a, b, p).abs() > EPS * len {
        return false;
    }
    p.x >= a.x.min(b.x) - EPS
        && p.x <= a.x.max(b.x) + EPS
        && p.y >= a.y.min(b.y) - EPS
        && p.y <= a.y.max(b.y) + EPS
}

fn segments_intersect(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    const EPS: f64 = 1e-12;
    if a.x.max(b.x) + EPS < c.x.min(d.x)
        || c.x.max(d.x) + EPS < a.x.min(b.x)
        || a.y.max(b.y) + EPS < c.y.min(d.y)
        || c.y.max(d.y) + EPS < a.y.min(b.y)
    {
        return false;
    }
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    if ((o1 > 0.0 && o2 < 0.0) || (o1 < 0.0 && o2 > 0.0))
        && ((o3 > 0.0 && o4 < 0.0) || (o3 < 0.0 && o4 > 0.0))
    {
        return true;
    }
    point_on_segment(c, a, b)
        || point_on_segment(d, a, b)
        || point_on_segment(a, c, d)
        || point_on_segment(b, c, d)
}

fn rings_edges_intersect(a: &[DVec2], b: &[DVec2]) -> bool {
    for (&a0, &a1) in a.iter().zip(a.iter().cycle().skip(1)).take(a.len()) {
        for (&b0, &b1) in b.iter().zip(b.iter().cycle().skip(1)).take(b.len()) {
            if segments_intersect(a0, a1, b0, b1) {
                return true;
            }
        }
    }
    false
}

fn ray_cast_inside(p: DVec2, ring: &[DVec2]) -> bool {
    let mut inside = false;
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)).take(ring.len()) {
        if (a.y > p.y) != (b.y > p.y) {
            let x_cross = (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x;
            if p.x < x_cross {
                inside = !inside;
            }
        }
    }
    inside
}

fn point_in_ring(p: DVec2, ring: &[DVec2]) -> bool {
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)).take(ring.len()) {
        if point_on_segment(p, a, b) {
            return true;
        }
    }
    ray_cast_inside(p, ring)
}

fn point_strictly_in_ring(p: DVec2, ring: &[DVec2]) -> bool {
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)).take(ring.len()) {
        if point_on_segment(p, a, b) {
            return false;
        }
    }
    ray_cast_inside(p, ring)
}
