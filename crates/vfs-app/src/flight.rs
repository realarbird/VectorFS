//! Flies the simulator on its own thread at the fixed physics rate. The window hands it controls
//! and reads back the latest snapshot; the world's newest surface is published between ticks.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use vfs_core::math::KNOT;
use vfs_core::types::{
    AircraftDefinition, Controls, EnvironmentSnapshot, SimulationSnapshot, TerrainSampler, Weather,
};
use vfs_sim::aircraft::trainer;
use vfs_sim::dynamics::PHYSICS_DT;
use vfs_sim::engine::{PauseReason, SimulationEngine};
use vfs_sim::trim::InitialCondition;
use vfs_world::airports::{Airport, approach_point};
use vfs_world::{SurfaceSnapshot, WorldTerrain};

/// Ticks run at most this far behind real time; anything older is dropped, not replayed.
const MAX_CATCH_UP: u32 = 12;
/// Seed the web build used for every flight.
const TURBULENCE_SEED: u32 = 172;
/// Height above the touchdown point the web build added when spawning on final, metres.
const SPAWN_CROSSING_HEIGHT: f64 = 15.24;

/// Where a flight starts on final: the web build's "3 nm" spawn, on the approach slope.
pub fn approach_start(
    airport: &Airport,
    runway_id: &str,
    surface: &SurfaceSnapshot,
) -> Result<InitialCondition> {
    let runway = airport
        .runways
        .iter()
        .find(|r| r.id == runway_id)
        .with_context(|| format!("{} has no runway {runway_id}", airport.icao))?;
    let point = approach_point(runway, 3.0 * 1852.0);
    let altitude = point.altitude - surface.geoid(point.lat, point.lon) + SPAWN_CROSSING_HEIGHT;
    Ok(InitialCondition {
        lat: point.lat,
        lon: point.lon,
        altitude_msl: altitude.max(airport.elevation + 200.0),
        heading: runway.heading,
        airspeed: 85.0 * KNOT,
        fuel: None,
        flight_path: None,
    })
}

#[derive(Default)]
struct Shared {
    controls: Mutex<Controls>,
    latest: Mutex<Option<SimulationSnapshot>>,
    held: AtomicBool,
    stop: AtomicBool,
    failure: Mutex<Option<String>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

/// Today at 20:00 UTC, early afternoon in the mountain west, in milliseconds since 1970.
pub fn afternoon_utc() -> f64 {
    const DAY_MS: f64 = 86_400_000.0;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64);
    (now / DAY_MS).floor() * DAY_MS + 20.0 * 3_600_000.0
}

pub struct Flight {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    /// Controls the trim settled on, for the input to start from.
    pub trimmed: Controls,
    pub aircraft: AircraftDefinition,
}

impl Flight {
    /// Trims the aircraft at `start` over the current surface and starts flying it.
    pub fn start(
        terrain: Arc<WorldTerrain>,
        start: &InitialCondition,
        weather: Weather,
        utc: f64,
    ) -> Result<Self> {
        let surface = terrain.snapshot();
        let environment =
            EnvironmentSnapshot { terrain: surface.clone(), weather, utc, turbulence_seed: TURBULENCE_SEED };
        let aircraft = trainer();
        let mut engine = SimulationEngine::new(environment, start, aircraft.clone())?;
        engine.paused = false;
        let trimmed = engine.controls;
        let shared = Arc::new(Shared::default());
        *lock(&shared.controls) = trimmed;
        *lock(&shared.latest) = Some(engine.snapshot()?);
        let thread = {
            let shared = shared.clone();
            std::thread::Builder::new().name("vectorfs-sim".to_owned()).spawn(move || {
                if let Err(error) = fly(engine, &terrain, surface, &shared) {
                    *lock(&shared.failure) = Some(format!("{error:#}"));
                }
            })?
        };
        Ok(Self { shared, thread: Some(thread), trimmed, aircraft })
    }

    pub fn set_controls(&self, controls: Controls) {
        *lock(&self.shared.controls) = controls;
    }

    pub fn snapshot(&self) -> Option<SimulationSnapshot> {
        lock(&self.shared.latest).clone()
    }

    /// Holds the simulation still, or lets it run.
    pub fn set_held(&self, held: bool) {
        self.shared.held.store(held, Ordering::Relaxed);
    }

    pub fn held(&self) -> bool {
        self.shared.held.load(Ordering::Relaxed)
    }

    /// Why the simulation thread stopped, if it did.
    pub fn failure(&self) -> Option<String> {
        lock(&self.shared.failure).clone()
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Steps in real time until told to stop. Resumes by itself once missing terrain arrives.
fn fly(
    mut engine: SimulationEngine,
    terrain: &WorldTerrain,
    mut surface: Arc<SurfaceSnapshot>,
    shared: &Shared,
) -> Result<()> {
    let tick = Duration::from_secs_f64(PHYSICS_DT);
    let mut next = Instant::now();
    while !shared.stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        let mut ticks = 0;
        while next <= now && ticks < MAX_CATCH_UP {
            let newest = terrain.snapshot();
            if !Arc::ptr_eq(&newest, &surface) {
                surface = newest;
                engine.publish_terrain_snapshot(surface.clone());
            }
            if shared.held.load(Ordering::Relaxed) {
                engine.paused = true;
            } else if engine.paused && !engine.state.crashed {
                let waiting = matches!(engine.pause_reason, Some(PauseReason::TerrainUnavailable { .. }));
                let at = engine.snapshot()?.sensors.location;
                engine.paused = waiting && !surface.ready(at.lat, at.lon);
            }
            engine.set_controls(*lock(&shared.controls))?;
            let snapshot = engine.step()?;
            *lock(&shared.latest) = Some(snapshot);
            next += tick;
            ticks += 1;
        }
        if ticks == MAX_CATCH_UP {
            next = Instant::now() + tick;
        }
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    Ok(())
}
