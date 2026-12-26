//! How an airplane stands after today's runway start, at every built-in runway
//! (docs/design/m8-runway-start-attitude.md, run A). A report, by hand: it changes nothing.
use std::sync::Arc;

use vfs_core::geodesy::{from_ecef, ned_basis};
use vfs_core::math::{DEG, add, dot, rotate, scale, sub};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{AircraftDefinition, EnvironmentSnapshot, TerrainSampler, TerrainSurface, Weather};
use vfs_sim::aerodynamics::mass_properties;
use vfs_sim::aircraft::{trainer_m7_ground_wind, trainer_with_systems};
use vfs_sim::engine::SimulationEngine;
use vfs_sim::trim::{InitialCondition, create_state, create_state_with_systems};
use vfs_world::SurfaceSnapshot;
use vfs_world::airports::{Airport, Runway, airports, approach_point};
use vfs_world::geoid::Geoid;
use vfs_world::tiles::{CONTACT_ZOOM, TILE_SIZE, TerrainTile, TileKey};

/// How far past the threshold the app parks, m (vfs-app's `LINE_UP`).
const LINE_UP: f64 = 60.0;
const TICKS_A_SECOND: usize = 120;

/// The app's ground at `airport`, with the elevation tiles around `at` at the airport's height.
fn ground(geoid: &Arc<Geoid>, airport: &Airport, [lat, lon]: [f64; 2]) -> SurfaceSnapshot {
    let mut surface = SurfaceSnapshot::new(geoid.clone());
    let centre = TileKey::at(lat, lon, CONTACT_ZOOM).expect("a tile");
    for (dx, dy) in (-2..=2).flat_map(|dx| (-2..=2).map(move |dy| (dx, dy))) {
        let (x, y) = (centre.x.wrapping_add_signed(dx), centre.y.wrapping_add_signed(dy));
        let key = TileKey::new(CONTACT_ZOOM, x, y).expect("a tile");
        let heights = vec![airport.elevation as f32; TILE_SIZE * TILE_SIZE];
        let tile = TerrainTile::from_heights(key, heights).expect("heights");
        surface.insert_tile(Arc::new(tile)).expect("it goes in");
    }
    surface.set_airport(airport).expect("the airport");
    surface
}

/// The airplane's pitch over the level, °, and its CG's height over the ground under it, m.
fn stance(e: &SimulationEngine) -> [f64; 2] {
    let g = from_ecef(e.state.position);
    let [_, _, down] = ned_basis(g.lat, g.lon);
    let nose = rotate(e.state.attitude, [1.0, 0.0, 0.0]);
    let under = e.environment.terrain.sample(g.lat, g.lon).height_ellipsoid;
    [(-dot(nose, down)).asin() / DEG, g.altitude - under]
}

/// Today's start on `runway`, as the app makes it (`parked_at` and `engine`), flown for 15 s in calm air.
fn stands(
    geoid: &Arc<Geoid>,
    (airport, runway): (&Airport, &Runway),
    (name, a): (&str, AircraftDefinition),
    condition: SystemsInitialCondition,
) -> String {
    let at = approach_point(runway, -LINE_UP);
    let terrain = Arc::new(ground(geoid, airport, [at.lat, at.lon]));
    let here = terrain.sample(at.lat, at.lon);
    let wheels = a.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
    let start = InitialCondition {
        lat: at.lat,
        lon: at.lon,
        altitude_msl: here.height_msl + wheels,
        heading: runway.heading,
        ..Default::default()
    };
    let env = EnvironmentSnapshot {
        terrain,
        weather: Weather::default(),
        utc: 1_793_545_200_000.0,
        turbulence_seed: 172,
    };
    let (state, controls) = if condition == SystemsInitialCondition::Running {
        let mut state = create_state(&a, &env, &start, 0.0).expect("a start");
        state.rpm = 650.0;
        let mut controls = vfs_core::types::neutral_controls();
        vfs_sim::systems::initialize(&mut state, &mut controls, &a, &env, condition).expect("its systems");
        controls.systems.as_mut().expect("systems").parking_brake = true;
        (state, controls)
    } else {
        create_state_with_systems(&a, &env, &start, 0.0, condition).expect("a start")
    };
    let mut e = SimulationEngine::from_state(env, state, controls, a.clone()).expect("an engine");
    e.paused = false;
    let first = stance(&e);
    let (mut early, mut late, mut mean) =
        ([[0.0f64; 2]; 2], [[f64::INFINITY, f64::NEG_INFINITY]; 2], [0.0; 2]);
    for tick in 0..15 * TICKS_A_SECOND {
        assert!(!e.step().expect("a step").paused, "{} {}: {:?}", airport.icao, runway.id, e.pause_reason);
        let now = stance(&e);
        for i in 0..2 {
            if tick < 2 * TICKS_A_SECOND {
                let moved = now[i] - first[i];
                early[i] = [early[i][0].min(moved), early[i][1].max(moved)];
            } else if tick >= 10 * TICKS_A_SECOND {
                late[i] = [late[i][0].min(now[i]), late[i][1].max(now[i])];
                mean[i] += now[i] / (5 * TICKS_A_SECOND) as f64;
            }
        }
    }
    // The ground under each wheel, over the ground under the CG.
    let s = &e.state;
    let g = from_ecef(s.position);
    let under = e.environment.terrain.sample(g.lat, g.lon).height_ellipsoid;
    let cg = mass_properties(&a, s.fuel).cg;
    let grounds = [0, 1, 2].map(|i| {
        let wheel = from_ecef(add(s.position, rotate(s.attitude, sub(a.gear[i].position, cg))));
        let sample = e.environment.terrain.sample(wheel.lat, wheel.lon);
        assert_eq!(sample.surface, TerrainSurface::Asphalt, "{} {}", airport.icao, runway.id);
        sample.height_ellipsoid - under
    });
    let half = |r: [f64; 2]| scale([r[1] - r[0], 0.0, 0.0], 0.5)[0];
    format!(
        "{} {}, {name}, {condition:?}: fuel {:.3} kg, lat {:.4}°; ground nose {:+.5} left {:+.5} right {:+.5} m; first 2 s: \
         pitch {:+.3} to {:+.3}°, height {:+.4} to {:+.4} m; 10 to 15 s: pitch {:+.4} ± {:.4}°, height {:.5} ± {:.5} m",
        airport.icao,
        runway.id,
        s.fuel,
        g.lat / DEG,
        grounds[0],
        grounds[1],
        grounds[2],
        early[0][0],
        early[0][1],
        early[1][0],
        early[1][1],
        mean[0],
        half(late[0]),
        mean[1],
        half(late[1]),
    )
}

#[test]
#[ignore = "run A of m8-runway-start-attitude.md, 168 starts of 15 s, a report: by hand, in release"]
fn how_today_s_runway_starts_stand() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
    let geoid =
        Arc::new(Geoid::parse_pgm(&std::fs::read(path).expect("the geoid's file")).expect("the geoid"));
    let airports = airports();
    let runways: Vec<_> = airports.iter().flat_map(|a| a.runways.iter().map(move |r| (a, r))).collect();
    let row = |k: usize| {
        let conditions = [SystemsInitialCondition::ColdAndDark, SystemsInitialCondition::Running];
        [("players'", trainer_with_systems()), ("M7's", trainer_m7_ground_wind())]
            .into_iter()
            .flat_map(|a| conditions.map(|c| stands(&geoid, runways[k], (a.0, a.1.clone()), c)))
            .collect::<Vec<_>>()
    };
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let row = &row;
                let n = runways.len();
                scope.spawn(move || (t..n).step_by(4).map(row).collect::<Vec<_>>())
            })
            .collect();
        for rows in threads.into_iter().map(|t| t.join().expect("a thread")) {
            rows.iter().flatten().for_each(|line| println!("{line}"));
        }
    });
}
