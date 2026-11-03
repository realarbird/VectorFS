//! WGS84/ECEF and local NED conventions, matching the original f64 source.
use crate::math::{DEG, MathError, Quat, Vec3, hypot, min, q_from_matrix};
use serde::{Deserialize, Serialize};
pub const WGS84_A: f64 = 6378137.0;
pub const WGS84_F: f64 = 1.0 / 298.257223563;
pub const WGS84_E2: f64 = WGS84_F * (2.0 - WGS84_F);
pub const EARTH_RATE: Vec3 = [0.0, 0.0, 7.292115e-5];
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geodetic {
    pub lat: f64,
    pub lon: f64,
    pub altitude: f64,
}
pub fn to_ecef(lat: f64, lon: f64, altitude: f64) -> Vec3 {
    let s = crate::fdlibm::sin(lat);
    let c = crate::fdlibm::cos(lat);
    let n = WGS84_A / crate::fdlibm::sqrt(1.0 - WGS84_E2 * s * s);
    [
        (n + altitude) * c * crate::fdlibm::cos(lon),
        (n + altitude) * c * crate::fdlibm::sin(lon),
        (n * (1.0 - WGS84_E2) + altitude) * s,
    ]
}
pub fn from_ecef(r: Vec3) -> Geodetic {
    let p = hypot(&[r[0], r[1]]);
    let lon = crate::fdlibm::atan2(r[1], r[0]);
    if p < 1e-8 {
        let sign = if r[2] == 0.0 {
            r[2]
        } else if r[2] > 0.0 {
            1.0
        } else {
            -1.0
        };
        return Geodetic {
            lat: sign * std::f64::consts::PI / 2.0,
            lon: 0.0,
            altitude: crate::fdlibm::fabs(r[2]) - WGS84_A * (1.0 - WGS84_F),
        };
    }
    let mut lat = crate::fdlibm::atan2(r[2], p * (1.0 - WGS84_E2));
    for _ in 0..8 {
        let s = crate::fdlibm::sin(lat);
        let n = WGS84_A / crate::fdlibm::sqrt(1.0 - WGS84_E2 * (s * s));
        lat = crate::fdlibm::atan2(r[2] + WGS84_E2 * n * crate::fdlibm::sin(lat), p);
    }
    let s = crate::fdlibm::sin(lat);
    let n = WGS84_A / crate::fdlibm::sqrt(1.0 - WGS84_E2 * (s * s));
    Geodetic { lat, lon, altitude: p / crate::fdlibm::cos(lat) - n }
}
pub fn ned_basis(lat: f64, lon: f64) -> [Vec3; 3] {
    let s = crate::fdlibm::sin(lat);
    let c = crate::fdlibm::cos(lat);
    let sl = crate::fdlibm::sin(lon);
    let cl = crate::fdlibm::cos(lon);
    [[-s * cl, -s * sl, c], [-sl, cl, 0.0], [-c * cl, -c * sl, -s]]
}
pub fn ned_quaternion(lat: f64, lon: f64) -> Result<Quat, MathError> {
    let [n, e, d] = ned_basis(lat, lon);
    q_from_matrix([n[0], e[0], d[0], n[1], e[1], d[1], n[2], e[2], d[2]])
}
pub fn normal_gravity(lat: f64, h: f64) -> f64 {
    let s = crate::fdlibm::sin(lat);
    let s2 = s * s;
    let g = (9.7803253359 * (1.0 + 0.00193185265241 * s2)) / crate::fdlibm::sqrt(1.0 - WGS84_E2 * s2);
    g * (1.0 - ((2.0 * h) / WGS84_A) * (1.0 + WGS84_F + 0.0034497865 - 2.0 * WGS84_F * s2)
        + (3.0 * h * h) / (WGS84_A * WGS84_A))
}
pub fn destination(lat: f64, lon: f64, bearing: f64, distance: f64) -> [f64; 2] {
    let d = distance / WGS84_A;
    let la = crate::fdlibm::asin(
        crate::fdlibm::sin(lat) * crate::fdlibm::cos(d)
            + crate::fdlibm::cos(lat) * crate::fdlibm::sin(d) * crate::fdlibm::cos(bearing),
    );
    [
        la,
        lon + crate::fdlibm::atan2(
            crate::fdlibm::sin(bearing) * crate::fdlibm::sin(d) * crate::fdlibm::cos(lat),
            crate::fdlibm::cos(d) - crate::fdlibm::sin(lat) * crate::fdlibm::sin(la),
        ),
    ]
}
pub fn distance_bearing(a: Geodetic, b: Geodetic) -> [f64; 2] {
    let dl = b.lon - a.lon;
    let da = b.lat - a.lat;
    let sa = crate::fdlibm::sin(da / 2.0);
    let sl = crate::fdlibm::sin(dl / 2.0);
    let h = sa * sa + crate::fdlibm::cos(a.lat) * crate::fdlibm::cos(b.lat) * (sl * sl);
    [
        2.0 * WGS84_A * crate::fdlibm::asin(crate::fdlibm::sqrt(min(1.0, h))),
        crate::fdlibm::atan2(
            crate::fdlibm::sin(dl) * crate::fdlibm::cos(b.lat),
            crate::fdlibm::cos(a.lat) * crate::fdlibm::sin(b.lat)
                - crate::fdlibm::sin(a.lat) * crate::fdlibm::cos(b.lat) * crate::fdlibm::cos(dl),
        ),
    ]
}
pub fn geographic_degrees(g: Geodetic) -> Geodetic {
    Geodetic { lat: g.lat / DEG, lon: g.lon / DEG, altitude: g.altitude }
}
