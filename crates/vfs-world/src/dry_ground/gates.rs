//! The gates of docs/design/m8-below-sea-level.md that need the real ground, by their numbers there. The first
//! run fetches it into `.cache/below-gates` at the workspace's root, and later ones read it there:
//!
//! `cargo test --release -p vfs-world --lib -- dry_ground::gates --ignored --nocapture --test-threads 1`
//!
//! Gate 10 also reads the map's tiles, which docs/design/m8-runs/below-sea-level/fetch.py puts there.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::f64::consts::PI;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use vfs_core::types::{
    Controls, EnvironmentSnapshot, TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface,
    standard_weather,
};
use vfs_sim::engine::{ReplayProgress, SimulationEngine};
use vfs_sim::recording::Recording;
use vfs_sim::trim::{InitialCondition, create_state};

use super::*;
use crate::airports::{Airport, Runway, airports, approach_point, find_airport, metres_per_radian};
use crate::catalogue::catalogue;
use crate::geoid::Geoid;
use crate::landcover::{LandCoverTile, WorldCover, build_tile};
use crate::stream::{ElevationStream, tile_path};
use crate::surface::SurfaceSnapshot;
use crate::tiles::{TerrainTile, inverse_mercator_v};
use crate::vector::{Geometry, VectorTile, decode_tile};

/// How far round a runway the map reaches, metres.
const REACH: f64 = 3_000.0;
/// The typed-in airports whose ground stays as it was.
const LEFT_OUT: [&str; 5] = ["KBOS", "KJFK", "KLAX", "EGLL", "KJAC"];

fn cache() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.cache/below-gates"))
}

fn geoid() -> Arc<Geoid> {
    static GEOID: OnceLock<Arc<Geoid>> = OnceLock::new();
    let read = || Geoid::parse_pgm(include_bytes!("../../../../public/assets/geoid-egm96-15.pgm")).unwrap();
    GEOID.get_or_init(|| Arc::new(read())).clone()
}

/// Gate 10's 40 airports, which gate 1 looks at too.
fn listed() -> Vec<Airport> {
    let list = include_str!("../../../../docs/design/m8-runs/below-sea-level/airports.txt");
    let codes = list.lines().filter(|l| !l.starts_with('#')).map(|l| l.split(' ').next().unwrap());
    let airports: Vec<_> = codes.map(|code| find_airport(code).unwrap()).collect();
    assert_eq!(airports.len(), 40);
    airports
}

/// A plane of metres round an airport, north and east.
struct Plane {
    at: [f64; 2],
    scale: [f64; 2],
    runways: Vec<[[f64; 2]; 2]>,
}

impl Plane {
    fn of(a: &Airport) -> Self {
        let first = &a.runways[0];
        let mut plane =
            Self { at: [first.lat, first.lon], scale: metres_per_radian(first.lat), runways: Vec::new() };
        plane.runways = a
            .runways
            .iter()
            .map(|r| [plane.metres(r.lat, r.lon), plane.metres(r.end_lat, r.end_lon)])
            .collect();
        plane
    }
    fn metres(&self, lat: f64, lon: f64) -> [f64; 2] {
        let lon = (lon - self.at[1] + PI).rem_euclid(2.0 * PI) - PI;
        [(lat - self.at[0]) * self.scale[0], lon * self.scale[1]]
    }
    fn place(&self, [north, east]: [f64; 2]) -> [f64; 2] {
        let lon = self.at[1] + east / self.scale[1];
        [self.at[0] + north / self.scale[0], (lon + PI).rem_euclid(2.0 * PI) - PI]
    }
    fn off(&self, p: [f64; 2]) -> f64 {
        let one = |[a, b]: &[[f64; 2]; 2]| {
            let (d, e) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let t = ((d[0] * e[0] + d[1] * e[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
            (e[0] - t * d[0]).hypot(e[1] - t * d[1])
        };
        self.runways.iter().map(one).fold(f64::INFINITY, f64::min)
    }
    /// The corners of the box that reaches `reach` round the runways.
    fn bounds(&self, reach: f64) -> [[f64; 2]; 2] {
        let ends = || self.runways.iter().flatten();
        [0, 1].map(|axis| {
            let least = ends().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
            let most = ends().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max);
            [least - reach, most + reach]
        })
    }
    /// The places within `reach` of the runways, on a grid of `step` metres.
    fn grid(&self, reach: f64, step: f64) -> Vec<[f64; 2]> {
        let [north, east] = self.bounds(reach);
        let along =
            |[from, to]: [f64; 2]| (0..=((to - from) / step) as usize).map(move |i| from + i as f64 * step);
        along(north)
            .flat_map(|n| along(east).map(move |e| [n, e]))
            .filter(|p| self.off(*p) <= reach)
            .map(|p| self.place(p))
            .collect()
    }
    /// The contact tiles over that box, and the ones round them.
    fn tiles(&self, reach: f64) -> BTreeSet<TileKey> {
        let [[south, north], [west, east]] = self.bounds(reach);
        let key = |p| {
            let [lat, lon] = self.place(p);
            TileKey::at(lat, lon, CONTACT_ZOOM).unwrap()
        };
        let (first, last, n) = (key([north, west]), key([south, east]), 1 << CONTACT_ZOOM);
        let columns = (0..=(last.x + n - first.x) % n).map(|i| (first.x + i) % n);
        let inside = columns.flat_map(|x| (first.y..=last.y).map(move |y| TileKey { z: CONTACT_ZOOM, x, y }));
        inside.flat_map(|key| key.neighbours().chain([key])).collect()
    }
}

/// The app's ground over `keys`, with nothing installed on it.
fn ground(keys: impl IntoIterator<Item = TileKey>) -> SurfaceSnapshot {
    let mut stream = ElevationStream::new(SurfaceSnapshot::new(geoid()), Some(cache()), None);
    let mut keys: BTreeSet<TileKey> = keys.into_iter().collect();
    let began = Instant::now();
    while stream.want(keys.iter().map(|key| (*key, 1.0))) > 0 || stream.failing().0 > 0 {
        stream.pump();
        let (failing, why) = stream.failing();
        if why.is_some_and(|why| why.contains("no ground in the tile")) && began.elapsed().as_secs() > 60 {
            let have = stream.terrain().snapshot();
            keys.retain(|key| have.tiles().contains_key(key));
        }
        assert!(began.elapsed() < Duration::from_secs(900), "{failing} tiles don't come: {why:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
    (*stream.terrain().snapshot()).clone()
}

/// Every bit of a sample.
fn bits(s: &TerrainSample) -> ([u64; 6], TerrainSurface, TerrainQuality, &str, &str) {
    let numbers = [s.height_ellipsoid, s.height_msl, s.normal[0], s.normal[1], s.normal[2], s.friction];
    (numbers.map(f64::to_bits), s.surface, s.quality, &s.tile_key, &s.patch_hash)
}

/// Whether two samples are the same but for water that's now grass.
fn dried(before: &TerrainSample, now: &TerrainSample) -> bool {
    let wet = TerrainSample { surface: TerrainSurface::Water, friction: 0.08, ..now.clone() };
    now.surface == TerrainSurface::Grass && now.friction == 0.42 && bits(&wet) == bits(before)
}

/// Gate 1: over 0 m every sample is the same bits with the map and without, on a 20 m grid. Under it all that
/// changes is water to grass.
#[test]
#[ignore = "fetches some 3,000 tiles the first time"]
fn gate_1_over_0_m_nothing_changes() {
    let (mut over, mut under, mut grass) = (0, 0, 0);
    for a in listed() {
        let plane = Plane::of(&a);
        let mut now = ground(plane.tiles(REACH));
        now.set_airport(&a).unwrap();
        let before = now.without_dry_ground();
        let counts = [over, under, grass];
        for [lat, lon] in plane.grid(REACH, 20.0) {
            let (was, is) = (before.sample(lat, lon), now.sample(lat, lon));
            let high = is.height_msl > 0.0;
            *(if high { &mut over } else { &mut under }) += 1;
            if bits(&was) != bits(&is) {
                assert!(!high, "{} at {lat} {lon}, {} m", a.icao, is.height_msl);
                assert!(dried(&was, &is), "{} at {lat} {lon}: {was:?} and {is:?}", a.icao);
                grass += 1;
            }
        }
        let [o, u, g] = counts;
        println!("{}: {} over 0 m, {} not, {} of them grass now", a.icao, over - o, under - u, grass - g);
    }
    println!("in all {over} over 0 m, {under} not, {grass} of them grass now");
    assert!(over > 1_000_000 && grass > 10_000);
}

/// Gate 2: five of the typed-in airports are the same to the bit, samples and identities. At Haneda all that
/// changes is water to grass.
#[test]
#[ignore = "fetches some 600 tiles the first time"]
fn gate_2_the_typed_in_airports() {
    for a in airports() {
        let plane = Plane::of(&a);
        let mut now = ground(plane.tiles(REACH));
        now.set_airport(&a).unwrap();
        let before = now.without_dry_ground();
        let (mut samples, mut changed, mut renamed) = (0, 0, 0);
        for [lat, lon] in plane.grid(REACH, 20.0) {
            let (was, is) = (before.sample(lat, lon), now.sample(lat, lon));
            samples += 1;
            if bits(&was) != bits(&is) {
                assert!(dried(&was, &is), "{} at {lat} {lon}: {was:?} and {is:?}", a.icao);
                changed += 1;
            }
            renamed += usize::from(before.replay_identity(lat, lon) != now.replay_identity(lat, lon));
        }
        println!("{}: {samples} samples, {changed} grass now, {renamed} identities new", a.icao);
        if LEFT_OUT.contains(&a.icao.as_str()) {
            assert_eq!((changed, renamed), (0, 0), "{}", a.icao);
        } else {
            assert!(a.icao == "RJTT" && changed > 100, "{}", a.icao);
        }
    }
}

/// Gate 3: every cell of every tile in the file says what the land cover says at the cell's middle, found there
/// by its latitude and longitude as the wheels find it.
#[test]
#[ignore = "fetches the land cover round 2,600 airports the first time"]
fn gate_3_it_s_the_cover_cell_for_cell() {
    let mut cover = Cover::default();
    let (n, mut cells, mut dry, mut spared) = (f64::from(1_u32 << CONTACT_ZOOM), 0_usize, 0_usize, 0_usize);
    let mut keys: Vec<_> = dry_ground().keys().collect();
    keys.sort_unstable_by_key(|key| (key.x / 2, key.y / 2));
    for key in keys {
        let tile = dry_ground().tile(key).unwrap().unwrap();
        // The middles of its cells and of those round it, and the cover there.
        let middle = |tile: u32, cell: i64| f64::from(tile) + (cell as f64 + 0.5) / CELLS as f64;
        let round = || -1..=CELLS as i64;
        let lats: Vec<_> = round().map(|row| inverse_mercator_v(middle(key.y, row) / n)).collect();
        let lons: Vec<_> = round().map(|column| (middle(key.x, column) / n * 2.0 - 1.0) * PI).collect();
        let says = cover.dry(&lats, &lons);
        for (column, row) in (0..CELLS).flat_map(|row| (0..CELLS).map(move |column| (column, row))) {
            let (found, [x, y]) = cell_at(lats[row + 1], lons[column + 1]);
            assert_eq!(found, key);
            let is = tile.dry(x, y);
            let clear = (row..row + 3).all(|row| (column..column + 3).all(|column| says[row][column]));
            assert_eq!(is, clear, "{} {column} {row}", key.name());
            cells += 1;
            dry += usize::from(is);
            spared += usize::from(says[row + 1][column + 1] && !is);
        }
    }
    println!("{} tiles, {cells} cells, {dry} dry, {spared} more but for the margin", dry_ground().len());
    assert_eq!(cells, dry_ground().len() * CELLS * CELLS);
}

/// The cover by latitude and longitude, with the tiles last asked for.
#[derive(Default)]
struct Cover {
    tiles: BTreeMap<TileKey, LandCoverTile>,
}

impl Cover {
    /// Whether it's dry at each of those places, a row for each latitude.
    fn dry(&mut self, lats: &[f64], lons: &[f64]) -> Vec<Vec<bool>> {
        let across = f64::from(1_u32 << CLASS_ZOOM) * CLASS_SIZE as f64;
        let ys: Vec<_> = lats.iter().map(|lat| (mercator_v(*lat) * across) as usize).collect();
        let xs: Vec<_> =
            lons.iter().map(|lon| (mercator_u(*lon).rem_euclid(1.0) * across) as usize).collect();
        if self.tiles.len() > 400 {
            self.tiles.clear();
        }
        let mut at = |x: usize, y: usize| {
            let [column, row] = [x, y].map(|v| (v / CLASS_SIZE) as u32);
            let key = TileKey { z: CLASS_ZOOM, x: column, y: row };
            let tile = self.tiles.entry(key).or_insert_with(|| {
                let source = WorldCover::new(Some(cache()));
                build_tile(key, &source).unwrap()
            });
            !matches!(tile.at(x % CLASS_SIZE, y % CLASS_SIZE), class::WATER | class::NO_DATA)
        };
        ys.iter().map(|y| xs.iter().map(|x| at(*x, *y)).collect()).collect()
    }
}

/// Reported, not judged: beside the middles of the runways on the map, on either side, the places that only the
/// margin keeps water, by airport, and how high the ground is there.
#[test]
#[ignore = "a report, and fetches some tiles the first time"]
fn what_the_margin_keeps_beside_runways() {
    let mut cover = Cover::default();
    for off in [30.0, 60.0, 100.0, 200.0] {
        let (mut on_the_map, mut dry, mut kept) = (0, 0, vec![]);
        for a in catalogue().entries().filter_map(|e| e.airport()).chain(airports()) {
            for (r, right) in a.runways.iter().flat_map(|r| [(r, off), (r, -off)]) {
                let [lat, lon] = beside_middle(r, right);
                let (key, [x, y]) = cell_at(lat, lon);
                let Some(tile) = dry_ground().tile(key) else { continue };
                on_the_map += 1;
                let (is, by_the_cover) = (tile.unwrap().dry(x, y), cover.dry(&[lat], &[lon])[0][0]);
                dry += usize::from(by_the_cover);
                if by_the_cover && !is {
                    kept.push((a.icao.clone(), r.id.clone(), right, key, [lat, lon]));
                }
            }
        }
        println!(
            "{off} m: {on_the_map} places on the map, {dry} dry by the cover, {} kept water",
            kept.len()
        );
        let surface = ground(kept.iter().map(|k| k.3).collect::<BTreeSet<_>>());
        for (airport, runway, right, _, [lat, lon]) in kept {
            println!("  {airport} {runway} {right:+} m: {:.1} m high", surface.sample(lat, lon).height_msl);
        }
    }
}

/// The place `right` metres to the right of the middle of a runway.
fn beside_middle(r: &Runway, right: f64) -> [f64; 2] {
    let [north, east] = metres_per_radian(r.lat);
    let (lat, lon) = ((r.lat + r.end_lat) / 2.0, (r.lon + r.end_lon) / 2.0);
    [lat - right * r.heading.sin() / north, lon + right * r.heading.cos() / east]
}

/// Gate 4's three places on the Ringvaart, degrees, picked from the map (m8-below-sea-level.md).
const RINGVAART: [[f64; 2]; 3] = [[52.385_26, 4.723_76], [52.264_07, 4.727_21], [52.326_67, 4.817_53]];

/// Gate 4: at Amsterdam the grass beside every runway is grass, and the Ringvaart still water.
#[test]
#[ignore = "fetches some 200 tiles the first time"]
fn gate_4_amsterdam() {
    let a = find_airport("EHAM").unwrap();
    let mut now = ground(Plane::of(&a).tiles(REACH));
    now.set_airport(&a).unwrap();
    let before = now.without_dry_ground();
    assert_eq!(a.runways.len(), 12);
    let mut wet = 0;
    for r in &a.runways {
        let [lat, lon] = beside_middle(r, 200.0);
        let (was, is) = (before.sample(lat, lon), now.sample(lat, lon));
        println!("{}: {:.1} m, {:?}, was {:?}", r.id, is.height_msl, is.surface, was.surface);
        assert_eq!((is.surface, is.friction), (TerrainSurface::Grass, 0.42), "{}", r.id);
        wet += usize::from(was.surface == TerrainSurface::Water);
    }
    assert!(wet >= 6, "it was water beside {wet} of them");
    for [lat, lon] in RINGVAART.map(|at| at.map(f64::to_radians)) {
        let is = now.sample(lat, lon);
        println!("Ringvaart: {:.1} m, {:?}", is.height_msl, is.surface);
        assert_eq!(is.surface, TerrainSurface::Water);
    }
}

fn environment(surface: Arc<dyn TerrainSampler>) -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: surface,
        weather: standard_weather(),
        utc: 1_793_545_200_000.0,
        turbulence_seed: 172,
    }
}

/// The players' airplane at rest at a place, its engine running.
fn parked(surface: &Arc<SurfaceSnapshot>, [lat, lon]: [f64; 2]) -> SimulationEngine {
    let aircraft = vfs_sim::aircraft::trainer_with_systems();
    let environment = environment(surface.clone());
    let wheels = aircraft.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
    let start = InitialCondition {
        lat,
        lon,
        altitude_msl: surface.sample(lat, lon).height_msl + wheels,
        airspeed: 0.0,
        ..InitialCondition::default()
    };
    let mut state = create_state(&aircraft, &environment, &start, 0.0).unwrap();
    state.rpm = 700.0;
    let mut controls = vfs_core::types::neutral_controls();
    let running = vfs_core::systems::SystemsInitialCondition::Running;
    vfs_sim::systems::initialize(&mut state, &mut controls, &aircraft, &environment, running).unwrap();
    let mut engine = SimulationEngine::from_state(environment, state, controls, aircraft).unwrap();
    engine.paused = false;
    engine
}

/// Where the airplane is, latitude and longitude.
fn place_of(engine: &SimulationEngine) -> [f64; 2] {
    let at = vfs_core::geodesy::from_ecef(engine.state.position);
    [at.lat, at.lon]
}

/// Gate 5: the ground a parked airplane stands on has one identity and one friction from the first tick to the
/// last while the rest of the tiles arrive, and the same ones from the cache with no network.
#[test]
#[ignore = "fetches some 200 tiles every time"]
fn gate_5_a_parked_airplane_s_ground_is_one() {
    let a = find_airport("EHAM").unwrap();
    let at = beside_middle(&a.runways[0], 200.0);
    let round = TileKey::at(at[0], at[1], CONTACT_ZOOM).unwrap();
    let nine: BTreeSet<TileKey> = round.neighbours().chain([round]).collect();
    let all = Plane::of(&a).tiles(REACH);
    drop(ground(all.clone()));
    let offline = |key: TileKey| {
        let path = cache().join("terrarium").join(tile_path(key));
        TerrainTile::from_png_mended(key, &std::fs::read(path).map_err(|_| BAD)?)
    };
    let mut seen = Vec::new();
    for network in [true, false] {
        let mut bare = SurfaceSnapshot::new(geoid());
        bare.set_airport(&a).unwrap();
        let mut stream = match network {
            true => ElevationStream::new(bare, None, None),
            false => ElevationStream::with_loader(bare, offline),
        };
        while stream.want(nine.iter().map(|key| (*key, 1.0))) > 0 || stream.failing().0 > 0 {
            stream.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut engine = parked(&stream.terrain().snapshot(), at);
        let (mut found, mut arrivals, mut ticks) = (HashSet::new(), 0, 0);
        while ticks < 1_200 || stream.want(all.iter().map(|key| (*key, 1.0))) > 0 {
            if stream.pump() {
                arrivals += 1;
                engine.publish_terrain_snapshot(stream.terrain().snapshot());
            }
            assert!(!engine.step().unwrap().paused);
            let [lat, lon] = place_of(&engine);
            let now = stream.terrain().snapshot();
            let sample = now.sample(lat, lon);
            found.insert((
                now.replay_identity(lat, lon),
                sample.friction.to_bits(),
                sample.surface == TerrainSurface::Grass,
            ));
            ticks += 1;
            std::thread::sleep(Duration::from_millis(1));
        }
        println!("network {network}: {ticks} ticks, {arrivals} times tiles arrived, {} grounds", found.len());
        assert!(found.len() == 1 && arrivals > 10, "{found:?}");
        assert!(found.iter().all(|(_, friction, grass)| *grass && *friction == 0.42_f64.to_bits()));
        seen.extend(found);
    }
    assert_eq!(seen[0], seen[1], "the same without a network");
}

/// Ten seconds under power from rest, recorded.
fn flown(surface: &Arc<SurfaceSnapshot>, at: [f64; 2]) -> (SimulationEngine, Recording) {
    let mut engine = parked(surface, at);
    engine.controls = Controls { throttle: 0.8, rudder: 0.1, ..engine.controls };
    if let Some(systems) = engine.controls.systems.as_mut() {
        systems.parking_brake = false;
    }
    for _ in 0..1_200 {
        assert!(!engine.step().unwrap().paused);
    }
    let recording = engine.recording().unwrap();
    let aircraft = vfs_sim::aircraft::trainer_with_systems();
    let read = Recording::from_bytes(&recording.to_bytes().unwrap(), &aircraft).unwrap();
    assert_eq!(read, recording);
    (engine, read)
}

/// Plays `recording` on `surface`: whether it came to its end as `flown` did, or the tiles whose ground it
/// waits for.
fn replays(
    surface: &Arc<SurfaceSnapshot>,
    at: [f64; 2],
    recording: &Recording,
    flown: &SimulationEngine,
) -> Result<(), Vec<String>> {
    let mut engine = parked(surface, at);
    let mut session = engine.begin_replay(recording.clone()).unwrap();
    match session.advance(&mut engine, 2_000).unwrap() {
        ReplayProgress::Complete(_) => {
            let bits = |e: &SimulationEngine| vfs_sim::dynamics::pack(&e.state).map(f64::to_bits);
            assert_eq!(bits(&engine), bits(flown));
            assert_eq!(engine.state, flown.state);
            Ok(())
        }
        ReplayProgress::WaitingForTerrain { tick, missing } => {
            assert_eq!(tick, 0);
            Err(missing.into_iter().map(|r| r.tile_key).collect())
        }
        ReplayProgress::Advanced { .. } => panic!("it hasn't ended"),
    }
}

/// An airport by the sea with a tile of the map near a runway's middle, but none among the nine round it: the
/// first by its code.
fn beside_the_map() -> (Airport, [f64; 2]) {
    let has = |key: TileKey| dry_ground().tile(key).is_some();
    let near = |a: &Airport| {
        let low = |r: &Runway| r.elevation > 0.0 && r.elevation <= 5.0;
        let r = a.runways.iter().find(|r| low(r))?;
        let at = beside_middle(r, 0.0);
        let round = TileKey::at(at[0], at[1], CONTACT_ZOOM).unwrap();
        let nine: BTreeSet<TileKey> = round.neighbours().chain([round]).collect();
        let more: BTreeSet<TileKey> = nine.iter().flat_map(|key| key.neighbours()).collect();
        (!nine.iter().any(|key| has(*key)) && more.iter().any(|key| has(*key))).then_some(at)
    };
    let mut all: Vec<Airport> = catalogue().entries().filter_map(|e| e.airport()).collect();
    all.sort_by(|a, b| a.icao.cmp(&b.icao));
    all.into_iter().find_map(|a| near(&a).map(|at| (a, at))).unwrap()
}

/// Gate 6: a recording made at Amsterdam replays twice. One made there before the change waits for the ground it
/// was made on, by its tile's name, and doesn't start. Two made before it elsewhere replay.
#[test]
#[ignore = "fetches some 400 tiles the first time"]
fn gate_6_recordings() {
    let place = |icao: &str| {
        let a = find_airport(icao).unwrap();
        let at = beside_middle(&a.runways[0], 200.0);
        (a, at)
    };
    for (what, (a, at)) in
        [("on the map", place("EHAM")), ("beside it", beside_the_map()), ("left out", place("KJAC"))]
    {
        let round = TileKey::at(at[0], at[1], CONTACT_ZOOM).unwrap();
        let more: BTreeSet<TileKey> = round.neighbours().flat_map(|key| key.neighbours()).collect();
        let mut now = ground(more);
        now.set_airport(&a).unwrap();
        let (before, now) = (Arc::new(now.without_dry_ground()), Arc::new(now));
        let (engine, made_now) = flown(&now, at);
        let far = Plane::of(&a);
        let went = {
            let ([a, b], [lat, lon]) = (far.metres(at[0], at[1]), place_of(&engine));
            let [c, d] = far.metres(lat, lon);
            (c - a).hypot(d - b)
        };
        for _ in 0..2 {
            assert_eq!(replays(&now, at, &made_now, &engine), Ok(()), "{what}");
        }
        let (engine, made_before) = flown(&before, at);
        let then = replays(&now, at, &made_before, &engine);
        println!("{what}, {}: rolled {went:.0} m; one made before: {then:?}", a.icao);
        match what {
            "on the map" => assert_eq!(then, Err(vec![round.name()])),
            _ => assert_eq!(then, Ok(()), "{what}"),
        }
    }
}

/// Zoom 14's pixels across a tile, by which gate 10 goes.
const PIXELS: usize = TILE_SIZE;
/// The widths gate 10 sorts the map's water by, metres. It judges what's over the last.
const WIDTHS: [f64; 3] = [25.0, 50.0, 100.0];

/// The pixels of a tile the scenery draws as water, by their middles.
fn drawn_water(tile: &VectorTile) -> Vec<bool> {
    let mut wet = vec![false; PIXELS * PIXELS];
    for f in &tile.water {
        let hidden =
            f.attributes.brunnel.as_deref() == Some("tunnel") || f.attributes.intermittent == Some(true);
        let Geometry::Polygons(polygons) = &f.geometry else { continue };
        let unit = f64::from(f.extent) / PIXELS as f64;
        for (q, row) in polygons.iter().filter(|_| !hidden).flat_map(|q| (0..PIXELS).map(move |row| (q, row)))
        {
            let y = (row as f64 + 0.5) * unit;
            let mut cuts = Vec::new();
            for ring in std::iter::once(&q.exterior).chain(&q.holes) {
                for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let [ax, ay, bx, by] = [a.x, a.y, b.x, b.y].map(f64::from);
                    if (ay > y) != (by > y) {
                        cuts.push(((bx - ax) * (y - ay) / (by - ay) + ax) / unit);
                    }
                }
            }
            cuts.sort_by(f64::total_cmp);
            for [from, to] in cuts.as_chunks::<2>().0 {
                for (i, wet) in wet[row * PIXELS..][..PIXELS].iter_mut().enumerate() {
                    *wet |= (*from..*to).contains(&(i as f64 + 0.5));
                }
            }
        }
    }
    wet
}

/// The pixels some disc of water that's `r` pixels in radius covers, `across` to a row.
fn in_a_disc(wet: &[bool], across: usize, r: f64) -> Vec<bool> {
    let reach = r as i64;
    let offsets = || (-reach..=reach).flat_map(move |y| (-reach..=reach).map(move |x| (x, y)));
    let disc: Vec<_> = offsets().filter(|(x, y)| (*x as f64).hypot(*y as f64) <= r).collect();
    let down = (wet.len() / across) as i64;
    let near = |of: &[bool], at: usize, want: bool| {
        let (x, y) = ((at % across) as i64, (at / across) as i64);
        disc.iter().any(|(dx, dy)| {
            let (x, y) = (x + dx, y + dy);
            let inside = (0..across as i64).contains(&x) && (0..down).contains(&y);
            inside && of[y as usize * across + x as usize] == want
        })
    };
    let middles: Vec<bool> = (0..wet.len()).map(|at| wet[at] && !near(wet, at, false)).collect();
    (0..wet.len()).map(|at| wet[at] && near(&middles, at, true)).collect()
}

#[test]
fn a_disc_of_water_is_as_wide_as_it_says() {
    // A square of 11 pixels, a channel of 3, and dry ground.
    let wet: Vec<bool> = (0..40 * 40)
        .map(|at| {
            (5..16).contains(&(at % 40)) && (5..16).contains(&(at / 40))
                || at / 40 == 30
                || at / 40 == 31
                || at / 40 == 32
        })
        .collect();
    let count = |r| in_a_disc(&wet, 40, r).iter().filter(|w| **w).count();
    assert_eq!(count(0.0), 121 + 120);
    assert_eq!(count(1.0), 121 - 4 + 120, "a cross reaches all but the square's corners");
    assert!((80..121).contains(&count(5.0)), "the disc in the square alone, {}", count(5.0));
    assert_eq!(count(6.0), 0);
}

/// Gate 10: of the map's own water that's over 100 m wide and within 1 km of the runways, at most 3% becomes
/// grass, over all 40 airports.
#[test]
#[ignore = "needs the map's tiles from docs/design/m8-runs/below-sea-level/fetch.py"]
fn gate_10_real_water_stays_water() {
    let folder = cache().join("maps");
    let planes: Vec<_> = listed().into_iter().map(|a| (Plane::of(&a), a)).collect();
    let wanted: BTreeSet<TileKey> = planes.iter().flat_map(|(plane, _)| plane.tiles(1_000.0)).collect();
    let file = |key: &TileKey| folder.join(format!("{}-{}.pbf", key.x, key.y));
    if !wanted.iter().all(|key| file(key).exists()) {
        std::fs::create_dir_all(&folder).unwrap();
        let list = cache().join("maps.txt");
        std::fs::write(&list, wanted.iter().map(|key| format!("{} {}\n", key.x, key.y)).collect::<String>())
            .unwrap();
        panic!("run fetch.py {} {}", list.display(), folder.display());
    }
    // For each width, the map's water, that of it which is water to the wheels, and that which becomes grass.
    let mut all = [[0.0; 3]; WIDTHS.len() + 1];
    for (plane, a) in &planes {
        let keys = plane.tiles(1_000.0);
        let mut now = ground(keys.clone());
        now.set_airport(a).unwrap();
        let before = now.without_dry_ground();
        let (west, north) =
            (keys.iter().map(|k| k.x).min().unwrap(), keys.iter().map(|k| k.y).min().unwrap());
        let across = (keys.iter().map(|k| k.x).max().unwrap() - west + 1) as usize * PIXELS;
        let mut wet = vec![false; keys.len() * PIXELS * PIXELS];
        for key in &keys {
            let tile = decode_tile(*key, "20261220", &std::fs::read(file(key)).unwrap()).unwrap();
            let at = (key.y - north) as usize * PIXELS * across + (key.x - west) as usize * PIXELS;
            for (row, pixels) in drawn_water(&tile).as_chunks::<PIXELS>().0.iter().enumerate() {
                wet[at + row * across..][..PIXELS].copy_from_slice(pixels);
            }
        }
        let metres = 40_075_016.686 * plane.at[0].cos() / f64::from(1_u32 << CONTACT_ZOOM) / PIXELS as f64;
        let wide = WIDTHS.map(|width| in_a_disc(&wet, across, width / 2.0 / metres));
        let mut here = [[0.0; 3]; WIDTHS.len() + 1];
        for at in (0..wet.len()).filter(|at| wet[*at]) {
            let middle = |tile: u32, pixel: usize| f64::from(tile) + (pixel as f64 + 0.5) / PIXELS as f64;
            let n = f64::from(1_u32 << CONTACT_ZOOM);
            let lat = inverse_mercator_v(middle(north, at / across) / n);
            let lon = (middle(west, at % across) / n * 2.0 - 1.0) * PI;
            if plane.off(plane.metres(lat, lon)) > 1_000.0 {
                continue;
            }
            let was = before.sample(lat, lon).surface == TerrainSurface::Water;
            let dried = was && now.sample(lat, lon).surface == TerrainSurface::Grass;
            let width = wide.iter().filter(|w| w[at]).count();
            for (sum, counts) in here[width].iter_mut().zip([true, was, dried]) {
                *sum += if counts { metres * metres / 1e6 } else { 0.0 };
            }
        }
        println!("{}: {}", a.icao, by_width(&here));
        for (all, here) in all.iter_mut().flatten().zip(here.iter().flatten()) {
            *all += here;
        }
    }
    println!("in all: {}", by_width(&all));
    let [drawn, water, dried] = all[WIDTHS.len()];
    println!(
        "over 100 m wide: {:.2}% of it, {:.2}% of what's water to the wheels",
        100.0 * dried / drawn,
        100.0 * dried / water
    );
    // By the smaller of the two wholes, which asks more.
    assert!(water > 10.0 && dried <= 0.03 * water);
}

fn by_width(sums: &[[f64; 3]]) -> String {
    let one = |(i, [drawn, water, dried]): (usize, &[f64; 3])| {
        let to = WIDTHS.get(i).map_or("wider".to_owned(), |w| format!("to {w:.0} m"));
        format!("{to} {drawn:.3} km2, water to the wheels {water:.3}, grass now {dried:.3}")
    };
    sums.iter().enumerate().map(one).collect::<Vec<_>>().join("; ")
}

/// Gate 11: nothing under a start on any runway of the database is other than it was, but for water that's now
/// grass. The ground's level here, a little under the sea: only the map could tell one place from the next.
#[test]
fn gate_11_no_start_moves() {
    let (mut starts, mut on_the_map) = (0, 0);
    let all = catalogue().entries().filter_map(|e| e.airport()).chain(airports());
    for a in all.filter(|a| !a.runways.is_empty()) {
        // Lined up, as the app starts a flight, and half as far and twice.
        let lined_up = |r: &Runway| [30.0, 60.0, 120.0].map(|into| approach_point(r, -into));
        let places: Vec<_> = a.runways.iter().flat_map(lined_up).collect();
        let keys: BTreeSet<_> =
            places.iter().map(|p| TileKey::at(p.lat, p.lon, CONTACT_ZOOM).unwrap()).collect();
        if !keys.iter().any(|key| dry_ground().tile(*key).is_some()) {
            // Nothing here is any other than it was.
            starts += places.len();
            continue;
        }
        let mut now = SurfaceSnapshot::new(geoid());
        for key in &keys {
            let level = TerrainTile::from_heights(*key, vec![-3.0; TILE_SIZE * TILE_SIZE]).unwrap();
            now.insert_tile(Arc::new(level)).unwrap();
        }
        now.set_airport(&a).unwrap();
        let before = now.without_dry_ground();
        for p in &places {
            let (was, is) = (before.sample(p.lat, p.lon), now.sample(p.lat, p.lon));
            assert!(bits(&was) == bits(&is) || dried(&was, &is), "{}: {was:?} and {is:?}", a.icao);
            starts += 1;
            on_the_map += 1;
        }
    }
    println!("{starts} places, {on_the_map} of them at airports on the map");
    assert!(starts > 100_000 && on_the_map > 5_000);
}

/// Gate 8: at most 2 MB in the app; a sample at or under 0 m costs at most 0.1 µs more than it did, and one
/// over it at most 0.02.
#[test]
#[ignore = "a timing, for a release build with nothing else running"]
fn gate_8_size_and_cost() {
    assert!(FILE.len() <= 2_000_000, "{} bytes", FILE.len());
    let a = find_airport("EHAM").unwrap();
    let at = beside_middle(&a.runways[0], 200.0);
    let round = TileKey::at(at[0], at[1], CONTACT_ZOOM).unwrap();
    for (height, most) in [(-3.0, 0.1), (3.0, 0.02)] {
        let mut now = SurfaceSnapshot::new(geoid());
        for key in round.neighbours().chain([round]) {
            let level = TerrainTile::from_heights(key, vec![height; TILE_SIZE * TILE_SIZE]).unwrap();
            now.insert_tile(Arc::new(level)).unwrap();
        }
        now.set_airport(&a).unwrap();
        let before = now.without_dry_ground();
        let [north, east] = metres_per_radian(at[0]);
        let places: Vec<_> = (0..1_000)
            .map(|i| [at[0] + f64::from(i % 40) * 5.0 / north, at[1] + f64::from(i / 40) * 5.0 / east])
            .collect();
        let cost = |s: &SurfaceSnapshot| {
            let began = Instant::now();
            for [lat, lon] in places.iter().cycle().take(100_000) {
                std::hint::black_box(s.sample(*lat, *lon));
            }
            began.elapsed().as_secs_f64() * 1e6 / 100_000.0
        };
        // Turn about, and the middle of 41 differences.
        let mut more: Vec<_> = (0..41).map(|_| -cost(&before) + cost(&now)).collect();
        more.sort_by(f64::total_cmp);
        println!("at {height} m: {:.4} µs more of {:.3}", more[20], cost(&before));
        assert!(more[20] <= most, "{height} m");
    }
}
