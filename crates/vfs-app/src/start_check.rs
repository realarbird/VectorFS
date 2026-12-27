//! Whether the ground, the runway and an airplane stood on it are at one height where a flight
//! starts: gate 7 of docs/design/m8-every-airport.md, for the runways that come from the database.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use vfs_core::geodesy::normal_gravity;
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{AircraftDefinition, EnvironmentSnapshot, TerrainQuality, TerrainSampler, Weather};
use vfs_sim::aerodynamics::mass_properties;
use vfs_sim::engine::SimulationEngine;
use vfs_sim::trim::InitialCondition;
use vfs_world::SurfaceSnapshot;
use vfs_world::airports::{approach_point, metres_per_radian};
use vfs_world::tiles::TileKey;

use crate::flight;
use crate::world::{World, contact_resident};

/// How long the start's elevation tiles get to arrive.
const LIMIT: Duration = Duration::from_secs(90);
/// How closely the heights agree, metres.
const AGREE_M: f64 = 0.5;
/// How far the tiles' own ground may stand off the runway laid on it, metres: as far as the
/// database's recipe lets a stated elevation stand off ground that's like a runway's.
const GROUND_M: f64 = 30.0;
/// The same under a final's start, where the ground can be a hillside: between its posts, up to 5 m
/// apart, the drawn terrain cuts the corners of the surface contact has.
const FINAL_AGREE_M: f64 = 1.0;
/// The least an airplane starts over the ground on final, metres: the least the database leaves
/// under one.
const FINAL_CLEAR_M: f64 = 15.0;
/// The finest terrain node drawn, as one under a parked airplane is, and its posts along a side
/// (vfs-terrain's `MAX_ZOOM` and `mesh::GRID`).
const DRAWN_ZOOM: u8 = 18;
const POSTS: usize = 33;

/// Heights over the sea at a place a little past a runway's threshold, metres.
#[derive(Debug, Clone, Copy)]
struct Heights {
    /// What the wheels touch.
    contact: f64,
    /// The terrain as it's drawn, between its posts.
    drawn: f64,
    /// The runway's own line from end to end.
    runway: f64,
    /// The wheels of an airplane started there.
    wheels: f64,
    /// The elevation tiles, without the runway.
    tiles: f64,
    /// What that airplane's altimeter reads on a standard day, less its own height over its wheels.
    altimeter: f64,
}

/// Checks the start of `runway_id`, waiting for the elevation tiles around it: the runway's first
/// metres, and where terrain leaves it a final, the ground under that final's start. Nothing is
/// checked at the six typed-in airports. Returns what it found.
pub fn check(world: &mut World, runway_id: &str, aircraft: &AircraftDefinition) -> Result<Option<String>> {
    let airport = world.airport.clone();
    let runway = airport.runways.iter().find(|r| r.id == runway_id).context("no such runway")?;
    if runway.dress.is_none() {
        return Ok(None);
    }
    let named = || format!("the start on {} {runway_id}", airport.icao);
    let threshold = approach_point(runway, 0.0);
    let surface = resident(world, threshold.lat, threshold.lon, runway.heading).with_context(named)?;
    let parked = flight::runway_start(&airport, runway_id, &surface, aircraft)?;
    let (lat, lon) = (parked.lat, parked.lon);
    let [north, east] = metres_per_radian(lat);
    let along =
        runway.displaced.unwrap_or(0.0) + ((lat - threshold.lat) * north).hypot((lon - threshold.lon) * east);
    let mut bare = SurfaceSnapshot::clone(&surface);
    bare.set_runways(&[])?;
    let heights = Heights {
        contact: contact(&surface, lat, lon)?,
        drawn: drawn(&surface, lat, lon)?,
        runway: runway.elevation + (runway.end_elevation - runway.elevation) * along / runway.length,
        wheels: under_the_wheels(&parked, aircraft),
        tiles: bare.sample(lat, lon).height_msl,
        altimeter: altimeter(&surface, &parked, aircraft)?,
    };
    agree(&heights).with_context(named)?;
    let Heights { contact: touched, drawn: shown, runway: line, wheels, tiles, altimeter } = heights;
    let mut found = format!(
        "start heights agree: contact {touched:.2} m, drawn {shown:.2}, runway {line:.2}, wheels \
         {wheels:.2}, altimeter {altimeter:.2}; the tiles alone {tiles:.1}"
    );
    let miles = flight::final_nm(runway);
    if miles > 0 {
        let out = approach_point(runway, f64::from(miles) * 1852.0);
        let surface = resident(world, out.lat, out.lon, runway.heading).with_context(named)?;
        let start = flight::approach_start(&airport, runway_id, &surface)?;
        let ground = contact(&surface, start.lat, start.lon)?;
        let shown = drawn(&surface, start.lat, start.lon)?;
        let clear = start.altitude_msl - ground;
        under_the_final(ground, shown, clear).with_context(named)?;
        write!(
            found,
            "\n{miles} NM out: contact {ground:.2} m, drawn {shown:.2}, the airplane {clear:.0} m over it"
        )?;
    }
    Ok(Some(found))
}

/// The height of the ground that an airplane started at `parked` stands on, by its own height and pitch:
/// the mean under its wheels by their struts' stiffness, once they've sunk under its weight. Level, it's
/// its lowest wheel's height, since nothing is on its struts yet.
fn under_the_wheels(parked: &InitialCondition, aircraft: &AircraftDefinition) -> f64 {
    let Some(pitch) = parked.flight_path else {
        let reach = aircraft.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
        return parked.altitude_msl - reach;
    };
    let mass = mass_properties(aircraft, parked.fuel.unwrap_or(aircraft.fuel_capacity));
    let (sin, cos) = pitch.sin_cos();
    let (mut stiffness, mut reach) = (0.0, 0.0);
    for g in &aircraft.gear {
        let below = (g.position[2] - mass.cg[2]) * cos - (g.position[0] - mass.cg[0]) * sin;
        stiffness += g.stiffness;
        reach += g.stiffness * (below + g.radius);
    }
    let weight = mass.mass * normal_gravity(parked.lat, parked.altitude_msl);
    parked.altitude_msl + (weight - reach) / stiffness
}

/// What the altimeter of an airplane stood at `parked` reads on a standard day, set to its pressure, less its
/// own height over the ground under its wheels.
fn altimeter(
    surface: &Arc<SurfaceSnapshot>,
    parked: &InitialCondition,
    aircraft: &AircraftDefinition,
) -> Result<f64> {
    let environment = EnvironmentSnapshot {
        terrain: surface.clone(),
        weather: Weather::default(),
        utc: 0.0,
        turbulence_seed: 0,
    };
    let cold = SystemsInitialCondition::ColdAndDark;
    let engine = SimulationEngine::new_with_systems(environment, parked, aircraft.clone(), cold)?;
    let over = parked.altitude_msl - under_the_wheels(parked, aircraft);
    Ok(engine.snapshot()?.sensors.altitude_indicated - over)
}

/// The surface once every elevation tile contact asks for around a place is in it.
fn resident(world: &mut World, lat: f64, lon: f64, heading: f64) -> Result<Arc<SurfaceSnapshot>> {
    let started = Instant::now();
    loop {
        world.update(Some([lat, lon, heading, 0.0]), &[]);
        let surface = world.terrain().snapshot();
        let (resident, asked) = contact_resident(&surface, lat, lon);
        if asked > 0 && resident == asked {
            return Ok(surface);
        }
        ensure!(started.elapsed() < LIMIT, "{resident} of {asked} elevation tiles arrived");
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// The height the wheels would touch at a place.
fn contact(surface: &SurfaceSnapshot, lat: f64, lon: f64) -> Result<f64> {
    let sample = surface.sample(lat, lon);
    ensure!(sample.quality != TerrainQuality::Stale, "no ground there");
    Ok(sample.height_msl)
}

fn under_the_final(contact: f64, drawn: f64, clear: f64) -> Result<()> {
    let off = drawn - contact;
    ensure!(off.abs() <= FINAL_AGREE_M, "the drawn terrain is {off:.2} m off the surface contact has");
    ensure!(clear >= FINAL_CLEAR_M, "the final starts {clear:.0} m over the ground");
    Ok(())
}

fn agree(at: &Heights) -> Result<()> {
    for (what, height) in [("drawn terrain", at.drawn), ("runway", at.runway), ("wheels", at.wheels)] {
        let off = height - at.contact;
        ensure!(off.abs() <= AGREE_M, "the {what} is {off:.2} m off the surface contact has");
    }
    // It counts in lighter gravity higher up: 2.5 m less at 4,000 m.
    let off = at.altimeter - at.contact;
    let agree = AGREE_M + at.contact.abs() / 1000.0;
    ensure!(off.abs() <= agree, "the altimeter reads {off:.2} m off the surface contact has");
    let off = at.tiles - at.runway;
    ensure!(off.abs() <= GROUND_M, "the ground is {off:.1} m off the runway laid on it");
    Ok(())
}

/// The drawn terrain's height over the sea, on the plane between its nearest posts.
fn drawn(surface: &SurfaceSnapshot, lat: f64, lon: f64) -> Result<f64> {
    let key = TileKey::at(lat, lon, DRAWN_ZOOM)?;
    let grid = surface.height_grid(key, POSTS)?;
    let span = f64::from(1_u32 << DRAWN_ZOOM);
    let turn = std::f64::consts::TAU;
    let u = (lon / turn + 0.5) * span - f64::from(key.x);
    let v = (0.5 - lat.tan().asinh() / turn) * span - f64::from(key.y);
    let cells = (POSTS - 1) as f64;
    let split = |x: f64| {
        let post = (x * cells).floor().clamp(0.0, cells - 1.0);
        (post as usize, x * cells - post)
    };
    let ((i, across), (j, down)) = (split(u), split(v));
    let post = |i: usize, j: usize| f64::from(grid[j * POSTS + i]);
    let row = |j: usize| post(i, j) * (1.0 - across) + post(i + 1, j) * across;
    Ok(row(j) * (1.0 - down) + row(j + 1) * down - surface.geoid(lat, lon))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheels_height_is_the_ground_s_under_them() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Arc::new(vfs_world::geoid::Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap());
        let aircraft = vfs_sim::aircraft::trainer_with_systems();
        for airport in vfs_world::airports::airports() {
            let mut surface = SurfaceSnapshot::new(geoid.clone());
            surface.set_airport(&airport).unwrap();
            for runway in &airport.runways {
                let mut parked = flight::runway_start(&airport, &runway.id, &surface, &aircraft).unwrap();
                let ground = contact(&surface, parked.lat, parked.lon).unwrap();
                let off = under_the_wheels(&parked, &aircraft) - ground;
                assert!(off.abs() < 0.005, "{} {}: {off}", airport.icao, runway.id);
                let reads = altimeter(&Arc::new(surface.clone()), &parked, &aircraft).unwrap();
                assert!((reads - ground).abs() < AGREE_M, "{} {}: {reads}", airport.icao, runway.id);
                // Started 8 cm high, it reads 8 cm high.
                parked.altitude_msl += 0.08;
                let high = under_the_wheels(&parked, &aircraft) - ground - off;
                assert!((high - 0.08).abs() < 1e-6, "{high}");
            }
        }
    }

    #[test]
    fn heights_that_disagree_are_refused() {
        let right =
            Heights { contact: 10.0, drawn: 10.2, runway: 9.8, wheels: 10.0, tiles: 14.0, altimeter: 10.1 };
        agree(&right).unwrap();
        for wrong in [
            Heights { drawn: 10.6, ..right },
            Heights { runway: 9.4, ..right },
            Heights { wheels: 11.0, ..right },
            // Keflavík's, if its tiles were read a geoid's height too high.
            Heights { tiles: 75.0, ..right },
            Heights { altimeter: 9.4, ..right },
        ] {
            assert!(agree(&wrong).is_err(), "{wrong:?}");
        }
        under_the_final(10.0, 10.6, 290.0).unwrap();
        assert!(under_the_final(10.0, 11.2, 290.0).is_err());
        assert!(under_the_final(10.0, 10.0, 14.0).is_err());
    }
}
