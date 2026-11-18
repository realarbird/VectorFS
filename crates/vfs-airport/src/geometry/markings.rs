//! Painted ground markings from OpenStreetMap (`data/<ICAO>/markings.json`): runway holding
//! positions, taxilanes and stands' lead-in lines. Drawing data only: the physics surface and its
//! identity come from the pavement bake.

use serde::Deserialize;

const KJAC: &str = include_str!("../../data/KJAC/markings.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    schema: u32,
    airport: String,
    license: String,
    attribution: String,
    source: String,
    fetched: String,
    lines: Vec<Line>,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
enum Kind {
    HoldingPosition,
    Taxilane,
    ParkingPosition,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "kept so the extract can be checked against the map")]
struct Line {
    kind: Kind,
    id: u64,
    version: u64,
    timestamp: String,
    name: String,
    points: Vec<[f64; 2]>,
}

/// A polyline of geodetic latitude and longitude, radians.
pub(super) type Polyline = Vec<[f64; 2]>;

/// An airport's mapped markings.
#[derive(Debug, Default)]
pub(super) struct Markings {
    /// Runway holding positions, each across its taxiway.
    pub holds: Vec<Polyline>,
    /// Taxilanes and stands' lead-in lines: plain yellow lines to follow on an apron.
    pub guides: Vec<Polyline>,
}

/// `icao`'s mapped markings; none for an airport without data. Data that do not validate are an
/// error.
pub(super) fn markings(icao: &str) -> Result<Markings, String> {
    let source = match icao {
        "KJAC" => KJAC,
        _ => return Ok(Markings::default()),
    };
    let data: Data = serde_json::from_str(source).map_err(|error| error.to_string())?;
    let valid = |p: &[f64; 2]| p.iter().all(|c| c.is_finite()) && p[0].abs() <= 85.0 && p[1].abs() <= 180.0;
    if data.schema != 1
        || data.airport != icao
        || data.license != "ODbL-1.0"
        || !data.attribution.contains("OpenStreetMap contributors")
        || data.source.is_empty()
        || data.fetched.is_empty()
        || data
            .lines
            .iter()
            .any(|line| line.id == 0 || line.points.len() < 2 || !line.points.iter().all(valid))
    {
        return Err("invalid marking data".to_owned());
    }
    let degrees = std::f64::consts::PI / 180.0;
    let mut out = Markings::default();
    for line in data.lines {
        let points = line.points.into_iter().map(|p| p.map(|c| c * degrees)).collect();
        match line.kind {
            Kind::HoldingPosition => out.holds.push(points),
            Kind::Taxilane | Kind::ParkingPosition => out.guides.push(points),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kjac_has_its_holding_positions_taxilanes_and_lead_in_lines_and_others_none() {
        let kjac = markings("KJAC").unwrap();
        assert_eq!(kjac.holds.len(), 4);
        assert!(kjac.holds.iter().all(|line| line.len() >= 3));
        assert_eq!(kjac.guides.len(), 2 + 11);
        let none = markings("KBOS").unwrap();
        assert!(none.holds.is_empty() && none.guides.is_empty());
    }
}
