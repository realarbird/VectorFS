//! The buildings' area following the aircraft (docs/design/buildings-along-the-route.md, step 2).
use super::{VECTOR_ZOOM, VectorRegion};
use crate::tiles::{TileKey, mercator_u, mercator_v};

/// The window rule. The look-ahead point is [`Self::LOOK_AHEAD`] z14 tile widths ahead of the
/// aircraft along its ground track, or the aircraft itself below [`Self::MOVING`]. While its tile
/// is among the region's z14 tiles, the region stays. Once it isn't, the region becomes
/// [`VectorRegion::route`] round the tile [`Self::CENTRE_AHEAD`] widths ahead. Pure geometry: the
/// application and the measuring example share it.
#[derive(Clone, Copy, Debug)]
pub struct RouteWindow;

impl RouteWindow {
    /// How far ahead the point whose tile must be in the region lies, in z14 tile widths.
    pub const LOOK_AHEAD: f64 = 3.0;
    /// How far ahead the middle of a new region lies, in z14 tile widths. The aircraft is then
    /// 2 tiles behind the middle of a 7 by 7, with 5 ahead and 1 behind.
    pub const CENTRE_AHEAD: f64 = 2.0;
    /// The ground speed below which the look-ahead point is the aircraft, in metres a second:
    /// taxiing and stopped.
    pub const MOVING: f64 = 15.0;

    /// The tile a region should move round, or `None` while the look-ahead point's tile is among
    /// `region`'s. `lat` and `lon` in radians, `track` in radians from true north, `ground_speed`
    /// in metres a second. A position that isn't finite moves nothing.
    pub fn moved(
        region: &VectorRegion,
        lat: f64,
        lon: f64,
        track: f64,
        ground_speed: f64,
    ) -> Option<TileKey> {
        let ahead = Self::ahead(lat, lon, track, ground_speed, Self::LOOK_AHEAD)?;
        if region.keys().contains(&ahead) {
            return None;
        }
        Self::ahead(lat, lon, track, ground_speed, Self::CENTRE_AHEAD)
    }

    /// The z14 tile `widths` z14 tile widths ahead of the aircraft along `track`, or its own below
    /// [`Self::MOVING`]; `None` for a position that isn't finite.
    pub fn ahead(lat: f64, lon: f64, track: f64, ground_speed: f64, widths: f64) -> Option<TileKey> {
        if !lat.is_finite() || !lon.is_finite() {
            return None;
        }
        let n = f64::from(1_u32 << VECTOR_ZOOM);
        let (x, y) = (mercator_u(lon) * n, mercator_v(lat) * n);
        // In Mercator tile coordinates a tile width is the same east and north, and a constant
        // track is a straight line.
        let (ux, uy) = if ground_speed >= Self::MOVING && track.is_finite() {
            (track.sin(), -track.cos())
        } else {
            (0.0, 0.0)
        };
        Some(tile(x + widths * ux, y + widths * uy))
    }
}

/// The z14 tile holding a point in z14 tile coordinates, X wrapping at the dateline and Y held in
/// the world.
fn tile(x: f64, y: f64) -> TileKey {
    let n = 1_i64 << VECTOR_ZOOM;
    TileKey {
        z: VECTOR_ZOOM,
        x: (x.floor() as i64).rem_euclid(n) as u32,
        y: (y.floor() as i64).clamp(0, n - 1) as u32,
    }
}

#[cfg(test)]
mod tests;
