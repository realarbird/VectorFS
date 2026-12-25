//! What the scenery keeps off the runways of an airport from the database
//! (docs/design/m8-every-airport.md): the map's buildings, roads and trees know nothing of them.

use std::f64::consts::PI;

use vfs_scenery::{ExclusionPolygon, MAX_EXCLUSIONS};
use vfs_world::airports::{Airport, Runway, metres_per_radian};

use crate::kit::AirportKit;

/// How far past a runway's sides and ends it's kept clear, metres: more than the trainer's wing
/// reaches past the wheels at the edge.
const MARGIN_M: f64 = 15.0;

/// Everything the scenery leaves out at `airport`: what the kit stands in for, and its runways.
pub fn exclusions(kit: Option<&AirportKit>, airport: &Airport) -> Vec<ExclusionPolygon> {
    let mut all = kit.map_or_else(Vec::new, |kit| kit.exclusion_polygons(airport));
    all.extend(runways(airport));
    all.truncate(MAX_EXCLUSIONS);
    all
}

/// The ground of each of `airport`'s runways that comes from the database. The six typed-in
/// airports keep the scenery they have.
fn runways(airport: &Airport) -> impl Iterator<Item = ExclusionPolygon> {
    // Each runway is there twice, once from each end; its first is the one that starts it.
    let ends = airport.runways.iter().enumerate().filter(|(_, end)| end.dress.is_some());
    let once = ends.filter(|(i, end)| !airport.runways[..*i].iter().any(|before| is_other_end(before, end)));
    once.filter_map(|(_, end)| ExclusionPolygon::new(corners(end)).ok())
}

/// Whether two ends are one runway's: each starts where the other ends.
fn is_other_end(first: &Runway, second: &Runway) -> bool {
    (first.lat, first.lon) == (second.end_lat, second.end_lon)
        && (first.end_lat, first.end_lon) == (second.lat, second.lon)
}

/// The corners of the ground to keep clear, latitude and longitude, radians.
fn corners(end: &Runway) -> Vec<(f64, f64)> {
    let (sin, cos) = end.heading.sin_cos();
    let side = 0.5 * end.width + MARGIN_M;
    // From the start or the end of the runway, so far along it and to its right.
    let corner = |lat: f64, lon: f64, along: f64, right: f64| {
        let [north, east] = metres_per_radian(lat);
        let (dn, de) = (along * cos - right * sin, along * sin + right * cos);
        (lat + dn / north, (lon + de / east + PI).rem_euclid(2.0 * PI) - PI)
    };
    let start = |right| corner(end.lat, end.lon, -MARGIN_M, right);
    let far = |right| corner(end.end_lat, end.end_lon, MARGIN_M, right);
    vec![start(-side), far(-side), far(side), start(side)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_world::airports::airports;
    use vfs_world::catalogue::catalogue;

    #[test]
    fn every_runway_from_the_database_is_kept_clear_once_and_the_six_are_left_alone() {
        for airport in airports() {
            assert_eq!(runways(&airport).count(), 0, "{}", airport.icao);
        }
        let mut most = 0;
        for entry in catalogue().entries() {
            let Some(airport) = entry.airport().filter(|a| a.runways[0].dress.is_some()) else { continue };
            let cleared: Vec<_> = runways(&airport).collect();
            assert_eq!(cleared.len(), entry.row().runways.len(), "{entry:?}");
            most = most.max(cleared.len());
        }
        assert!((8..=MAX_EXCLUSIONS).contains(&most), "{most}");
    }

    #[test]
    fn the_ground_kept_clear_is_the_runways_and_a_margin() {
        // Metres from one place to another close by.
        let apart = |a: (f64, f64), b: (f64, f64)| {
            let [north, east] = metres_per_radian(0.5 * (a.0 + b.0));
            ((b.0 - a.0) * north).hypot((b.1 - a.1) * east)
        };
        // Labasa, at 179° E, and Eielson, long and at 65° N.
        for code in ["NFNL", "PAEI"] {
            let airport = vfs_world::airports::find_airport(code).unwrap();
            let end = &airport.runways[0];
            let corners = corners(end);
            let (long, wide) = (end.length + 30.0, end.width + 30.0);
            let sides = [0, 1, 2, 3].map(|i| apart(corners[i], corners[(i + 1) % 4]));
            for (side, want) in sides.into_iter().zip([long, wide, long, wide]) {
                assert!((side - want).abs() < 0.1, "{code}: {sides:?}, {long} by {wide}");
            }
            // The runway's middle is the middle of it.
            let middle = (0.5 * (end.lat + end.end_lat), 0.5 * (end.lon + end.end_lon));
            let to = [0, 1, 2, 3].map(|i| apart(middle, corners[i]));
            assert!(to.iter().all(|d| (d - 0.5 * long.hypot(wide)).abs() < 1.0), "{code}: {to:?}");
        }
    }
}
