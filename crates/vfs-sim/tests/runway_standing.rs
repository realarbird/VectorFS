//! How an airplane stands after a runway start, at every built-in runway
//! (docs/design/m8-runway-start-attitude.md): the start as it was in run A, and one that begins as it
//! will stand. Gates S1, S2, S6, S7 and S9 to S11 and the planted bugs, by hand.
use std::sync::Arc;

use vfs_core::geodesy::{from_ecef, ned_basis};
use vfs_core::math::{DEG, add, dot, rotate, scale, sub};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{
    AircraftDefinition, EnvironmentSnapshot, TerrainSample, TerrainSampler, TerrainSurface, Weather,
};
use vfs_sim::aerodynamics::mass_properties;
use vfs_sim::aircraft::{trainer_m7_ground_wind, trainer_with_systems};
use vfs_sim::engine::SimulationEngine;
use vfs_sim::trim::{InitialCondition, create_state, create_state_with_systems, standing};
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

/// The ground as [`standing`] would find it if it read it otherwise: the first answer kept for each
/// wheel, or the CG's for them all.
#[derive(Debug)]
struct Otherwise<'a> {
    ground: &'a SurfaceSnapshot,
    first: std::sync::Mutex<Vec<TerrainSample>>,
    of_the_cg: bool,
}
impl TerrainSampler for Otherwise<'_> {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        // The CG's ground is read first, and then the three wheels' in turn.
        let mut first = self.first.lock().expect("the answers");
        first.push(self.ground.sample(lat, lon));
        let asked = first.len() - 1;
        let kept = if self.of_the_cg || asked == 0 { 0 } else { 1 + (asked - 1) % 3 };
        first[kept].clone()
    }
    fn geoid(&self, lat: f64, lon: f64) -> f64 {
        self.ground.geoid(lat, lon)
    }
    fn ready(&self, lat: f64, lon: f64) -> bool {
        self.ground.ready(lat, lon)
    }
}

/// `level` as `a` stands on `ground` read otherwise.
fn standing_otherwise(
    a: &AircraftDefinition,
    ground: &SurfaceSnapshot,
    level: &InitialCondition,
    of_the_cg: bool,
) -> InitialCondition {
    standing(a, &Otherwise { ground, first: Default::default(), of_the_cg }, level).expect("it stands")
}

/// How a start sets the airplane down.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Begins {
    /// Level, its lowest wheel meant to touch: the app's `parked_at` as it was.
    Today,
    /// As it will stand.
    Standing,
    /// A planted bug: at that height, but level.
    Level,
    /// Another: at that pitch, the height taken as the datum's and not the CG's.
    Datum,
    /// Another: the pitch's sign turned round.
    NoseUp,
    /// Another: the CG's ground taken for every wheel's, so the slope is left out.
    Flat,
}

/// A start on `runway`, as the app makes it (`parked_at` and `engine`), flown for 15 s in calm air:
/// what it did, and the furthest its pitch, °, and its height, m, moved in the first 2 s.
fn stands(
    geoid: &Arc<Geoid>,
    (airport, runway): (&Airport, &Runway),
    (name, a): (&str, AircraftDefinition),
    (condition, fuel): (SystemsInitialCondition, f64),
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
        fuel: Some(fuel),
        ..Default::default()
    };
    if begins != Begins::Today {
        start = standing(&a, &*terrain, &start).expect("it stands");
    }
    match begins {
        Begins::Today | Begins::Standing => {}
        Begins::Level => start.flight_path = None,
        Begins::Datum => start.altitude_msl += mass_properties(&a, fuel).cg[2],
        Begins::NoseUp => start.flight_path = start.flight_path.map(|pitch| -pitch),
        Begins::Flat => start = standing_otherwise(&a, &terrain, &start, true),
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
        // The built-in runways are asphalt. The database's can be grass or gravel, but never water.
        let right = if runway.dress.is_none() {
            sample.surface == TerrainSurface::Asphalt
        } else {
            sample.surface != TerrainSurface::Water
        };
        assert!(right, "{} {}: {:?}", airport.icao, runway.id, sample.surface);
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
        [("players'", trainer_with_systems()), ("M7's", trainer_m7_ground_wind())].map(|a| {
            STARTS.map(|c| stands(&geoid, runways[k], (a.0, a.1.clone()), (c, a.1.fuel_capacity), begins))
        })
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
#[ignore = "gates S1, S2, S6, S7 and S9 to S11 of m8-runway-start-attitude.md, and the planted bugs: by hand, in release"]
fn a_start_begins_as_it_stands() {
    let mut wrong = Vec::new();
    let mut judge = |what: String, moved: [f64; 2], limits: [f64; 2], should: bool| {
        let within = moved[0] <= limits[0] && moved[1] <= limits[1];
        let verdict = if within { "within" } else { "past" };
        println!("{what}: {:.3}° and {:.2} mm, {verdict} the limits", moved[0], 1000.0 * moved[1]);
        if within != should {
            wrong.push(what);
        }
    };
    let worst = every_runway(Begins::Standing);
    for (gate, (moved, limits)) in ["S1", "S2"].iter().zip(worst.into_iter().zip(LIMITS)) {
        judge((*gate).to_owned(), moved, limits, true);
    }

    let geoid = the_geoid();
    let airports = airports();
    let end = |icao: &str, id: &str| {
        let airport = airports.iter().find(|a| a.icao == icao).expect("the airport");
        (airport, airport.runways.iter().find(|r| r.id == id).expect("the runway"))
    };
    let (level, sloping) = (end("KBOS", "04L"), end("KJAC", "01"));
    let trainer = trainer_with_systems;
    let full = trainer().fuel_capacity;
    let mut longer = trainer();
    longer.gear[0].position[2] += 0.27;
    let rows = [
        ("S7, a longer nose leg", level, longer, full, Begins::Standing),
        ("S11, 5 kg", level, trainer(), 5.0, Begins::Standing),
        ("S11, 72 kg", level, trainer(), 72.0, Begins::Standing),
        ("S11, 5 kg on a slope", sloping, trainer(), 5.0, Begins::Standing),
        ("S11, 72 kg on a slope", sloping, trainer(), 72.0, Begins::Standing),
        ("planted, the pitch left out", level, trainer(), full, Begins::Level),
        ("planted, the CG's height left out", level, trainer(), full, Begins::Datum),
        ("planted, the pitch's sign", level, trainer(), full, Begins::NoseUp),
        ("planted, the slope left out", sloping, trainer(), full, Begins::Flat),
    ];
    for (what, runway, a, fuel, begins) in rows {
        for condition in STARTS {
            let (line, moved) = stands(&geoid, runway, (what, a.clone()), (condition, fuel), begins);
            println!("{line}");
            judge(format!("{what}, {condition:?}"), moved, LIMITS[0], begins == Begins::Standing);
        }
    }

    // At every runway: S9, asked twice; S10, the ground read once under each wheel; and S6, its time,
    // over a thousand calls.
    let a = trainer();
    let (mut total, mut most, mut runs, mut apart) = (0.0f64, 0.0f64, 0u32, [0.0f64; 2]);
    for airport in &airports {
        for runway in &airport.runways {
            let at = approach_point(runway, -LINE_UP);
            let surface = ground(&geoid, airport, [at.lat, at.lon]);
            let level =
                InitialCondition { lat: at.lat, lon: at.lon, heading: runway.heading, ..Default::default() };
            let stood = standing(&a, &surface, &level).expect("it stands");
            let once = standing_otherwise(&a, &surface, &level, false);
            let pitch = |p: &InitialCondition| p.flight_path.expect("a pitch");
            apart = [
                apart[0].max((pitch(&stood) - pitch(&once)).abs() / DEG),
                apart[1].max((stood.altitude_msl - once.altitude_msl).abs()),
            ];
            for _ in 0..1000 {
                let began = std::time::Instant::now();
                let again = standing(&a, &surface, &level);
                let took = began.elapsed().as_secs_f64();
                assert_eq!(format!("{again:?}"), format!("{:?}", Some(stood)), "S9, {}", runway.id);
                (total, most, runs) = (total + took, most.max(took), runs + 1);
            }
        }
    }
    println!("S9: the same to the bit, {runs} times");
    judge("S10".to_owned(), apart, [0.05, 0.001], true);
    let mean = 1000.0 * total / f64::from(runs);
    println!("S6: {mean:.4} ms on average and {:.3} ms at most, against 1 and 5", 1000.0 * most);
    assert!(mean < 1.0 && most < 0.005, "S6");
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// How far apart along the airplane the ground lies under its nose wheel and its mains, as a slope, °.
fn slope_along(surface: &SurfaceSnapshot, runway: &Runway) -> f64 {
    let at = approach_point(runway, -LINE_UP);
    let [north, east] = vfs_world::airports::metres_per_radian(at.lat);
    let under = |ahead: f64, right: f64| {
        let (sin, cos) = runway.heading.sin_cos();
        let to = [(ahead * cos - right * sin) / north, (ahead * sin + right * cos) / east];
        surface.sample(at.lat + to[0], at.lon + to[1]).height_ellipsoid
    };
    let mains = 0.5 * (under(-0.25, -1.22) + under(-0.25, 1.22));
    (under(1.4, 0.0) - mains).atan2(1.65) / DEG
}

#[test]
#[ignore = "the steepest runway starts of the database, a report asked for by the lead: by hand, in release"]
fn the_steepest_runway_starts() {
    let geoid = the_geoid();
    let a = trainer_with_systems();
    let mut ends = Vec::new();
    for airport in vfs_world::catalogue::catalogue().entries().filter_map(|e| e.airport()) {
        let mut surface = SurfaceSnapshot::new(geoid.clone());
        surface.set_airport(&airport).expect("the airport");
        for (k, runway) in airport.runways.iter().enumerate() {
            let at = approach_point(runway, -LINE_UP);
            let level =
                InitialCondition { lat: at.lat, lon: at.lon, heading: runway.heading, ..Default::default() };
            let stands = standing(&a, &surface, &level).is_some();
            ends.push((slope_along(&surface, runway), stands, airport.clone(), k));
        }
    }
    ends.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    println!("{} runway starts", ends.len());
    for limit in [0.5, 1.0, 2.0, 5.0] {
        println!("steeper than {limit}°: {}", ends.iter().filter(|e| e.0.abs() > limit).count());
    }
    for (slope, _, airport, k) in ends.iter().filter(|e| e.1).take(5) {
        for condition in STARTS {
            let on = (airport, &airport.runways[*k]);
            let row = ("the players'", a.clone());
            let (line, moved) = stands(&geoid, on, row, (condition, a.fuel_capacity), Begins::Standing);
            println!("{line}");
            println!(
                "{} {}, along {slope:+.3}°, {condition:?}: {:.3}° and {:.2} mm in the first 2 s",
                airport.icao,
                airport.runways[*k].id,
                moved[0],
                1000.0 * moved[1]
            );
        }
    }
}
