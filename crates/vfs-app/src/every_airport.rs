//! Where a flight starts at every airport of the database: the app's part of gate 3 of
//! docs/design/m8-every-airport.md.

use std::sync::Arc;

use vfs_core::geodesy::{from_ecef, ned_basis, normal_gravity, to_ecef};
use vfs_core::math::{add, scale};
use vfs_core::types::{AircraftDefinition, TerrainSampler};
use vfs_sim::aerodynamics::mass_properties;
use vfs_sim::aircraft::trainer_with_systems;
use vfs_sim::trim::InitialCondition;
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

/// Checks that `aircraft` parked at `start` stands on its wheels: by sums of its own, from the start's
/// height and pitch, that the struts' loads carry its weight and balance about its CG, both to what
/// 0.01 mm on every strut comes to, and that none is unloaded or past its travel. Returns whether it
/// does. A start that says no pitch has fallen back to the level one, whose lowest wheel is at the
/// ground (docs/design/m8-runway-start-attitude.md).
pub(crate) fn stands(
    name: &str,
    start: &InitialCondition,
    surface: &SurfaceSnapshot,
    aircraft: &AircraftDefinition,
) -> bool {
    const OFF_M: f64 = 1e-5;
    let Some(pitch) = start.flight_path else {
        let wheels = aircraft.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
        let gap = start.altitude_msl - wheels - surface.sample(start.lat, start.lon).height_msl;
        assert!(gap.abs() < 1e-9, "{name}: level, its wheels {gap} m off the ground");
        return false;
    };
    let mass = mass_properties(aircraft, start.fuel.unwrap_or(aircraft.fuel_capacity));
    let altitude = start.altitude_msl + surface.geoid(start.lat, start.lon);
    let cg = to_ecef(start.lat, start.lon, altitude);
    let [north, east, down] = ned_basis(start.lat, start.lon);
    let (turn, tilt) = (start.heading.sin_cos(), pitch.sin_cos());
    let (mut load, mut moment, mut slack) = (0.0, 0.0, [0.0; 2]);
    for gear in &aircraft.gear {
        let [x, y, z] = [0, 1, 2].map(|i| gear.position[i] - mass.cg[i]);
        let (ahead, below) = (x * tilt.1 + z * tilt.0, z * tilt.1 - x * tilt.0);
        let (to_north, to_east) = (ahead * turn.1 - y * turn.0, ahead * turn.0 + y * turn.1);
        let level = add(scale(north, to_north), scale(east, to_east));
        let axle = from_ecef(add(cg, add(level, scale(down, below))));
        let pressed = surface.sample(axle.lat, axle.lon).height_ellipsoid + gear.radius - axle.altitude;
        assert!(pressed > 0.0 && pressed < gear.max_travel, "{name}: {} pressed in {pressed} m", gear.id);
        load += gear.stiffness * pressed;
        moment += gear.stiffness * pressed * ahead;
        slack[0] += gear.stiffness * OFF_M;
        slack[1] += gear.stiffness * OFF_M * ahead.abs();
    }
    let weight = mass.mass * normal_gravity(start.lat, altitude);
    assert!((load - weight).abs() < slack[0], "{name}: {load} N on its wheels, and it weighs {weight}");
    assert!(moment.abs() < slack[1], "{name}: {moment} N m about its CG");
    true
}

/// Checks both starts at each of an airport's runway ends. Returns how many have no final, and how many
/// runway starts are level, for want of a wheel on the ground.
fn starts(airport: &Airport, geoid: &Arc<Geoid>) -> [usize; 2] {
    let aircraft = trainer_with_systems();
    let mut surface = SurfaceSnapshot::new(geoid.clone());
    surface.set_airport(airport).unwrap_or_else(|error| panic!("{}: {error}", airport.icao));
    let (mut without, mut level) = (0, 0);
    for runway in &airport.runways {
        let name = format!("{} {}", airport.icao, runway.id);
        let parked = runway_start(airport, &runway.id, &surface, &aircraft).expect(&name);
        let (along, right) = along_and_right(runway, parked.lat, parked.lon);
        let left = runway.length - runway.displaced.unwrap_or(0.0) - along;
        assert!(along > 0.0 && left > 0.0 && right.abs() < 0.5, "{name}: {along} {left} {right}");
        let ground = surface.sample(parked.lat, parked.lon).height_msl;
        level += usize::from(!stands(&name, &parked, &surface, &aircraft));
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
    [without, level]
}

#[test]
fn a_flight_starts_on_or_over_the_runway_at_every_airport() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
    let geoid = Arc::new(Geoid::parse_pgm(&std::fs::read(path).expect("geoid file")).expect("geoid"));
    let all: Vec<Airport> = catalogue().entries().filter_map(|entry| entry.airport()).collect();
    // As many at once as the machine has cores.
    let share = all.len().div_ceil(std::thread::available_parallelism().map_or(1, usize::from));
    let sum = |a: [usize; 2], b: [usize; 2]| [a[0] + b[0], a[1] + b[1]];
    let [without, level] = std::thread::scope(|scope| {
        let geoid = &geoid;
        let parts = all.chunks(share).map(|part| {
            scope.spawn(move || part.iter().map(|airport| starts(airport, geoid)).fold([0; 2], sum))
        });
        parts.collect::<Vec<_>>().into_iter().map(|part| part.join().unwrap()).fold([0; 2], sum)
    });
    let listed = all.iter().flat_map(|airport| &airport.runways).filter(|end| final_nm(end) == 0).count();
    assert!(all.len() > 13_000 && without == listed && without > 0, "{} {without} {listed}", all.len());
    let ends = all.iter().map(|airport| airport.runways.len()).sum::<usize>();
    // Where two runways' ground meets under the airplane it can lie 2 to 5 degrees across, and one of its
    // mains would hang clear: EDAH 10R and 28L, EDQE 08 and 08L, GE72 12, HHAS 25 and 30, LLHB 15, OIAI 12,
    // RKRN 28L and SKUA 25.
    println!("{level} of {ends} runway starts are level");
    assert_eq!(level, 11, "of {ends} runway starts, for want of a wheel on the ground");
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
