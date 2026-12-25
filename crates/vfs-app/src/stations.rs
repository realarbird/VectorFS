//! Whose weather an airport has (docs/design/m8-every-airport.md): its own station's report, or
//! where it has none, the nearest larger airport's that does.

use vfs_core::types::Weather;
use vfs_world::airports::Airport;
use vfs_world::catalogue::catalogue;
use vfs_world::catalogue::table::Kind;
use vfs_world::metar::{MetarError, MetarObservation, MetarReport, valid_station};

/// The farthest station asked, metres, and the most of them.
const FARTHEST_M: f64 = 100_000.0;
const OTHERS: usize = 4;
const NM: f64 = 1_852.0;

/// A weather station to ask.
#[derive(Clone, Debug, PartialEq)]
pub struct Station {
    pub code: String,
    /// Metres over the sea, which its cloud heights are over.
    pub elevation: f64,
    /// How far it is from the airport, metres.
    pub distance: f64,
}

/// The stations to ask for `airport`'s weather, in order: its own, where its code can be one, and
/// the nearest large and medium airports'.
pub fn stations(airport: &Airport) -> Vec<Station> {
    let own = valid_station(&airport.icao).then(|| Station {
        code: airport.icao.clone(),
        elevation: airport.elevation,
        distance: 0.0,
    });
    let reports = |row: &vfs_world::catalogue::table::AirportRow| {
        row.kind != Kind::Small && valid_station(&row.icao) && row.icao != airport.icao
    };
    let near = catalogue().nearest_of(airport.lat, airport.lon, OTHERS, |entry| reports(entry.row()));
    let near = near.into_iter().filter(|(_, distance)| *distance <= FARTHEST_M);
    let others = near.map(|(entry, distance)| {
        let row = entry.row();
        let elevation = row.elevation.map_or(airport.elevation, |dm| f64::from(dm) / 10.0);
        Station { code: row.icao.clone(), elevation, distance }
    });
    own.into_iter().chain(others).collect()
}

/// The first report `ask` gets from `stations`, read as the weather at an airport `elevation` over
/// the sea. A station with none passes to the next; any other failure ends it, as the next would
/// only fail the same way.
pub fn observe(
    stations: &[Station],
    elevation: f64,
    base: Weather,
    now_ms: i64,
    mut ask: impl FnMut(&str) -> Result<MetarReport, MetarError>,
) -> Result<MetarObservation, String> {
    for station in stations {
        match ask(&station.code) {
            Ok(report) => {
                let read = report.observation(base, now_ms, station.elevation);
                let mut observation = read.map_err(|error| error.to_string())?;
                // Its clouds are so high over the station, and the app has them over the airport.
                let over = |base: f64| (base + station.elevation - elevation).max(0.0);
                if station.distance > 0.0 && !observation.cloud_layers.is_empty() {
                    observation.weather.cloud_base = over(observation.weather.cloud_base);
                    for layer in &mut observation.cloud_layers {
                        layer.base_agl = over(layer.base_agl);
                    }
                }
                return Ok(observation);
            }
            Err(MetarError::NoReport(_)) => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    let within = (FARTHEST_M / NM).round();
    Err(match stations {
        [] => format!("no weather station within {within} nm"),
        _ => {
            let asked: Vec<&str> = stations.iter().map(|station| station.code.as_str()).collect();
            format!("no current METAR within {within} nm (asked {})", asked.join(", "))
        }
    })
}

/// Which station a report for `airport` is from and how far it is, "KXXX, 12 nm away": nothing where
/// it's the airport's own.
pub fn away(airport: &Airport, reporting: &str) -> Option<String> {
    if reporting == airport.icao {
        return None;
    }
    let from = stations(airport).into_iter().find(|station| station.code == reporting)?;
    Some(format!("{reporting}, {:.0} nm away", (from.distance / NM).max(1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_795_283_600_000;

    fn airport(code: &str) -> Airport {
        vfs_world::airports::find_airport(code).unwrap()
    }

    fn report(station: &str) -> MetarReport {
        MetarReport {
            raw: format!("{station} 211853Z 19010KT 10SM OVC010 05/03 A2992"),
            observed_at: None,
            fetched_at: "2026-11-21T18:55:00.000Z".to_owned(),
            stale: false,
        }
    }

    /// Asks as if only `reporting` had reports, and says who was asked.
    fn ask(code: &str, reporting: &[&str]) -> (Result<MetarObservation, String>, Vec<String>) {
        let mut asked = Vec::new();
        let place = airport(code);
        let observed = observe(&stations(&place), place.elevation, Weather::default(), NOW, |station| {
            asked.push(station.to_owned());
            let has = reporting.contains(&station);
            has.then(|| report(station)).ok_or_else(|| MetarError::NoReport(station.to_owned()))
        });
        (observed, asked)
    }

    #[test]
    fn an_airport_without_a_station_takes_the_nearest_and_says_which() {
        // Its own first, and no other is asked.
        let (observed, asked) = ask("KDEN", &["KDEN", "KAPA"]);
        assert_eq!(
            (observed.unwrap().station.as_str(), asked.as_slice()),
            ("KDEN", &["KDEN".to_owned()][..])
        );
        assert_eq!(away(&airport("KDEN"), "KDEN"), None);

        // Pecan Plantation in Texas has no code a station could have.
        let strip = airport("0TX1");
        let near = stations(&strip);
        assert!(!near.is_empty() && near.len() <= OTHERS, "{near:?}");
        assert!(near.iter().all(|s| s.distance > 0.0 && s.distance <= FARTHEST_M));
        assert!(near.windows(2).all(|pair| pair[0].distance <= pair[1].distance));
        // The nearest has no report, so the next one's is taken, and the label names it.
        let second = near[1].clone();
        let (observed, asked) = ask("0TX1", &[&second.code]);
        assert_eq!(asked, [near[0].code.clone(), second.code.clone()]);
        assert_eq!(observed.unwrap().station, second.code);
        let label = away(&strip, &second.code).unwrap();
        assert_eq!(label, format!("{}, {:.0} nm away", second.code, second.distance / NM));
    }

    #[test]
    fn with_no_station_to_ask_or_none_reporting_there_is_no_weather() {
        // Easter Island: nothing else for 1,000 nautical miles.
        let far = airport("SCIP");
        assert_eq!(stations(&far).len(), 1);
        let (observed, _) = ask("SCIP", &[]);
        assert_eq!(observed.unwrap_err(), "no current METAR within 54 nm (asked SCIP)");
        let none = observe(&[], 0.0, Weather::default(), NOW, |_| unreachable!());
        assert_eq!(none.unwrap_err(), "no weather station within 54 nm");
    }

    #[test]
    fn a_network_failure_ends_the_asking() {
        let mut asked = 0;
        let observed = observe(&stations(&airport("0TX1")), 0.0, Weather::default(), NOW, |_| {
            asked += 1;
            Err(MetarError::Unavailable("no route to host".to_owned()))
        });
        assert_eq!((observed.unwrap_err().contains("no route to host"), asked), (true, 1));
    }

    #[test]
    fn a_borrowed_reports_clouds_and_warmth_are_the_stations() {
        let near = |elevation| [Station { code: "KXYZ".to_owned(), elevation, distance: 5_000.0 }];
        let at = |stations: &[Station], airport| {
            observe(stations, airport, Weather::default(), NOW, |s| Ok(report(s))).unwrap()
        };
        // Overcast 1,000 ft over a station 200 m up is 104.8 m over an airport 400 m up, and on
        // the ground of one at 1,500 m.
        let base = |airport| at(&near(200.0), airport).weather.cloud_base;
        assert!((base(200.0) - 304.8).abs() < 1e-9 && (base(400.0) - 104.8).abs() < 1e-9);
        assert_eq!(base(1_500.0), 0.0);
        let observed = at(&near(200.0), 400.0);
        assert!((observed.cloud_layers[0].base_agl - 104.8).abs() < 1e-9);
        // The airport's own report is taken as it is, whatever height each source gives.
        let own = [Station { code: "KXYZ".to_owned(), elevation: 200.0, distance: 0.0 }];
        assert_eq!(at(&own, 201.0).weather.cloud_base, 1_000.0 * 0.3048);
        // 5 °C is 9.75 °C warmer for the standard atmosphere at 1,500 m than at the sea.
        let warmth = |station| at(&near(station), 0.0).weather.temperature_delta;
        assert!((warmth(1_500.0) - warmth(0.0) - 9.75).abs() < 0.01);
    }
}
