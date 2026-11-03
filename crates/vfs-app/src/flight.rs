//! Flies the simulator on its own thread at the fixed physics rate. The window hands it controls
//! and commands and reads back the latest snapshot; the world's newest surface is published
//! between ticks.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use vfs_core::math::KNOT;
use vfs_core::types::{
    AircraftDefinition, AutopilotCommand, Controls, EnvironmentSnapshot, SimulationSnapshot, TerrainSampler,
    Weather,
};
use vfs_sim::aircraft::trainer;
use vfs_sim::dynamics::PHYSICS_DT;
use vfs_sim::engine::{PauseReason, ReplayProgress, ReplaySession, SimulationEngine};
use vfs_sim::recording::Recording;
use vfs_sim::trim::InitialCondition;
use vfs_sim::validation::{checked_autopilot, checked_weather};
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

/// What the window asks of the simulation thread, applied between ticks.
pub enum Command {
    Weather(Weather),
    Autopilot(AutopilotCommand),
    /// Replies with everything flown since the start, or why it cannot be replayed.
    Record(Sender<Result<Recording, String>>),
    Replay(Box<Recording>),
    /// Restarts the recording from where the aircraft is. `Flight::release` sends it, so that
    /// lookups made while terrain streamed in do not leave the recording unreplayable.
    Begin,
}

#[derive(Default)]
struct Shared {
    controls: Mutex<Controls>,
    latest: Mutex<Option<SimulationSnapshot>>,
    held: AtomicBool,
    stop: AtomicBool,
    failure: Mutex<Option<String>>,
    /// The last command that was refused, or how a replay is going.
    notice: Mutex<Option<String>>,
    /// Controls a finished replay left the aircraft with, for the pilot to take over from.
    takeover: Mutex<Option<Controls>>,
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
    commands: Sender<Command>,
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
        let (commands, received) = channel();
        let thread = {
            let shared = shared.clone();
            std::thread::Builder::new().name("vectorfs-sim".to_owned()).spawn(move || {
                if let Err(error) = fly(engine, &terrain, surface, &shared, &received) {
                    *lock(&shared.failure) = Some(format!("{error:#}"));
                }
            })?
        };
        Ok(Self { shared, commands, thread: Some(thread), trimmed, aircraft })
    }

    pub fn set_controls(&self, controls: Controls) {
        *lock(&self.shared.controls) = controls;
    }

    pub fn send(&self, command: Command) {
        // The thread only goes away with a failure, which the window reports instead.
        let _ = self.commands.send(command);
    }

    /// The last refused command, or how a replay is going.
    pub fn notice(&self) -> Option<String> {
        lock(&self.shared.notice).clone()
    }

    /// Controls to take over from, once, after a replay finishes.
    pub fn take_over(&self) -> Option<Controls> {
        lock(&self.shared.takeover).take()
    }

    pub fn snapshot(&self) -> Option<SimulationSnapshot> {
        lock(&self.shared.latest).clone()
    }

    /// Holds the simulation still, or lets it run.
    pub fn set_held(&self, held: bool) {
        self.shared.held.store(held, Ordering::Relaxed);
    }

    /// Lets a flight held for terrain go, recording from here on.
    pub fn release(&self) {
        self.send(Command::Begin);
        self.set_held(false);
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

/// Applies one command between ticks. A refused one leaves a notice rather than stopping flight.
fn apply(
    engine: &mut SimulationEngine,
    replay: &mut Option<ReplaySession>,
    shared: &Shared,
    command: Command,
) {
    let refused = match command {
        Command::Weather(weather) => {
            checked_weather(&weather).map(|weather| engine.environment.weather = weather).err()
        }
        Command::Autopilot(autopilot) => checked_autopilot(&autopilot).map(|ap| engine.ap = ap).err(),
        Command::Record(reply) => {
            let _ = reply.send(engine.recording().map_err(|error| error.to_string()));
            None
        }
        Command::Replay(recording) => {
            engine.begin_replay(*recording).map(|session| *replay = Some(session)).err()
        }
        Command::Begin => engine.reset(engine.state.clone(), engine.controls).err(),
    };
    *lock(&shared.notice) = refused.map(|error| error.to_string());
}

/// Plays one recorded tick, holding the flight once the recording ends or turns out invalid.
fn play(
    engine: &mut SimulationEngine,
    replay: &mut Option<ReplaySession>,
    shared: &Shared,
) -> Result<SimulationSnapshot> {
    let Some(session) = replay else { return Ok(engine.snapshot()?) };
    let progress = session.advance(engine, 1);
    let (notice, finished) = match &progress {
        Ok(ReplayProgress::Advanced { tick, .. }) => (format!("Replaying tick {tick}"), false),
        Ok(ReplayProgress::WaitingForTerrain { tick, missing }) => {
            (format!("Replay waiting for {} terrain tiles at tick {tick}", missing.len()), false)
        }
        Ok(ReplayProgress::Complete(_)) => ("Replay finished; Space resumes from here".to_owned(), true),
        Err(error) => (format!("Replay stopped: {error}"), true),
    };
    *lock(&shared.notice) = Some(notice);
    if finished {
        *replay = None;
        shared.held.store(true, Ordering::Relaxed);
        *lock(&shared.takeover) = Some(engine.controls);
    }
    Ok(engine.snapshot()?)
}

/// Steps in real time until told to stop. Resumes by itself once missing terrain arrives.
fn fly(
    mut engine: SimulationEngine,
    terrain: &WorldTerrain,
    mut surface: Arc<SurfaceSnapshot>,
    shared: &Shared,
    commands: &Receiver<Command>,
) -> Result<()> {
    let tick = Duration::from_secs_f64(PHYSICS_DT);
    let mut next = Instant::now();
    let mut replay = None;
    while !shared.stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        let mut ticks = 0;
        while next <= now && ticks < MAX_CATCH_UP {
            let newest = terrain.snapshot();
            if !Arc::ptr_eq(&newest, &surface) {
                surface = newest;
                engine.publish_terrain_snapshot(surface.clone());
            }
            for command in commands.try_iter() {
                apply(&mut engine, &mut replay, shared, command);
            }
            let snapshot = if shared.held.load(Ordering::Relaxed) {
                engine.paused = true;
                engine.step()?
            } else if replay.is_some() {
                play(&mut engine, &mut replay, shared)?
            } else {
                if engine.paused && !engine.state.crashed {
                    let waiting = matches!(engine.pause_reason, Some(PauseReason::TerrainUnavailable { .. }));
                    let at = engine.snapshot()?.sensors.location;
                    engine.paused = waiting && !surface.ready(at.lat, at.lon);
                }
                engine.set_controls(*lock(&shared.controls))?;
                engine.step()?
            };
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
