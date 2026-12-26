//! How an airplane stands after a runway start, at every built-in runway
//! (docs/design/m8-runway-start-attitude.md): today's start in run A, and one that begins as it will
//! stand in run B. Reports, by hand: the game's own start isn't changed here.
use std::sync::Arc;

use vfs_core::geodesy::{from_ecef, ned_basis, normal_gravity};
use vfs_core::math::{DEG, add, dot, rotate, scale, sub};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{
    AircraftDefinition, EnvironmentSnapshot, TerrainQuality, TerrainSampler, TerrainSurface, Weather,
};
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

/// The height over the sea and the pitch at which `a` stands still on its wheels at `lat`, `lon` facing
/// `heading`, with `fuel` kg: where its struts' loads carry its weight and balance about its CG. It's
/// `None` where the ground isn't known, or a strut would be unloaded or past its travel.
fn standing(
    a: &AircraftDefinition,
    ground: &dyn TerrainSampler,
    [lat, lon, heading]: [f64; 3],
    fuel: f64,
) -> Option<[f64; 2]> {
    let here = ground.sample(lat, lon);
    let known = |s: &vfs_core::types::TerrainSample| {
        s.quality != TerrainQuality::Stale && s.height_ellipsoid.is_finite()
    };
    if !known(&here) {
        return None;
    }
    let mass = mass_properties(a, fuel);
    let weight = mass.mass * normal_gravity(lat, here.height_ellipsoid);
    let (n, e) = (heading.cos(), heading.sin());
    let [north, east] = vfs_world::airports::metres_per_radian(lat);
    let reach = a.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
    let (mut height, mut pitch) = (here.height_ellipsoid + reach, 0.0_f64);
    for _ in 0..20 {
        let (s, c) = (pitch.sin(), pitch.cos());
        // The loads' sum and their moment about the CG, and how both change with height and pitch.
        let (mut load, mut moment) = (-weight, 0.0);
        let mut slope = [[0.0; 2]; 2];
        let mut carried = true;
        for g in &a.gear {
            let r = sub(g.position, mass.cg);
            let (ahead, down) = (r[0] * c + r[2] * s, r[2] * c - r[0] * s);
            let to = [lat + (ahead * n - r[1] * e) / north, lon + (ahead * e + r[1] * n) / east];
            let under = ground.sample(to[0], to[1]);
            if !known(&under) {
                return None;
            }
            let depth = under.height_ellipsoid + g.radius + down - height;
            let force = g.stiffness * depth;
            carried &= depth > 0.0 && depth < g.max_travel;
            load += force;
            moment += force * ahead;
            slope[0][0] -= g.stiffness;
            slope[0][1] -= g.stiffness * ahead;
            slope[1][0] -= g.stiffness * ahead;
            slope[1][1] += force * down - g.stiffness * ahead * ahead;
        }
        if load.abs() < 1e-6 && moment.abs() < 1e-6 {
            return carried.then(|| [height - ground.geoid(lat, lon), pitch]);
        }
        let det = slope[0][0] * slope[1][1] - slope[0][1] * slope[1][0];
        height -= (load * slope[1][1] - moment * slope[0][1]) / det;
        pitch -= (moment * slope[0][0] - load * slope[1][0]) / det;
    }
    None
}

/// How a start sets the airplane down.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Begins {
    /// Level, its lowest wheel meant to touch: the app's `parked_at` today.
    Today,
    /// As it will stand.
    Standing,
    /// The first mutation: at that height, but level.
    Level,
    /// The second: at that pitch, the height taken as the datum's and not the CG's.
    Datum,
}

/// A start on `runway`, as the app makes it (`parked_at` and `engine`), flown for 15 s in calm air:
/// what it did, and the furthest its pitch, °, and its height, m, moved in the first 2 s.
fn stands(
    geoid: &Arc<Geoid>,
    (airport, runway): (&Airport, &Runway),
    (name, a): (&str, AircraftDefinition),
    condition: SystemsInitialCondition,
    begins: Begins,
) -> (String, [f64; 2]) {
    let at = approach_point(runway, -LINE_UP);
    let terrain = Arc::new(ground(geoid, airport, [at.lat, at.lon]));
    let here = terrain.sample(at.lat, at.lon);
    let wheels = a.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
    let mut start = InitialCondition {
        lat: at.lat,
        lon: at.lon,
        altitude_msl: here.height_msl + wheels,
        heading: runway.heading,
        ..Default::default()
    };
    if begins != Begins::Today {
        let [height, pitch] =
            standing(&a, &*terrain, [at.lat, at.lon, runway.heading], a.fuel_capacity).expect("it stands");
        let datum = mass_properties(&a, a.fuel_capacity).cg[2];
        start.altitude_msl = if begins == Begins::Datum { height + datum } else { height };
        start.flight_path = (begins != Begins::Level).then_some(pitch);
    }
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
    let moved = early.map(|[low, high]| high.max(-low));
    let said = format!(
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
    );
    (said, moved)
}

/// The geoid as the app loads it.
fn the_geoid() -> Arc<Geoid> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
    Arc::new(Geoid::parse_pgm(&std::fs::read(path).expect("the geoid's file")).expect("the geoid"))
}

const STARTS: [SystemsInitialCondition; 2] =
    [SystemsInitialCondition::ColdAndDark, SystemsInitialCondition::Running];

/// Every built-in runway's four starts, printed. Returns the furthest that the players' airplane and
/// M7's moved.
fn every_runway(begins: Begins) -> [[f64; 2]; 2] {
    let geoid = the_geoid();
    let airports = airports();
    let runways: Vec<_> = airports.iter().flat_map(|a| a.runways.iter().map(move |r| (a, r))).collect();
    let row = |k: usize| {
        [("players'", trainer_with_systems()), ("M7's", trainer_m7_ground_wind())]
            .map(|a| STARTS.map(|c| stands(&geoid, runways[k], (a.0, a.1.clone()), c, begins)))
    };
    let mut worst = [[0.0f64; 2]; 2];
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let row = &row;
                let n = runways.len();
                scope.spawn(move || (t..n).step_by(4).map(row).collect::<Vec<_>>())
            })
            .collect();
        for rows in threads.into_iter().flat_map(|t| t.join().expect("a thread")) {
            for (which, starts) in rows.iter().enumerate() {
                for (line, moved) in starts {
                    println!("{line}");
                    worst[which] = [0, 1].map(|i| worst[which][i].max(moved[i]));
                }
            }
        }
    });
    worst
}

#[test]
#[ignore = "run A of m8-runway-start-attitude.md, 168 starts of 15 s, a report: by hand, in release"]
fn how_today_s_runway_starts_stand() {
    every_runway(Begins::Today);
}

/// S1's limits on the pitch, °, and the height, m, and S2's.
const LIMITS: [[f64; 2]; 2] = [[0.2, 0.002], [0.4, 0.005]];

#[test]
#[ignore = "run B of m8-runway-start-attitude.md, gates S1, S2, S6 and S7 and two mutations: by hand, in release"]
fn a_start_that_begins_as_it_stands() {
    let passes = |moved: [f64; 2], [pitch, height]: [f64; 2]| {
        if moved[0] <= pitch && moved[1] <= height { "passes" } else { "FAILS" }
    };
    let worst = every_runway(Begins::Standing);
    for (gate, (moved, limits)) in ["S1", "S2"].iter().zip(worst.into_iter().zip(LIMITS)) {
        println!(
            "{gate}: {:.3}° and {:.2} mm at most: {}",
            moved[0],
            1000.0 * moved[1],
            passes(moved, limits)
        );
    }

    let geoid = the_geoid();
    let kbos = &airports()[0];
    let on_04l = (kbos, kbos.runways.iter().find(|r| r.id == "04L").expect("04L"));
    let mut longer = trainer_with_systems();
    longer.gear[0].position[2] += 0.27;
    for (what, a, begins) in [
        ("S7, the longer nose leg", longer, Begins::Standing),
        ("mutation 1, level", trainer_with_systems(), Begins::Level),
        ("mutation 2, the datum's height", trainer_with_systems(), Begins::Datum),
    ] {
        for condition in STARTS {
            let (line, moved) = stands(&geoid, on_04l, (what, a.clone()), condition, begins);
            println!("{line}");
            println!(
                "{what}, {condition:?}: {:.3}° and {:.2} mm: {}",
                moved[0],
                1000.0 * moved[1],
                passes(moved, LIMITS[0])
            );
        }
    }

    // S6: the formula by itself, a thousand times at every runway.
    let a = trainer_with_systems();
    let (mut total, mut most, mut runs) = (0.0f64, 0.0f64, 0u32);
    for airport in airports() {
        for runway in &airport.runways {
            let at = approach_point(runway, -LINE_UP);
            let surface = ground(&geoid, &airport, [at.lat, at.lon]);
            for _ in 0..1000 {
                let began = std::time::Instant::now();
                let stood = standing(&a, &surface, [at.lat, at.lon, runway.heading], a.fuel_capacity);
                let took = began.elapsed().as_secs_f64();
                assert!(std::hint::black_box(stood).is_some());
                (total, most, runs) = (total + took, most.max(took), runs + 1);
            }
        }
    }
    let mean = 1000.0 * total / f64::from(runs);
    let verdict = if mean < 1.0 && most < 0.005 { "passes" } else { "FAILS" };
    println!("S6: {mean:.4} ms on average and {:.3} ms at most, {runs} times: {verdict}", 1000.0 * most);
}
