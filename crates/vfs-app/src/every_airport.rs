//! Where a flight starts at every airport of the database: the app's part of gate 3 of
//! docs/design/m8-every-airport.md.

use std::sync::Arc;

use vfs_core::types::TerrainSampler;
use vfs_sim::aircraft::trainer_with_systems;
use vfs_world::SurfaceSnapshot;
use vfs_world::airports::{Airport, Runway, airports, approach_point, metres_per_radian};
use vfs_world::catalogue::catalogue;
use vfs_world::geoid::Geoid;

use crate::flight::{approach_start, final_nm, no_final, runway_start};
use crate::world::first_runway;

/// How far a place is along `runway` from its painted threshold, and to its right, metres.
fn along_and_right(runway: &Runway, lat: f64, lon: f64) -> (f64, f64) {
    let threshold = approach_point(runway, 0.0);
    let [north, east] = metres_per_radian(0.5 * (lat + threshold.lat));
    let turn = std::f64::consts::TAU;
    let dlon = (lon - threshold.lon + 0.5 * turn).rem_euclid(turn) - 0.5 * turn;
    let (dn, de) = ((lat - threshold.lat) * north, dlon * east);
    let (sin, cos) = runway.heading.sin_cos();
    (dn * cos + de * sin, de * cos - dn * sin)
}

/// Checks both starts at each of an airport's runway ends. Returns how many have no final.
fn starts(airport: &Airport, geoid: &Arc<Geoid>) -> usize {
    let aircraft = trainer_with_systems();
    let wheels = aircraft.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
    let mut surface = SurfaceSnapshot::new(geoid.clone());
    surface.set_airport(airport).unwrap_or_else(|error| panic!("{}: {error}", airport.icao));
    let mut without = 0;
    for runway in &airport.runways {
        let name = format!("{} {}", airport.icao, runway.id);
        let parked = runway_start(airport, &runway.id, &surface, &aircraft).expect(&name);
        let (along, right) = along_and_right(runway, parked.lat, parked.lon);
        let left = runway.length - runway.displaced.unwrap_or(0.0) - along;
        assert!(along > 0.0 && left > 0.0 && right.abs() < 0.5, "{name}: {along} {left} {right}");
        let ground = surface.sample(parked.lat, parked.lon).height_msl;
        assert!((parked.altitude_msl - wheels - ground).abs() < 1e-9, "{name}");
        // The ground there is at the runway's own height, or where another's ground reaches it
        // (`PATCH_BLEND` in surface.rs), between the two.
        let near = airport.runways.iter().filter(|other| {
            let (along, right) = along_and_right(other, parked.lat, parked.lon);
            let along = along + other.displaced.unwrap_or(0.0);
            right.abs() < 0.5 * other.width + 130.0 && (-165.0..other.length + 165.0).contains(&along)
        });
        let heights: Vec<f64> = near.flat_map(|r| [r.elevation, r.end_elevation]).collect();
        let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
        let high = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert!((low - 0.05..=high + 0.05).contains(&ground), "{name}: {ground} isn't in {low} to {high}");

        let miles = f64::from(final_nm(runway));
        let approach = approach_start(airport, &runway.id, &surface);
        assert_eq!(approach.is_err(), miles == 0.0, "{name}");
        assert_eq!(no_final(airport, &runway.id), miles == 0.0, "{name}");
        let Ok(start) = approach else {
            without += 1;
            continue;
        };
        let (along, right) = along_and_right(runway, start.lat, start.lon);
        assert!((along + miles * 1_852.0).abs() < 25.0 && right.abs() < 25.0, "{name}: {along} {right}");
        let threshold = approach_point(runway, 0.0);
        let over = start.altitude_msl - (threshold.altitude - runway.undulation.unwrap_or(0.0));
        // On the 3° slope or over it: 97 m a mile.
        assert!(over > 97.0 * miles, "{name}: {over} m over the threshold from {miles} nm");
    }
    without
}

#[test]
fn a_flight_starts_on_or_over_the_runway_at_every_airport() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
    let geoid = Arc::new(Geoid::parse_pgm(&std::fs::read(path).expect("geoid file")).expect("geoid"));
    let all: Vec<Airport> = catalogue().entries().filter_map(|entry| entry.airport()).collect();
    // As many at once as the machine has cores.
    let share = all.len().div_ceil(std::thread::available_parallelism().map_or(1, usize::from));
    let without: usize = std::thread::scope(|scope| {
        let geoid = &geoid;
        let parts = all.chunks(share).map(|part| {
            scope.spawn(move || part.iter().map(|airport| starts(airport, geoid)).sum::<usize>())
        });
        parts.collect::<Vec<_>>().into_iter().map(|part| part.join().unwrap()).sum()
    });
    let listed = all.iter().flat_map(|airport| &airport.runways).filter(|end| final_nm(end) == 0).count();
    assert!(all.len() > 13_000 && without == listed && without > 0, "{} {without} {listed}", all.len());
}

#[test]
fn a_flight_with_no_runway_named_takes_one_with_a_final_and_the_six_theirs() {
    for airport in airports() {
        let named = airport.runways.iter().position(|r| r.id == "19").unwrap_or(0);
        assert_eq!(first_runway(&airport), named, "{}", airport.icao);
    }
    for entry in catalogue().entries() {
        let Some(airport) = entry.airport().filter(|a| a.runways[0].dress.is_some()) else { continue };
        let first = &airport.runways[first_runway(&airport)];
        let some = airport.runways.iter().any(|end| final_nm(end) > 0);
        assert_eq!(final_nm(first) > 0, some, "{}", airport.icao);
        let longer = airport.runways.iter().find(|r| final_nm(r) > 0 && r.length > first.length + 1.0);
        assert!(longer.is_none(), "{}: {} is longer than {}", airport.icao, longer.unwrap().id, first.id);
    }
}
