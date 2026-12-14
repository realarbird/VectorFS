//! M7's tick cost (docs/design/m7-adapter-step6.md, G; gate 3 runs it on the M4). One flight
//! of the replay gate's shape on the analytic plane, through `SimulationEngine::step`: parked
//! on full brakes, a run-up and the taxi (the gate's taxi script, 60 s), then the gate's
//! circuit (take-off to 50 ft and landing to a stop), its clock starting where the taxi ends.
//! Flown with the factory's aircraft, then with the systems trainer as the baseline. For each it
//! prints the tick's wall time (p50, p95, p99, maximum) over the whole flight and over its
//! ground ticks, the contact solve's own time per tick, and allocations per tick. The runbook
//! is docs/m4-bench.md's "M7 tick cost":
//!
//! `cargo run --release -p vfs-sim --example m7_tick_cost --features timing,m7-harness`
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use vfs_core::{
    geodesy::{from_ecef, ned_basis, to_ecef},
    math::{DEG, Vec3, add, dot, scale, sub},
    systems::SystemsInitialCondition,
    types::{
        AircraftDefinition, Controls, EnvironmentSnapshot, TerrainQuality, TerrainSample, TerrainSampler,
        TerrainSurface, Weather, standard_weather,
    },
};
use vfs_sim::{
    aircraft::{trainer_m7_ground, trainer_m7_ground_wind, trainer_with_systems},
    engine::SimulationEngine,
    pilot::{CircuitScript, TaxiScript, pose},
    terrain::AnalyticTerrain,
    timing::{self, WindTiming},
    trim::{InitialCondition, create_state_with_systems},
};

/// Counts the process's allocations, so a tick's are the count's change across it.
struct Counting;

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

// The one unsafe code in the workspace, in this example only: a global allocator can't be
// written without it. Each method passes the caller's arguments straight to the system
// allocator, so it keeps `System`'s guarantees, and counts with a relaxed atomic add.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds `alloc`'s contract, which is `System.alloc`'s.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: as `alloc`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: `ptr` came from this allocator, which is `System`, with `layout`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: as `realloc`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// The replay gate's start (replay_gate.rs): its world's origin, 70 m south of 40.05 N, 75 W.
const START_LAT: f64 = 40.05 * DEG - 70.0 / 6_361_867.0;
const START_LON: f64 = -75.0 * DEG;
/// The CG's height at the gates' parked start (taxi.rs, `START_HEIGHT_M`), m.
const START_HEIGHT_M: f64 = 1.32;
/// Summer solar noon (2026-07-02 18:00:00Z, solar elevation > 70 deg at 40 N 75 W).
const SUMMER_NOON_UTC_MS: f64 = 1783015200000.0;

/// One tick's cost: its wall time, the contact solve's share of it, the wind group's share,
/// its allocations, and whether the aircraft was in contact mode after it.
struct Tick {
    wall: Duration,
    solve: Duration,
    wind: WindTiming,
    allocations: u64,
    ground: bool,
}

/// Analytic east-west Gaussian ridge for Gate 7.6 so all 3 wind components (Dryden + 6-probe
/// ridge stencil + 9-cell thermals) run together on every airborne tick.
#[derive(Debug)]
struct RidgeTerrain {
    east: Vec3,
    origin_ecef: Vec3,
}

impl RidgeTerrain {
    fn new(lat: f64, lon: f64) -> Self {
        let [_n, east, _d] = ned_basis(lat, lon);
        Self { east, origin_ecef: to_ecef(lat, lon, 0.0) }
    }
}

impl TerrainSampler for RidgeTerrain {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let p = to_ecef(lat, lon, 0.0);
        let x = dot(sub(p, self.origin_ecef), self.east);
        let h = 350.0 * (-((x / 700.0) * (x / 700.0))).exp();
        TerrainSample {
            height_msl: h,
            height_ellipsoid: h,
            normal: [0.0, 0.0, -1.0],
            surface: TerrainSurface::Asphalt,
            friction: 0.9,
            quality: TerrainQuality::Dem,
            tile_key: "ridge-tile".to_owned(),
            patch_hash: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned(),
        }
    }

    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        true
    }

    fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
        0.0
    }
}

/// An engine at rest at the start on the analytic plane, its systems running and its wheels
/// stopped, as the replay gate builds it; and the systems' running controls.
fn engine(aircraft: AircraftDefinition) -> (SimulationEngine, Controls) {
    let env = EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(START_LAT, START_LON, 0.0)),
        weather: Weather::default(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    };
    let condition = InitialCondition {
        lat: START_LAT,
        lon: START_LON,
        altitude_msl: START_HEIGHT_M,
        heading: 0.0,
        fuel: Some(144.0),
        ..Default::default()
    };
    let (mut state, controls) =
        create_state_with_systems(&aircraft, &env, &condition, 0.0, SystemsInitialCondition::Running)
            .expect("initial state");
    state.velocity = [0.0; 3];
    state.wheels = [0.0; 3];
    let mut engine = SimulationEngine::from_state(env, state, controls, aircraft).expect("engine");
    engine.paused = false;
    (engine, controls)
}

/// Flies the taxi, then the circuit, timing each tick. Returns the ticks and the flight's
/// outline.
fn fly(aircraft: AircraftDefinition) -> (Vec<Tick>, String) {
    let (mut engine, running) = engine(aircraft);
    let origin = to_ecef(START_LAT, START_LON, 0.0);
    let [north, _, _] = ned_basis(START_LAT, START_LON);
    let (mut taxi, mut circuit) = (TaxiScript::default(), CircuitScript::default());
    let mut circuit_from = None;
    let mut ticks = Vec::new();
    timing::take();
    timing::take_wind();
    loop {
        let s = &engine.state;
        let p = pose(s, &engine.environment);
        let t = s.time;
        let c = if t < TaxiScript::SECONDS {
            let at = from_ecef(s.position);
            taxi.controls(&p, dot(sub(to_ecef(at.lat, at.lon, 0.0), origin), north), t)
        } else {
            let from = *circuit_from.get_or_insert(t);
            if circuit.done(&p, t - from) {
                break;
            }
            circuit.controls(&p, t - from)
        };
        let controls = Controls { systems: running.systems, ..c };
        let before = ALLOCATIONS.load(Ordering::Relaxed);
        let started = Instant::now();
        engine.set_controls(controls).expect("controls");
        let snapshot = engine.step().expect("step");
        let wall = started.elapsed();
        let allocations = ALLOCATIONS.load(Ordering::Relaxed) - before;
        let solve = timing::take();
        let wind = timing::take_wind();
        assert!(!snapshot.paused, "paused at tick {}: {:?}", engine.ticks(), engine.pause_reason);
        assert!(!snapshot.state.crashed, "crashed at tick {}", engine.ticks());
        ticks.push(Tick { wall, solve, wind, allocations, ground: snapshot.state.contact_mode });
    }
    let from = circuit_from.unwrap_or(f64::NAN);
    let touchdown =
        circuit.land.touchdown.map_or("no touchdown".to_owned(), |at| format!("touchdown at {at:.1} s"));
    let outline = format!(
        "taxi {:.0} s, then the circuit {:.1} s to a stop ({touchdown})",
        TaxiScript::SECONDS,
        engine.state.time - from
    );
    (ticks, outline)
}

/// Flies 10 s (1,200 ticks) airborne across the analytic ridge with active Dryden turbulence,
/// 6-probe ridge stencil, and summer-noon 9-cell thermals (m7-wind-admission.md, Gate 7.6).
fn fly_active_wind(aircraft: AircraftDefinition) -> (Vec<Tick>, String) {
    let lat = 40.0 * DEG;
    let lon = -75.0 * DEG;
    let terrain = Arc::new(RidgeTerrain::new(lat, lon));
    let [_n, east, _d] = ned_basis(lat, lon);
    let start_g = from_ecef(add(to_ecef(lat, lon, 0.0), scale(east, -120.0)));
    let h0 = terrain.sample(start_g.lat, start_g.lon).height_msl;
    let env = EnvironmentSnapshot {
        terrain,
        weather: Weather {
            wind_direction: 270.0,
            wind_speed: 12.0,
            gust: 15.0,
            turbulence: 2.0 / 3.0,
            cloud_coverage: 0.0,
            cloud_base: 2000.0,
            ..standard_weather()
        },
        utc: SUMMER_NOON_UTC_MS,
        turbulence_seed: 172,
    };
    let condition = InitialCondition {
        lat: start_g.lat,
        lon: start_g.lon,
        altitude_msl: h0 + 350.0,
        airspeed: 45.0,
        heading: 90.0 * DEG,
        fuel: Some(144.0),
        ..Default::default()
    };
    let mut engine =
        SimulationEngine::new_with_systems(env, &condition, aircraft, SystemsInitialCondition::Running)
            .expect("wind engine");
    engine.paused = false;
    let mut ticks = Vec::with_capacity(1200);
    timing::take();
    timing::take_wind();
    for _ in 0..1200 {
        let before = ALLOCATIONS.load(Ordering::Relaxed);
        let started = Instant::now();
        let snapshot = engine.step().expect("step");
        let wall = started.elapsed();
        let allocations = ALLOCATIONS.load(Ordering::Relaxed) - before;
        let solve = timing::take();
        let wind = timing::take_wind();
        assert!(!snapshot.paused, "paused at tick {}: {:?}", engine.ticks(), engine.pause_reason);
        assert!(!snapshot.state.crashed, "crashed at tick {}", engine.ticks());
        ticks.push(Tick { wall, solve, wind, allocations, ground: snapshot.state.contact_mode });
    }
    (ticks, "10 s airborne across Gaussian ridge (Dryden + 6-probe ridge + 9-cell thermals)".to_owned())
}

/// The nearest-rank `q` quantile of `values`, which it sorts.
fn quantile<T: Copy + Ord>(values: &mut [T], q: f64) -> T {
    values.sort_unstable();
    let rank = ((q * values.len() as f64).ceil() as usize).clamp(1, values.len());
    values[rank - 1]
}

fn ms(d: Duration) -> String {
    format!("{:8.3} ms", d.as_secs_f64() * 1e3)
}

/// One row: p50, p95, p99 and the maximum of `values`.
fn row(label: &str, mut values: Vec<Duration>) -> Duration {
    if values.is_empty() {
        println!("  {label:<14} (none)");
        return Duration::ZERO;
    }
    let p99 = quantile(&mut values, 0.99);
    println!(
        "  {label:<14}{}{}{}{}",
        ms(quantile(&mut values, 0.5)),
        ms(quantile(&mut values, 0.95)),
        ms(p99),
        ms(*values.iter().max().expect("values")),
    );
    p99
}

fn report_ticks(name: &str, ticks: Vec<Tick>, outline: String, show_wind: bool) {
    let ground: Vec<&Tick> = ticks.iter().filter(|t| t.ground).collect();
    println!("\n{name}: {} ticks, {} in contact mode; {outline}", ticks.len(), ground.len());
    println!("  {:<14}{:>11}{:>11}{:>11}{:>11}", "", "p50", "p95", "p99", "max");
    let p99 = row("tick", ticks.iter().map(|t| t.wall).collect());
    row("ground tick", ground.iter().map(|t| t.wall).collect());
    let solve = row("solve, ground", ground.iter().map(|t| t.solve).collect());
    let wind_p99 = if show_wind {
        let total = row("wind group", ticks.iter().map(|t| t.wind.total).collect());
        row("  dryden", ticks.iter().map(|t| t.wind.dryden).collect());
        row("  ridge", ticks.iter().map(|t| t.wind.ridge).collect());
        row("  thermals", ticks.iter().map(|t| t.wind.thermals).collect());
        Some(total)
    } else {
        None
    };
    let mut allocations: Vec<u64> = ticks.iter().map(|t| t.allocations).collect();
    let mean = allocations.iter().sum::<u64>() as f64 / allocations.len() as f64;
    println!(
        "  allocations a tick: mean {mean:.1}, p99 {}, max {}",
        quantile(&mut allocations, 0.99),
        allocations.iter().max().expect("ticks"),
    );
    match wind_p99 {
        Some(wind) => println!(
            "  p99 below 6 ms: {}; solve p99 above 0.5 ms: {}; wind p99 above 0.25 ms: {}",
            if p99 < Duration::from_millis(6) { "yes" } else { "NO" },
            if solve > Duration::from_micros(500) { "YES, investigate" } else { "no" },
            if wind > Duration::from_micros(250) { "YES, investigate" } else { "no" },
        ),
        None => println!(
            "  p99 below 6 ms: {}; solve p99 above 0.5 ms: {}",
            if p99 < Duration::from_millis(6) { "yes" } else { "NO" },
            if solve > Duration::from_micros(500) { "YES, investigate" } else { "no" },
        ),
    }
}

fn report(name: &str, aircraft: AircraftDefinition) {
    let (ticks, outline) = fly(aircraft);
    report_ticks(name, ticks, outline, false);
}

fn main() {
    println!(
        "M7 tick cost (docs/design/m7-adapter-step6.md, docs/design/m7-wind-admission.md): 120 Hz, {} build",
        if cfg!(debug_assertions) { "DEBUG (not a measurement)" } else { "release" },
    );
    report("the installation (trainer_m7_ground)", trainer_m7_ground());
    let (wind_ticks, wind_outline) = fly_active_wind(trainer_m7_ground_wind());
    report_ticks(
        "the ground+wind installation (trainer_m7_ground_wind, active wind)",
        wind_ticks,
        wind_outline,
        true,
    );
    report("the systems trainer (baseline)", trainer_with_systems());
}
