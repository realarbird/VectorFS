//! Runway holding position lines, from OpenStreetMap (`data/<ICAO>/holding-positions.json`).
//! Drawing data only: the physics surface and its identity come from the pavement bake.

use serde::Deserialize;

const KJAC: &str = include_str!("../../data/KJAC/holding-positions.json");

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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "kept so the extract can be checked against the map")]
struct Line {
    id: u64,
    version: u64,
    timestamp: String,
    name: String,
    points: Vec<[f64; 2]>,
}

/// `icao`'s runway holding position lines, each a polyline of geodetic latitude and longitude in
/// radians; none for an airport without data. Data that do not validate are an error.
pub(super) fn lines(icao: &str) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let source = match icao {
        "KJAC" => KJAC,
        _ => return Ok(Vec::new()),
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
        return Err("invalid holding position data".to_owned());
    }
    let degrees = std::f64::consts::PI / 180.0;
    Ok(data
        .lines
        .into_iter()
        .map(|line| line.points.into_iter().map(|p| p.map(|c| c * degrees)).collect())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kjac_has_its_four_runway_holding_lines_and_others_none() {
        let kjac = lines("KJAC").unwrap();
        assert_eq!(kjac.len(), 4);
        assert!(kjac.iter().all(|line| line.len() >= 3));
        assert!(lines("KBOS").unwrap().is_empty());
    }
}
