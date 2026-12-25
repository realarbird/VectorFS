//! Pinned OurAirports subset and generic geometric approach points.
use crate::dress::Dress;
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
    /// Its surface, paint and lights where the airport database gives them; the six typed-in
    /// airports have none, and nothing about them changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dress: Option<Dress>,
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
impl Airport {
    /// Whether its data gives none of its runways a light of any kind, and so it has none anywhere.
    /// The six typed-in airports' data doesn't say, and they're lit.
    pub fn unlit(&self) -> bool {
        self.runways.iter().all(|runway| runway.dress.as_ref().is_some_and(|dress| !dress.lit()))
    }

    /// Whether it has a rotating beacon: where the FAA lists its airports', only one it lists, and
    /// elsewhere wherever there are lights. An unlit airport has none (`docs/design/m8-every-airport.md`).
    pub fn has_beacon(&self) -> bool {
        let listed = || {
            crate::catalogue::catalogue()
                .by_exact_code(&self.icao)
                .is_none_or(|entry| !entry.row().beacon.is_empty())
        };
        !self.unlit() && listed()
    }
}
impl Runway {
    /// A bare runway from one point to another (latitude and longitude, radians), its length and
    /// true heading worked out from them.
    pub(crate) fn between((lat, lon): (f64, f64), (end_lat, end_lon): (f64, f64)) -> Self {
        let [north, east] = metres_per_radian((lat + end_lat) / 2.0);
        let dn = (end_lat - lat) * north;
        let de = (end_lon - lon) * east;
        Self {
            id: String::new(),
            lat,
            lon,
            end_lat,
            end_lon,
            elevation: 0.0,
            end_elevation: 0.0,
            width: 0.0,
            length: hypot(&[dn, de]),
            heading: (math::atan2(de, dn) + 2.0 * std::f64::consts::PI) % (2.0 * std::f64::consts::PI),
            displaced: None,
            undulation: None,
            dress: None,
        }
    }
}
impl From<RawRunway> for Runway {
    fn from(r: RawRunway) -> Self {
        Self {
            id: r.id.to_owned(),
            elevation: r.elevation,
            end_elevation: r.end_elevation,
            width: r.width,
            displaced: Some(r.displaced),
            undulation: Some(r.undulation),
            ..Self::between((r.lat * DEG, r.lon * DEG), (r.end_lat * DEG, r.end_lon * DEG))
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
/// The airport `query` means: an exact code among the six, then any airport's, then a name among
/// the six, then the best the catalogue's search finds with a runway to fly from. One without is
/// passed over.
pub fn find_airport(query: &str) -> Option<Airport> {
    let q = query.trim().to_uppercase();
    if q.is_empty() {
        return None;
    }
    let airports = airports();
    if let Some(typed) = airports.iter().find(|a| a.icao == q) {
        return Some(typed.clone());
    }
    let catalogue = crate::catalogue::catalogue();
    if let Some(airport) = catalogue.by_exact_code(&q).and_then(|entry| entry.airport()) {
        return Some(airport);
    }
    if let Some(typed) = airports.into_iter().find(|a| a.name.to_uppercase().contains(&q)) {
        return Some(typed);
    }
    catalogue.search(&q, 50).into_iter().find_map(|entry| entry.airport())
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
