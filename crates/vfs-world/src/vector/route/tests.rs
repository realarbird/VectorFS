use super::*;
use crate::airports::{Airport, find_airport, metres_per_radian};
use crate::tiles::inverse_mercator_v;
use crate::vector::FAR_SEA_ZOOM;
use std::collections::BTreeSet;
use std::f64::consts::{PI, TAU};
use vfs_core::geodesy::WGS84_A;

const AIRPORTS: [&str; 6] = ["KJAC", "KBOS", "KJFK", "KLAX", "EGLL", "RJTT"];
const KNOT: f64 = 1852.0 / 3600.0;

fn airport(icao: &str) -> Airport {
    find_airport(icao).unwrap()
}
/// The airport's region as a flight starts with it, without the pavement area some add.
fn start(airport: &Airport) -> VectorRegion {
    VectorRegion::around_with_far_sea(TileKey::at(airport.lat, airport.lon, VECTOR_ZOOM).unwrap()).unwrap()
}
fn n() -> f64 {
    f64::from(1_u32 << VECTOR_ZOOM)
}
/// A point in z14 tile coordinates as latitude and longitude, in radians.
fn geodetic(x: f64, y: f64) -> (f64, f64) {
    (inverse_mercator_v(y / n()), x / n() * TAU - PI)
}
/// A z14 tile's width at `lat`, in metres, on the sphere Web Mercator draws.
fn tile_metres(lat: f64) -> f64 {
    TAU * WGS84_A * lat.cos() / n()
}

/// buildings-along-the-route.md, gate 13(a): on every runway's final at the six airports, from
/// 3 nm out to 1.5 km past the threshold at 85 kt, the region never moves.
#[test]
fn a_final_never_moves_the_airports_region() {
    for icao in AIRPORTS {
        let airport = airport(icao);
        let region = start(&airport);
        let middle = TileKey::at(airport.lat, airport.lon, VECTOR_ZOOM).unwrap();
        let mut farthest = (0, String::new());
        for runway in &airport.runways {
            let [north, east] = metres_per_radian(runway.lat);
            let (dn, de) = (runway.heading.cos() / north, runway.heading.sin() / east);
            let threshold = runway.displaced.unwrap_or(0.0);
            // Each tenth of a second at 85 kt, about 4 m.
            let step = 85.0 * KNOT / 10.0;
            let mut along = threshold - 3.0 * 1852.0;
            while along <= threshold + 1500.0 {
                let (lat, lon) = (runway.lat + along * dn, runway.lon + along * de);
                let moved = RouteWindow::moved(&region, lat, lon, runway.heading, 85.0 * KNOT);
                assert_eq!(moved, None, "{icao} {} at {along:.0} m from the runway's end", runway.id);
                // How far the look-ahead point gets, in tiles from the middle (4 is the outer ring).
                let ahead = RouteWindow::LOOK_AHEAD * tile_metres(lat);
                let key = TileKey::at(
                    lat + ahead * runway.heading.cos() / north,
                    lon + ahead * runway.heading.sin() / east,
                    VECTOR_ZOOM,
                )
                .unwrap();
                let out = key.x.abs_diff(middle.x).max(key.y.abs_diff(middle.y));
                if out > farthest.0 {
                    farthest = (
                        out,
                        format!("{}, {:+.1} km from the threshold", runway.id, (along - threshold) / 1000.0),
                    );
                }
                along += step;
            }
        }
        println!(
            "{icao}: the look-ahead point at most {} tiles from the middle ({})",
            farthest.0, farthest.1
        );
    }
}

/// Gate 13(b): below 15 m/s, anywhere in the airport's region and on any track, it never moves.
#[test]
fn taxiing_never_moves_the_airports_region() {
    for icao in AIRPORTS {
        let region = start(&airport(icao));
        for key in region.keys().iter().filter(|k| k.z == VECTOR_ZOOM) {
            for (fx, fy) in [(0.01, 0.01), (0.99, 0.01), (0.5, 0.5), (0.01, 0.99), (0.99, 0.99)] {
                let (lat, lon) = geodetic(f64::from(key.x) + fx, f64::from(key.y) + fy);
                for speed in [0.0, 5.0, 14.99] {
                    for degrees in (0..360).step_by(15) {
                        let track = f64::from(degrees).to_radians();
                        assert_eq!(
                            RouteWindow::moved(&region, lat, lon, track, speed),
                            None,
                            "{icao} {key:?}"
                        );
                    }
                }
            }
        }
    }
}

/// Gates 13(c) and (d): straight away from each airport at 110 kt for an hour, on 8 tracks. Every
/// region after the first move is the 7 by 7 with its 3 by 3 far sea, and after every update the
/// look-ahead point's tile is in the region. The distinct tiles asked for beyond the start, and
/// the moves, are reported (the note's table is the estimate).
#[test]
fn an_hour_straight_out_keeps_the_look_ahead_in_a_seven_by_seven() {
    let speed = 110.0 * KNOT;
    let mut range = (usize::MAX, 0);
    for icao in AIRPORTS {
        let airport = airport(icao);
        let mut line = format!("{icao}:");
        for degrees in (0..360).step_by(45) {
            let track = f64::from(degrees).to_radians();
            let (mut x, mut y) = (mercator_u(airport.lon) * n(), mercator_v(airport.lat) * n());
            let first = start(&airport);
            let mut region = first.clone();
            let mut seen: BTreeSet<TileKey> = first.keys().clone();
            let mut moves = 0;
            for _ in 0..3600 {
                let widths = speed / tile_metres(geodetic(x, y).0);
                x += widths * track.sin();
                y -= widths * track.cos();
                let (lat, lon) = geodetic(x, y);
                if let Some(centre) = RouteWindow::moved(&region, lat, lon, track, speed) {
                    region = VectorRegion::route(centre).unwrap();
                    moves += 1;
                    let near: BTreeSet<TileKey> =
                        region.keys().iter().filter(|k| k.z == VECTOR_ZOOM).copied().collect();
                    let far = region.keys().iter().filter(|k| k.z == FAR_SEA_ZOOM).count();
                    assert_eq!((near.len(), far, region.keys().len()), (49, 9, 58), "{icao} {degrees}°");
                    assert!(near.iter().all(|k| k.x.abs_diff(centre.x) <= 3 && k.y.abs_diff(centre.y) <= 3));
                    seen.extend(region.keys().iter().copied());
                }
                // The look-ahead point's tile itself, not through the rule.
                let look = RouteWindow::ahead(lat, lon, track, speed, RouteWindow::LOOK_AHEAD).unwrap();
                assert!(
                    region.keys().contains(&look),
                    "{icao} {degrees}°: the look-ahead tile left the region"
                );
            }
            let new = seen.len() - first.keys().len();
            range = (range.0.min(new), range.1.max(new));
            line += &format!(" {degrees}° {new} ({moves} moves),");
        }
        println!("{}", line.trim_end_matches(','));
    }
    println!("tiles new in an hour at 110 kt, 7 by 7: {} to {}", range.0, range.1);
}

/// The region en route is 7 by 7 and its far sea, which holds it, across the dateline too.
#[test]
fn the_route_region_is_seven_by_seven_and_its_far_sea() {
    let centre = TileKey { z: VECTOR_ZOOM, x: 4955, y: 6060 };
    let region = VectorRegion::route(centre).unwrap();
    assert_eq!(region.keys().len(), 58);
    let far: Vec<_> = region.keys().iter().filter(|k| k.z == FAR_SEA_ZOOM).copied().collect();
    assert!(
        region
            .keys()
            .iter()
            .filter(|k| k.z == VECTOR_ZOOM)
            .all(|&k| far.contains(&crate::stream::ancestor(k, FAR_SEA_ZOOM)))
    );
    let dateline = VectorRegion::route(TileKey { z: VECTOR_ZOOM, x: 0, y: 6060 }).unwrap();
    assert!(dateline.keys().contains(&TileKey { z: VECTOR_ZOOM, x: (1 << VECTOR_ZOOM) - 3, y: 6060 }));
    assert_eq!(dateline.keys().len(), 58);
    // The airport's region is as it was: `around`'s 9 by 9 and the far sea round it.
    let around = VectorRegion::around_with_far_sea(centre).unwrap();
    assert_eq!(around.keys().len(), 90);
    assert!(VectorRegion::around(centre).unwrap().keys().is_subset(around.keys()));
}
