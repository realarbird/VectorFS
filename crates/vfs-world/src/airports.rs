//! Pinned OurAirports subset and generic geometric approach points.
use serde::{Deserialize, Serialize};
use vfs_core::{
    fdlibm::oracle as math,
    geodesy::{Geodetic, WGS84_A, WGS84_E2},
    math::{DEG, hypot},
};
pub const GLIDE_SLOPE: f64 = 3.0 * DEG;
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Runway {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    pub end_lat: f64,
    pub end_lon: f64,
    pub elevation: f64,
    pub end_elevation: f64,
    pub width: f64,
    pub length: f64,
    pub heading: f64,
    pub displaced: Option<f64>,
    pub undulation: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Airport {
    pub icao: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub elevation: f64,
    pub runways: Vec<Runway>,
}
pub(crate) struct RawRunway {
    pub id: &'static str,
    pub lat: f64,
    pub lon: f64,
    pub end_lat: f64,
    pub end_lon: f64,
    pub elevation: f64,
    pub end_elevation: f64,
    pub width: f64,
    pub displaced: f64,
    pub undulation: f64,
}
impl From<RawRunway> for Runway {
    fn from(r: RawRunway) -> Self {
        let lat = r.lat * DEG;
        let lon = r.lon * DEG;
        let end_lat = r.end_lat * DEG;
        let end_lon = r.end_lon * DEG;
        let [north, east] = metres_per_radian((lat + end_lat) / 2.0);
        let dn = (end_lat - lat) * north;
        let de = (end_lon - lon) * east;
        Self {
            id: r.id.to_owned(),
            lat,
            lon,
            end_lat,
            end_lon,
            elevation: r.elevation,
            end_elevation: r.end_elevation,
            width: r.width,
            length: hypot(&[dn, de]),
            heading: (math::atan2(de, dn) + 2.0 * std::f64::consts::PI) % (2.0 * std::f64::consts::PI),
            displaced: Some(r.displaced),
            undulation: Some(r.undulation),
        }
    }
}
pub fn metres_per_radian(lat: f64) -> [f64; 2] {
    let s = math::sin(lat);
    let w = 1.0 - WGS84_E2 * (s * s);
    [(WGS84_A * (1.0 - WGS84_E2)) / math::pow(w, 1.5), (WGS84_A / math::sqrt(w)) * math::cos(lat)]
}
pub fn airports() -> Vec<Airport> {
    crate::airport_data::airports()
}
pub fn find_airport(query: &str) -> Option<Airport> {
    let q = query.trim().to_uppercase();
    if q.is_empty() {
        return None;
    }
    let airports = airports();
    airports
        .iter()
        .find(|a| a.icao == q)
        .or_else(|| airports.iter().find(|a| a.name.to_uppercase().contains(&q)))
        .cloned()
}
pub fn approach_point(end: &Runway, distance: f64) -> Geodetic {
    let [north, east] = metres_per_radian(end.lat);
    let displaced = end.displaced.unwrap_or(0.0);
    let back = distance - displaced;
    let dn = -back * math::cos(end.heading);
    let de = -back * math::sin(end.heading);
    let threshold = end.elevation + (end.end_elevation - end.elevation) * (displaced / end.length);
    Geodetic {
        lat: end.lat + dn / north,
        lon: end.lon + de / east,
        altitude: threshold + distance * math::tan(GLIDE_SLOPE) + end.undulation.unwrap_or(0.0),
    }
}
