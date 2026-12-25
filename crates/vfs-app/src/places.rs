//! Where the GPS can be sent direct to (docs/design/m8-radio-navigation.md): any airport of the
//! database, and any radio station.

use vfs_core::geodesy::Geodetic;
use vfs_core::math::DEG;
use vfs_ui::{AirportChoice, AirportSource, ChartPoint};
use vfs_world::catalogue::catalogue;
use vfs_world::stations::{stations, table::StationRow};

use crate::map_airports::Database;

/// The most stations among a search's results, so that a common word still finds airports, and
/// the airports don't crowd them out.
const MOST_STATIONS: usize = 15;

/// The airports and the stations, those nearest `here` first where they share an ident.
pub struct Places {
    pub here: Geodetic,
}

impl AirportSource for Places {
    fn search(&self, query: &str, limit: usize) -> Vec<AirportChoice> {
        let heard = stations().search(query, (self.here.lat, self.here.lon), MOST_STATIONS.min(limit));
        let mut found = Database.search(query, limit - heard.len());
        // An airport of just that code first, then such stations, then what else the words find.
        let exact = catalogue().by_exact_code(query).map(|entry| entry.code());
        let first = usize::from(exact.is_some() && found.first().map(|a| a.icao.as_str()) == exact);
        let named = query.trim().to_uppercase();
        let (same, others): (Vec<_>, Vec<_>) = heard.into_iter().partition(|s| s.ident == named);
        found.splice(first..first, same.into_iter().map(listed));
        found.extend(others.into_iter().map(listed));
        found
    }

    fn nearest(&self, lat: f64, lon: f64, limit: usize) -> Vec<AirportChoice> {
        Database.nearest(lat, lon, limit)
    }

    fn find(&self, code: &str) -> Option<AirportChoice> {
        Database.find(code)
    }

    fn points(&self) -> Vec<ChartPoint> {
        Database.points()
    }
}

/// A station as the search lists it.
fn listed(station: &StationRow) -> AirportChoice {
    let country = catalogue().country(&station.country);
    AirportChoice {
        icao: station.ident.clone(),
        name: station.name.clone(),
        place: country.to_owned(),
        at: station.at.map(|v| f64::from(v) / 1e7),
        station: Some(format!("{} {}", station.kind.name(), frequency(station.khz))),
        ..Default::default()
    }
}

/// A station's frequency as charts print it: an NDB's in kHz, any other's in MHz.
fn frequency(khz: u32) -> String {
    if khz < 2_000 { format!("{khz} kHz") } else { format!("{:.2}", f64::from(khz) / 1_000.0) }
}

/// Where `choice` is, on the ellipsoid.
pub fn position(choice: &AirportChoice) -> Geodetic {
    let [lat, lon] = choice.at.map(|v| v * DEG);
    Geodetic { lat, lon, altitude: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(lat: f64, lon: f64) -> Places {
        Places { here: Geodetic { lat: lat * DEG, lon: lon * DEG, altitude: 0.0 } }
    }

    fn codes(found: &[AirportChoice]) -> Vec<(&str, bool)> {
        found.iter().map(|c| (c.icao.as_str(), c.station.is_some())).collect()
    }

    #[test]
    fn an_airport_s_code_and_its_vor_s_are_both_found() {
        let teton = places(43.6, -110.7);
        // Jackson Hole's own code, and the VOR beside it.
        let found = teton.search("jac", 50);
        assert_eq!(codes(&found)[..2], [("KJAC", false), ("JAC", true)], "{:?}", codes(&found));
        assert_eq!(found[1].station.as_deref(), Some("VOR-DME 115.40"));
        let found = teton.search("KJAC", 50);
        assert_eq!(found[0].icao, "KJAC");
        for query in ["san", "denver", "a"] {
            let found = teton.search(query, 50);
            let stations = found.iter().filter(|c| c.station.is_some()).count();
            assert!((1..=MOST_STATIONS).contains(&stations) && found.len() <= 50, "{query}: {stations}");
            assert!(found.len() > stations, "{query}");
        }
        assert!(teton.search("  ", 50).is_empty());
    }

    #[test]
    fn stations_that_share_an_ident_come_nearest_first() {
        let shared = |at: [f64; 2]| {
            let found = places(at[0], at[1]).search("AB", 50);
            let first = found.into_iter().find(|c| c.station.is_some() && c.icao == "AB").unwrap();
            vfs_core::geodesy::distance_bearing(
                position(&first),
                Geodetic { lat: at[0] * DEG, lon: at[1] * DEG, altitude: 0.0 },
            )[0]
        };
        let all: Vec<_> = stations().all().iter().filter(|s| s.ident == "AB").collect();
        assert!(all.len() > 1);
        for station in all {
            assert!(shared(station.at.map(|v| f64::from(v) / 1e7)) < 1.0);
        }
    }
}
