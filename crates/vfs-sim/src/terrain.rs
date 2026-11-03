//! Explicit analytic test range, independent of streamed scenery.
use vfs_core::{geodesy::*, math::*, types::*};
#[derive(Debug, Clone)]
pub struct AnalyticTerrain {
    pub latitude: f64,
    pub longitude: f64,
    pub elevation: f64,
    pub slope_north: f64,
    pub slope_east: f64,
    pub origin: Vec3,
}
impl AnalyticTerrain {
    pub fn new(latitude: f64, longitude: f64, elevation: f64) -> Self {
        Self::sloped(latitude, longitude, elevation, 0.0, 0.0)
    }
    pub fn sloped(latitude: f64, longitude: f64, elevation: f64, slope_north: f64, slope_east: f64) -> Self {
        Self {
            latitude,
            longitude,
            elevation,
            slope_north,
            slope_east,
            origin: to_ecef(latitude, longitude, 0.0),
        }
    }
}
impl TerrainSampler for AnalyticTerrain {
    fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
        0.0
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        true
    }
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let [n, e, d] = ned_basis(self.latitude, self.longitude);
        let offset = sub(to_ecef(lat, lon, 0.0), self.origin);
        let height = self.elevation + dot(offset, n) * self.slope_north + dot(offset, e) * self.slope_east;
        TerrainSample {
            height_ellipsoid: height,
            height_msl: height,
            normal: unit(add(scale(d, -1.0), add(scale(n, -self.slope_north), scale(e, -self.slope_east)))),
            friction: 0.8,
            surface: TerrainSurface::Asphalt,
            quality: TerrainQuality::Patched,
            tile_key: "analytic-range-v1".to_owned(),
            patch_hash: format!("analytic:{}:{}:{}", self.elevation, self.slope_north, self.slope_east),
        }
    }
}
