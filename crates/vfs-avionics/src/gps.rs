//! The GPS's way to one place: direct along the great circle from where it was asked for.

use vfs_core::geodesy::{Geodetic, WGS84_A, distance_bearing};
use vfs_core::math::{DEG, Vec3, cross, dot, norm, scale};

const NM: f64 = 1_852.0;
/// Two dots, NM: on the way, and this near an airport. The FAA's AIM 1-1-17 has them.
const EN_ROUTE_NM: f64 = 5.0;
const TERMINAL_NM: f64 = 1.0;
const TERMINAL_WITHIN_NM: f64 = 30.0;

/// Where the GPS leads, and from where.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectTo {
    pub ident: String,
    pub from: Geodetic,
    pub to: Geodetic,
    /// Whether it's an airport, whose surroundings the needle is finer in.
    pub airport: bool,
}

/// The way as it is from one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    pub distance_nm: f64,
    /// Straight there, and the way the line leads past here, true, degrees.
    pub bearing_deg: f64,
    pub track_deg: f64,
    /// Positive with the line to the right.
    pub dots: f64,
    /// Whether the place is still ahead along the line.
    pub ahead: bool,
}

fn up(place: Geodetic) -> Vec3 {
    let (sin, cos) = place.lat.sin_cos();
    let (east, along) = place.lon.sin_cos();
    [cos * along, cos * east, sin]
}

impl DirectTo {
    pub fn leg(&self, here: Geodetic) -> Leg {
        let [metres, bearing] = distance_bearing(here, self.to);
        let distance_nm = metres / NM;
        let straight = bearing / DEG;
        let (from, to, at) = (up(self.from), up(self.to), up(here));
        let across = cross(from, to);
        let length = norm(across);
        // Asked for when already there: any way leads to it.
        if length < 1e-7 {
            return Leg { distance_nm, bearing_deg: straight, track_deg: straight, dots: 0.0, ahead: true };
        }
        let left_of_line = scale(across, 1.0 / length);
        let along = cross(left_of_line, at);
        let (sin, cos) = here.lat.sin_cos();
        let (sin_lon, cos_lon) = here.lon.sin_cos();
        let north = [-sin * cos_lon, -sin * sin_lon, cos];
        let east = [-sin_lon, cos_lon, 0.0];
        let left_nm = dot(at, left_of_line).clamp(-1.0, 1.0).asin() * WGS84_A / NM;
        let full = if self.airport && distance_nm <= TERMINAL_WITHIN_NM { TERMINAL_NM } else { EN_ROUTE_NM };
        Leg {
            distance_nm,
            bearing_deg: straight,
            track_deg: dot(along, east).atan2(dot(along, north)) / DEG,
            dots: 2.0 * left_nm / full,
            ahead: dot(along, to) > 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(lat: f64, lon: f64) -> Geodetic {
        Geodetic { lat: lat * DEG, lon: lon * DEG, altitude: 0.0 }
    }

    #[test]
    fn the_line_leads_the_needle() {
        // East along the equator, where a minute of arc is 1.0018 NM of the ellipsoid's radius.
        let to = DirectTo { ident: "X".to_owned(), from: at(0.0, 0.0), to: at(0.0, 2.0), airport: true };
        let minute = 1.001_8;
        let on = to.leg(at(0.0, 1.0));
        assert!((on.track_deg - 90.0).abs() < 1e-9 && on.dots.abs() < 1e-9 && on.ahead);
        assert!((on.distance_nm - 60.0 * minute).abs() < 0.05, "{on:?}");
        // 2 NM north of it, so the line is to the right: 0.8 of the en-route scale's dots.
        let north = to.leg(at(2.0 / 60.0, 1.0));
        assert!((north.dots - 0.8 * minute).abs() < 1e-3, "{north:?}");
        // Within 30 NM of the airport the same place is two dots at 1 NM.
        let near = to.leg(at(-0.5 / 60.0, 1.75));
        assert!((near.dots + minute).abs() < 1e-3, "{near:?}");
        let station = DirectTo { airport: false, ..to.clone() }.leg(at(-0.5 / 60.0, 1.75));
        assert!((station.dots + 0.2 * minute).abs() < 1e-3, "{station:?}");
        assert!(!to.leg(at(0.0, 2.1)).ahead);
    }

    /// Over the Pacific, across the antimeridian and up to the Arctic: flying the track shown
    /// stays on the line.
    #[test]
    fn a_long_line_is_a_great_circle() {
        let line =
            DirectTo { ident: "X".to_owned(), from: at(35.8, 140.4), to: at(61.2, -150.0), airport: true };
        let mut here = line.from;
        for _ in 0..4_000 {
            let leg = line.leg(here);
            if leg.distance_nm < 2.0 {
                return;
            }
            assert!(leg.dots.abs() < 0.02 && leg.ahead, "{leg:?} at {here:?}");
            let [lat, lon] = vfs_core::geodesy::destination(here.lat, here.lon, leg.track_deg * DEG, NM);
            here = Geodetic { lat, lon, altitude: 0.0 };
        }
        panic!("never got there: {here:?}");
    }

    #[test]
    fn asked_for_on_the_spot_it_leads_nowhere_odd() {
        let here = at(50.0, 8.0);
        let leg = DirectTo { ident: "X".to_owned(), from: here, to: here, airport: true }.leg(at(50.1, 8.0));
        assert!(leg.dots == 0.0 && (leg.bearing_deg.abs() - 180.0).abs() < 1e-9 && leg.ahead, "{leg:?}");
    }
}
