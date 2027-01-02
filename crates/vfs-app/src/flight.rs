//! Flies the simulator on its own thread at the fixed physics rate. The window hands it controls
//! and commands and reads back the latest snapshot; the world's newest surface is published
//! between ticks.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};
use vfs_core::math::KNOT;
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{
    AircraftDefinition, AutopilotCommand, Controls, EnvironmentSnapshot, SimulationSnapshot, TerrainQuality,
    TerrainSampler, Weather,
};
use vfs_sim::GroundSolveFailure;
use vfs_sim::aircraft::{trainer_m7_ground, trainer_m7_ground_wind, trainer_with_systems};
use vfs_sim::autopilot::Law;
use vfs_sim::dynamics::PHYSICS_DT;
use vfs_sim::engine::{PauseReason, ReplayProgress, ReplaySession, SimulationEngine};
use vfs_sim::error::SimError;
use vfs_sim::recording::{Recording, TerrainReference};
use vfs_sim::trim::InitialCondition;
use vfs_sim::validation::{checked_autopilot, checked_weather};
use vfs_world::airports::{Airport, Runway, approach_point};
use vfs_world::{SurfaceSnapshot, WorldTerrain};

/// Ticks run at most this far behind real time; anything older is dropped, not replayed.
const MAX_CATCH_UP: u32 = 12;
/// Seed the web build used for every flight.
const TURBULENCE_SEED: u32 = 172;
/// Height above the touchdown point the web build added when spawning on final, metres.
const SPAWN_CROSSING_HEIGHT: f64 = 15.24;

/// The aircraft a window flight flies (m7-adapter-step6.md, m7-wind-admission.md): the systems
/// trainer, as always; with `--m7-ground` M7's ground-only installation; with `--m7-wind` M7's
/// ground+wind installation. A flight's model is fixed when it starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Model {
    #[default]
    Systems,
    M7Ground,
    M7GroundWind,
}

impl Model {
    pub fn aircraft(self) -> AircraftDefinition {
        match self {
            Model::Systems => trainer_with_systems(),
            Model::M7Ground => trainer_m7_ground(),
            Model::M7GroundWind => trainer_m7_ground_wind(),
        }
    }
}

/// The model ID of M7's ground-only installation, as its factory carries it.
const M7_GROUND_ID: &str = "vectorfs-native-m7-ground-v1";
/// The model ID of M7's ground+wind installation, as its factory carries it.
const M7_GROUND_WIND_ID: &str = "vectorfs-native-m7-ground-wind-v1";

/// What the title's readout ends with: " - M7 ground+wind" for ground+wind, " - M7 ground" for
/// ground-only, nothing otherwise.
pub fn model_label(aircraft: &AircraftDefinition) -> &'static str {
    match aircraft.flight_model.as_ref().map(|m| m.model_id.as_str()) {
        Some(M7_GROUND_WIND_ID) => " - M7 ground+wind",
        Some(M7_GROUND_ID) => " - M7 ground",
        _ => "",
    }
}

/// Settled idle RPM for a running ground start ("Runway ready"), matching cold-and-dark ground
/// behaviour without the 2400 RPM startup surge while keeping combustion active.
const GROUND_IDLE_RPM: f64 = 650.0;

/// The autopilot's law that a flight starts on: the first, until the second's swing with the flaps out is
/// mended (docs/design/m8-players-on-law-1.md). NAV, APR and the low-speed sign need the second.
const FLOWN: Law = Law::KeptAngle;

/// A window flight's engine and its aircraft: `model`'s aircraft at `start`, trimmed with its
/// engine running or stopped cold and dark as `condition` says, and unpaused. A zero-airspeed
/// `Running` start ("Runway ready") builds a base state via `create_state`, sets
/// `state.rpm = GROUND_IDLE_RPM`, runs `vfs_sim::systems::initialize` so oil pressure and other
/// systems supplies match idle RPM rather than 2400 RPM, sets the parking brake, and constructs
/// the engine with `SimulationEngine::from_state`, since `new_with_systems` only trims running
/// starts in the air. Its autopilot flies [`FLOWN`], until a replay brings its recording's law.
/// `Flight::start` builds every flight with it, and the tests build theirs the same way.
pub fn engine(
    environment: EnvironmentSnapshot,
    start: &InitialCondition,
    condition: SystemsInitialCondition,
    model: Model,
) -> Result<(SimulationEngine, AircraftDefinition)> {
    let aircraft = model.aircraft();
    let mut engine = if start.airspeed == 0.0 && condition == SystemsInitialCondition::Running {
        let mut state = vfs_sim::trim::create_state(&aircraft, &environment, start, 0.0)?;
        state.rpm = GROUND_IDLE_RPM;
        let mut controls = vfs_core::types::neutral_controls();
        vfs_sim::systems::initialize(&mut state, &mut controls, &aircraft, &environment, condition)?;
        if let Some(systems) = controls.systems.as_mut() {
            systems.parking_brake = true;
        }
        SimulationEngine::from_state(environment, state, controls, aircraft.clone())?
    } else {
        SimulationEngine::new_with_systems(environment, start, aircraft.clone(), condition)?
    };
    engine.set_autopilot_law(FLOWN)?;
    engine.paused = false;
    Ok((engine, aircraft))
}

/// Nautical miles of final a flight can start on to `runway`: the web build's 3 where nobody has
/// measured its ground, fewer where terrain reaches the slope before that, and 0 where it leaves none.
pub fn final_nm(runway: &Runway) -> u8 {
    runway.dress.as_ref().map_or(3, |dress| dress.final_nm)
}

/// Whether a flight to `runway_id` can only start on the runway, terrain leaving it no final.
pub fn no_final(airport: &Airport, runway_id: &str) -> bool {
    airport.runways.iter().any(|r| r.id == runway_id && final_nm(r) == 0)
}

/// Where a flight starts on final: the web build's "3 nm" spawn, on the approach slope, or as much
/// closer as terrain has it.
pub fn approach_start(
    airport: &Airport,
    runway_id: &str,
    surface: &SurfaceSnapshot,
) -> Result<InitialCondition> {
    let runway = airport.runways.iter().find(|r| r.id == runway_id);
    let miles = f64::from(runway.map_or(3, final_nm));
    ensure!(miles > 0.0, "terrain leaves {} runway {runway_id} no final to start on", airport.icao);
    let mut start = on_final(airport, runway_id, surface, miles * 1852.0)?;
    // As far over the airport as that far out allows: 200 m at 3 nautical miles.
    start.altitude_msl = start.altitude_msl.max(airport.elevation + 200.0 * miles / 3.0);
    Ok(start)
}

/// On `runway_id`'s approach slope `distance` metres before its threshold, the web build's spawn
/// height over the slope, at its 85 knots.
pub fn on_final(
    airport: &Airport,
    runway_id: &str,
    surface: &SurfaceSnapshot,
    distance: f64,
) -> Result<InitialCondition> {
    let runway = airport
        .runways
        .iter()
        .find(|r| r.id == runway_id)
        .with_context(|| format!("{} has no runway {runway_id}", airport.icao))?;
    let point = approach_point(runway, distance);
    Ok(InitialCondition {
        lat: point.lat,
        lon: point.lon,
        altitude_msl: point.altitude - surface.geoid(point.lat, point.lon) + SPAWN_CROSSING_HEIGHT,
        heading: runway.heading,
        airspeed: 85.0 * KNOT,
        fuel: None,
        flight_path: None,
    })
}

/// How far past the threshold a cold-and-dark flight is parked, metres.
const LINE_UP: f64 = 60.0;

/// Where a cold-and-dark flight starts: stopped on `runway_id`, a little past its threshold, with
/// `aircraft` standing on its wheels on the surface contact resolves there, runway patches blended
/// as physics sees them.
pub fn runway_start(
    airport: &Airport,
    runway_id: &str,
    surface: &SurfaceSnapshot,
    aircraft: &AircraftDefinition,
) -> Result<InitialCondition> {
    let runway = airport
        .runways
        .iter()
        .find(|r| r.id == runway_id)
        .with_context(|| format!("{} has no runway {runway_id}", airport.icao))?;
    let parked = approach_point(runway, -LINE_UP);
    parked_at(parked.lat, parked.lon, runway.heading, surface, aircraft)
        .with_context(|| format!("no surface resolves under {} runway {runway_id}", airport.icao))
}

/// Stopped at `lat`, `lon` facing `heading` (radians), with `aircraft` as it stands on its wheels on the
/// surface contact resolves there, or level over it where the ground under a wheel isn't known;
/// `None` where none resolves yet.
pub fn parked_at(
    lat: f64,
    lon: f64,
    heading: f64,
    surface: &SurfaceSnapshot,
    aircraft: &AircraftDefinition,
) -> Option<InitialCondition> {
    let ground = surface.sample(lat, lon);
    if ground.quality == TerrainQuality::Stale || !ground.height_msl.is_finite() {
        return None;
    }
    let wheels = aircraft.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
    let level = InitialCondition {
        lat,
        lon,
        altitude_msl: ground.height_msl + wheels,
        heading,
        airspeed: 0.0,
        fuel: None,
        flight_path: None,
    };
    Some(vfs_sim::trim::standing(aircraft, surface, &level).unwrap_or(level))
}

/// Fuel quantity (kg) a newly started flight begins with when [`InitialCondition::fuel`] is `None`
/// (as [`approach_start`] and [`runway_start`] both set), matching `vfs_sim::trim`'s
/// `p.fuel.unwrap_or(a.fuel_capacity)`.
pub fn default_start_fuel_kg(aircraft: &AircraftDefinition) -> f64 {
    aircraft.fuel_capacity
}

/// `controls` as the simulator flies them on `aircraft`: one with systems flies its running systems
/// commands when the controls carry none, as a recording's may.
pub fn canonical(mut controls: Controls, aircraft: &AircraftDefinition) -> Controls {
    if let Some(systems) = &aircraft.systems {
        controls.systems.get_or_insert(systems.running_controls);
    }
    controls
}

/// What the window asks of the simulation thread, applied between ticks.
pub enum Command {
    Weather(Weather),
    /// The overlay's edit of the autopilot's command.
    Autopilot(crate::autopilot::Edit),
    /// One of the autopilot's controls, pressed or turned.
    Press(crate::autopilot::Press),
    /// Replies with everything flown since the start, or why it cannot be replayed.
    Record(Sender<Result<Recording, String>>),
    Replay(Box<Recording>),
    /// Restarts the recording from where the aircraft is. `Flight::release` sends it, so that
    /// lookups made while terrain streamed in do not leave the recording unreplayable.
    Begin,
}

/// What goes to the simulation thread: the window's commands, and the freeze that keeps a flight
/// out of the world while the world moves to another airport.
enum Message {
    Command(Command),
    /// Stops stepping and taking new terrain, then replies.
    Freeze(Sender<()>),
    Thaw,
}

#[derive(Default)]
struct Shared {
    controls: Mutex<Controls>,
    /// The latest snapshot, published with the engine's pause reason as it left that tick, so the
    /// title never pairs one tick's snapshot with another's reason.
    latest: Mutex<Option<(SimulationSnapshot, Option<PauseReason>)>>,
    held: AtomicBool,
    stop: AtomicBool,
    failure: Mutex<Option<String>>,
    /// The last command that was refused, or how a replay is going.
    notice: Mutex<Option<String>>,
    /// How many ticks a replay has waited with every tile it needs here.
    waited: AtomicU32,
    /// Controls a finished replay left the aircraft with, for the pilot to take over from.
    takeover: Mutex<Option<Controls>>,
    /// The flight's failed ground solves.
    ground: Mutex<GroundRecord>,
    /// Why the autopilot takes no line to follow, if it doesn't.
    no_lines: Mutex<Option<&'static str>>,
    /// The number of the autopilot's law it's on.
    law: AtomicU32,
    /// The tests' seam: the first live tick after the published sequence reaches this one fails,
    /// as an error or a panic (m8-stopped-flight.md, gates 1 and 2).
    #[cfg(test)]
    fault: Mutex<Option<(u64, Fault)>>,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
enum Fault {
    Error,
    Panic,
}

/// A flight's failed ground solves (m7-adapter-step6.md, the review's answer 2): the last one and
/// how many ticks have failed, kept after the flight recovers, so a one-tick failure can't pass
/// unseen. It lives with the flight, so a new start or a restart resets it; recovery, a replay
/// and `Command::Begin` don't.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundRecord {
    /// The last failure: its tick, substep and reason.
    pub last: Option<(u32, usize, GroundSolveFailure)>,
    /// Distinct ticks that failed. A tick counts once however many retries fail it, since a retry
    /// commits nothing and so is the same tick again.
    pub failed_ticks: u32,
    /// The tick failing now, until a tick passes without a failed solve.
    failing: Option<u32>,
}

impl GroundRecord {
    /// Notes the engine's pause reason after a tick: a failed solve is recorded, and counted
    /// unless it is the tick that failed last time, retried.
    fn note(&mut self, pause: Option<&PauseReason>) {
        if let Some(&PauseReason::GroundSolveFailed { tick, substep, reason }) = pause {
            if self.failing != Some(tick) {
                self.failed_ticks += 1;
            }
            self.failing = Some(tick);
            self.last = Some((tick, substep, reason));
        } else {
            self.failing = None;
        }
    }
}

/// Why the title says the flight isn't flying, in this order: the world still loading, a crash,
/// the flight held, then an engine pause, which is a failed ground solve or else the wait for
/// terrain. Empty while it flies.
pub fn status(
    loading: bool,
    held: bool,
    snapshot: &SimulationSnapshot,
    pause: Option<&PauseReason>,
) -> &'static str {
    if loading {
        " - loading terrain"
    } else if snapshot.state.crashed {
        " - crashed"
    } else if held {
        " - paused"
    } else if snapshot.paused {
        if matches!(pause, Some(PauseReason::GroundSolveFailed { .. })) {
            " - ground solve failed"
        } else {
            " - waiting for terrain"
        }
    } else {
        ""
    }
}

/// The window's side of a stopped flight (m8-stopped-flight.md): `failure` is the flight's,
/// `mark` what the window has seen. Returns the failure to log, the first time only. A flight
/// without a failure clears the mark, so a new flight starts unmarked.
pub fn stop(mark: &mut Option<String>, failure: Option<String>) -> Option<String> {
    let Some(failure) = failure else {
        *mark = None;
        return None;
    };
    if mark.is_some() {
        return None;
    }
    *mark = Some(failure.clone());
    Some(failure)
}

/// The title's status: [`status`]'s, or a stopped flight's failure in its place.
pub fn title_status(status: &'static str, stopped: Option<&str>) -> Cow<'static, str> {
    match stopped {
        Some(failure) => Cow::Owned(format!(" - Stopped: {failure}")),
        None => Cow::Borrowed(status),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

/// Today at 23:00 UTC: late afternoon in the Mountain West, the sun low in the south-west.
pub fn evening_utc() -> f64 {
    afternoon_utc() + 3.0 * 3_600_000.0
}

/// Today at 05:00 UTC: late evening in the Mountain West, well after dark.
pub fn night_utc() -> f64 {
    afternoon_utc() - 15.0 * 3_600_000.0
}

/// The sun this far under the horizon at dusk (`--dusk`): civil twilight, the western sky still
/// bright, the street lights on (they come on between 2 and 4.5 degrees under). An estimate.
pub const DUSK_SUN_DEG: f64 = 4.0;

/// Today's dusk at `airport`: the first minute after its local noon (by longitude) that the sun
/// stands `DUSK_SUN_DEG` under its horizon, in milliseconds since 1970. The fixed capture times
/// suit the Mountain West: 23:00 UTC, `--evening`, is a low sun at KJAC but an hour and three
/// quarters past sunset at KBOS in late November.
pub fn dusk_utc(airport: &Airport) -> f64 {
    const DAY_MS: f64 = 86_400_000.0;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64);
    sun_time(airport.lat, airport.lon, (now / DAY_MS).floor() * DAY_MS, -DUSK_SUN_DEG)
}

/// The first minute after local noon at `lat`, `lon` (by longitude) on the day starting at
/// `day_ms` that the sun stands under `elevation_deg`, in milliseconds since 1970; six hours after
/// noon if it never does.
pub fn sun_time(lat: f64, lon: f64, day_ms: f64, elevation_deg: f64) -> f64 {
    const MINUTE_MS: f64 = 60_000.0;
    let noon = day_ms + (12.0 - lon.to_degrees() / 15.0) * 3_600_000.0;
    let [_, _, down] = vfs_core::geodesy::ned_basis(lat, lon);
    let under = elevation_deg.to_radians().sin();
    let elevation = |t: f64| {
        let sun = crate::sun::direction_ecef(t);
        -(sun[0] * down[0] + sun[1] * down[1] + sun[2] * down[2])
    };
    (0..=24 * 60)
        .map(|m| noon + f64::from(m) * MINUTE_MS)
        .find(|&t| elevation(t) < under)
        .unwrap_or(noon + 6.0 * 3_600_000.0)
}

/// Today at 20:00 UTC, early afternoon in the mountain west, in milliseconds since 1970.
pub fn afternoon_utc() -> f64 {
    const DAY_MS: f64 = 86_400_000.0;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64);
    (now / DAY_MS).floor() * DAY_MS + 20.0 * 3_600_000.0
}

/// A still flight, for the bench: the trainer started at `start` over `surface` in `weather` at
/// `utc`, its engine running, flown `seconds` under the controls `controls` makes of the trim it
/// settles on, then stopped. A start without airspeed is on the ground, where there is no trim to
/// find: it starts running as it stands, its controls neutral. The same start over the same
/// surface gives the same state, bit for bit. Fails if the flight paused for ground that had not
/// arrived.
pub fn flown(
    surface: Arc<SurfaceSnapshot>,
    start: &InitialCondition,
    weather: Weather,
    utc: f64,
    seconds: f64,
    controls: impl FnOnce(Controls, &AircraftDefinition) -> Controls,
) -> Result<(SimulationSnapshot, AircraftDefinition)> {
    let environment =
        EnvironmentSnapshot { terrain: surface, weather, utc, turbulence_seed: TURBULENCE_SEED };
    let aircraft = trainer_with_systems();
    let running = SystemsInitialCondition::Running;
    let mut engine = if start.airspeed > 0.0 {
        SimulationEngine::new_with_systems(environment, start, aircraft.clone(), running)?
    } else {
        let (state, neutral) =
            vfs_sim::trim::create_state_with_systems(&aircraft, &environment, start, 0.0, running)?;
        SimulationEngine::from_state(environment, state, neutral, aircraft.clone())?
    };
    engine.paused = false;
    engine.set_controls(controls(engine.controls, &aircraft))?;
    let mut snapshot = engine.snapshot()?;
    for _ in 0..(seconds / PHYSICS_DT).round() as u32 {
        snapshot = engine.step()?;
    }
    ensure!(!snapshot.paused, "the flight stopped: {:?}", engine.pause_reason);
    Ok((snapshot, aircraft))
}

pub struct Flight {
    shared: Arc<Shared>,
    commands: Sender<Message>,
    thread: Option<JoinHandle<()>>,
    /// Controls the trim settled on, for the input to start from.
    pub trimmed: Controls,
    pub aircraft: AircraftDefinition,
}

impl Flight {
    /// Starts flying `model`'s aircraft at `start` over the current surface: trimmed with its
    /// engine running, or stopped cold and dark, as `condition` says.
    pub fn start(
        terrain: Arc<WorldTerrain>,
        start: &InitialCondition,
        condition: SystemsInitialCondition,
        weather: Weather,
        utc: f64,
        model: Model,
    ) -> Result<Self> {
        let surface = terrain.snapshot();
        let environment =
            EnvironmentSnapshot { terrain: surface.clone(), weather, utc, turbulence_seed: TURBULENCE_SEED };
        let (engine, aircraft) = engine(environment, start, condition, model)?;
        let trimmed = engine.controls;
        let shared = Arc::new(Shared::default());
        *lock(&shared.controls) = trimmed;
        *lock(&shared.latest) = Some((engine.snapshot()?, engine.pause_reason.clone()));
        let (commands, received) = channel();
        let thread = {
            let shared = shared.clone();
            std::thread::Builder::new().name("vectorfs-sim".to_owned()).spawn(move || {
                // A panic would otherwise end the thread silently and leave the window showing a
                // frozen flight. The crash report is written by the panic hook.
                let flown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    fly(engine, &terrain, surface, &shared, &received)
                }));
                let failure = match flown {
                    Ok(Ok(())) => None,
                    Ok(Err(error)) => Some(format!("{error:#}")),
                    Err(payload) => Some(format!(
                        "the simulation thread panicked: {}",
                        crate::crash::message(payload.as_ref())
                    )),
                };
                if let Some(failure) = failure {
                    *lock(&shared.failure) = Some(failure);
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
        let _ = self.commands.send(Message::Command(command));
    }

    /// Stops the flight between ticks and returns once it has stopped. Until `thaw` it neither
    /// steps nor takes terrain published after this returns, so it carries on exactly as it was.
    pub fn freeze(&self) {
        let (reply, frozen) = channel();
        if self.commands.send(Message::Freeze(reply)).is_ok() {
            // An error means the thread has gone, which is as still as frozen.
            let _ = frozen.recv();
        }
    }

    pub fn thaw(&self) {
        let _ = self.commands.send(Message::Thaw);
    }

    /// Replays everything flown since the flight was released, on the simulation thread, and
    /// checks it ends in the live flight's exact state. Returns how many ticks were replayed.
    pub fn replays_exactly(&self) -> Result<u32> {
        const REPLAY_LIMIT: Duration = Duration::from_secs(90);
        let (reply, recorded) = channel();
        self.send(Command::Record(reply));
        let recording = recorded.recv_timeout(Duration::from_secs(10))?.map_err(anyhow::Error::msg)?;
        let live = self.snapshot().context("no snapshot")?;
        let ticks = recording.header.ticks;
        self.send(Command::Replay(Box::new(recording)));
        self.set_held(false);
        let started = Instant::now();
        // The replay holds the flight again when it ends, however it ends.
        while !self.held() {
            ensure!(started.elapsed() < REPLAY_LIMIT, "replay unfinished: {:?}", self.notice());
            std::thread::sleep(Duration::from_millis(50));
        }
        let replayed = self.snapshot().context("no snapshot")?;
        let bits = |s: &SimulationSnapshot| vfs_sim::dynamics::pack(&s.state).map(f64::to_bits);
        ensure!(bits(&replayed) == bits(&live), "replay of {ticks} ticks diverged: {:?}", self.notice());
        Ok(ticks)
    }

    /// The last refused command, or how a replay is going.
    pub fn notice(&self) -> Option<String> {
        lock(&self.shared.notice).clone()
    }

    /// Controls to take over from, once, after a replay finishes, with the systems commands the
    /// replay flew filled in.
    pub fn take_over(&self) -> Option<Controls> {
        lock(&self.shared.takeover).take().map(|controls| canonical(controls, &self.aircraft))
    }

    pub fn snapshot(&self) -> Option<SimulationSnapshot> {
        lock(&self.shared.latest).as_ref().map(|(snapshot, _)| snapshot.clone())
    }

    /// The latest snapshot with the engine's pause reason as that tick left it.
    pub fn published(&self) -> Option<(SimulationSnapshot, Option<PauseReason>)> {
        lock(&self.shared.latest).clone()
    }

    /// Why the autopilot takes no line to follow, if it doesn't.
    pub fn no_lines(&self) -> Option<&'static str> {
        *lock(&self.shared.no_lines)
    }

    /// The autopilot's law it's on.
    pub fn law(&self) -> Law {
        Law::numbered(self.shared.law.load(Ordering::Acquire)).unwrap_or_default()
    }

    /// The flight's failed ground solves so far.
    pub fn ground(&self) -> GroundRecord {
        *lock(&self.shared.ground)
    }

    /// Holds the simulation still, or lets it run.
    pub fn set_held(&self, held: bool) {
        self.shared.held.store(held, Ordering::Release);
    }

    /// Lets a flight held for terrain go, recording from here on.
    pub fn release(&self) {
        self.send(Command::Begin);
        self.set_held(false);
    }

    pub fn held(&self) -> bool {
        self.shared.held.load(Ordering::Acquire)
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

/// Gives the autopilot the command that `next` makes of the one it has and the last tick's snapshot,
/// which is how the engine stands between ticks. It doesn't switch on below 70 kt.
fn autopiloted(
    engine: &mut SimulationEngine,
    shared: &Shared,
    next: impl FnOnce(AutopilotCommand, &SimulationSnapshot) -> AutopilotCommand,
) -> Result<(), SimError> {
    let latest = lock(&shared.latest);
    let (snapshot, _) =
        latest.as_ref().ok_or(SimError::InvalidInput("an autopilot command before a tick"))?;
    let next = next(engine.ap, snapshot);
    if crate::autopilot::too_slow(&engine.ap, &next, snapshot) {
        return Err(SimError::InvalidInput("the autopilot switched on below 70 kt"));
    }
    // The simulation's tick would fail on it.
    if next.guide.is_some() && !engine.autopilot.law().follows() {
        return Err(SimError::InvalidInput("NAV or APR on the older altitude hold"));
    }
    engine.ap = checked_autopilot(&next)?;
    Ok(())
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
        // A replay flies what its recording holds, and would end elsewhere with this.
        Command::Autopilot(_) | Command::Press(_) if replay.is_some() => {
            Some(SimError::InvalidInput("autopilot command during a replay"))
        }
        Command::Autopilot(edit) => autopiloted(engine, shared, |ap, snapshot| edit.on(ap, snapshot)).err(),
        Command::Press(press) => autopiloted(engine, shared, |ap, snapshot| press.on(ap, snapshot)).err(),
        Command::Record(reply) => {
            let _ = reply.send(engine.recording().map_err(|error| error.to_string()));
            None
        }
        Command::Replay(recording) => {
            shared.waited.store(0, Ordering::Relaxed);
            engine.begin_replay(*recording).map(|session| *replay = Some(session)).err()
        }
        Command::Begin => engine.reset(engine.state.clone(), engine.controls).err(),
    };
    *lock(&shared.notice) = refused.map(|error| error.to_string());
}

/// The tile a replay would wait for without end: it's here and isn't as the recording has it.
/// Where the runways or the pavement differ too, that's said after a minute with every tile here,
/// which `waited` counts. The minute is a safeguard: the window puts an airport's own pavement in
/// only while a flight is held before its start, so nothing should bring it to a waiting replay.
fn changed(missing: &[TerrainReference], surface: &SurfaceSnapshot, waited: &AtomicU32) -> Option<String> {
    const PATIENCE: u32 = (60.0 / PHYSICS_DT) as u32;
    let here = |r: &&TerrainReference| surface.replay_identity(r.latitude, r.longitude).is_some();
    let here: Vec<_> = missing.iter().filter(here).collect();
    let ticks = if here.len() == missing.len() {
        waited.fetch_add(1, Ordering::Relaxed)
    } else {
        waited.store(0, Ordering::Relaxed);
        0
    };
    let tile = here.iter().find(|r| r.patch_hash == surface.patch_hash());
    tile.or_else(|| here.first().filter(|_| ticks >= PATIENCE)).map(|r| r.tile_key.clone())
}

/// Plays one recorded tick. Returns the snapshot and whether the replay is over: once the
/// recording ends or turns out invalid, the caller holds the flight after publishing it.
fn play(
    engine: &mut SimulationEngine,
    replay: &mut Option<ReplaySession>,
    surface: &SurfaceSnapshot,
    shared: &Shared,
) -> Result<(SimulationSnapshot, bool)> {
    let Some(session) = replay else { return Ok((engine.snapshot()?, false)) };
    let progress = match session.advance(engine, 1) {
        Ok(ReplayProgress::WaitingForTerrain { tick, missing }) => {
            match changed(&missing, surface, &shared.waited) {
                Some(tile_key) => Err(SimError::RecordingTerrainChanged { tick, tile_key }),
                None => Ok(ReplayProgress::WaitingForTerrain { tick, missing }),
            }
        }
        progress => {
            shared.waited.store(0, Ordering::Relaxed);
            progress
        }
    };
    let (mut notice, finished) = match &progress {
        Ok(ReplayProgress::Advanced { tick, .. }) => (format!("Replaying tick {tick}"), false),
        Ok(ReplayProgress::WaitingForTerrain { tick, missing }) => {
            (format!("Replay waiting for {} terrain tiles at tick {tick}", missing.len()), false)
        }
        Ok(ReplayProgress::Complete(_)) => ("Replay finished; Space resumes from here".to_owned(), true),
        Err(error) => (format!("Replay stopped: {error}"), true),
    };
    if finished {
        // What's flown on from here goes into one recording with what was replayed, on its law.
        let law = engine.autopilot.law();
        if law.number() < FLOWN.number() {
            notice += match law {
                Law::KeptAngle => ". This flight keeps the older altitude hold",
                Law::FollowedAngle | Law::SlowestSpeed => ". This flight keeps the older speed hold",
            };
        }
        *replay = None;
        *lock(&shared.takeover) = Some(engine.controls);
    }
    *lock(&shared.notice) = Some(notice);
    Ok((engine.snapshot()?, finished))
}

/// Before a live tick, whether the engine may step: a terrain pause holds while the ground
/// under the aircraft isn't ready and a crash holds; any other pause, a failed ground solve
/// among them, is cleared, so the tick is tried again (m7-adapter-step6.md, B). A failed tick
/// committed nothing, so a retry can't make anything worse, and a changed input can let it solve.
fn resume(engine: &mut SimulationEngine, surface: &SurfaceSnapshot) -> Result<()> {
    if engine.paused && !engine.state.crashed {
        let waiting = matches!(engine.pause_reason, Some(PauseReason::TerrainUnavailable { .. }));
        let at = engine.snapshot()?.sensors.location;
        engine.paused = waiting && !surface.ready(at.lat, at.lon);
    }
    Ok(())
}

/// One tick of the simulation thread, without its clock: held, a replay's tick, or the pause
/// decision and a live tick under the window's controls, then published.
fn tick(
    engine: &mut SimulationEngine,
    replay: &mut Option<ReplaySession>,
    surface: &SurfaceSnapshot,
    shared: &Shared,
) -> Result<()> {
    let (snapshot, finished) = if shared.held.load(Ordering::Acquire) {
        engine.paused = true;
        (engine.step()?, false)
    } else if replay.is_some() {
        play(engine, replay, surface, shared)?
    } else {
        resume(engine, surface)?;
        engine.set_controls(*lock(&shared.controls))?;
        #[cfg(test)]
        injected(shared)?;
        (engine.step()?, false)
    };
    *lock(&shared.no_lines) = no_lines(engine, replay.is_some());
    shared.law.store(engine.autopilot.law().number(), Ordering::Release);
    publish(engine, snapshot, finished, shared);
    Ok(())
}

/// Why `engine`'s autopilot takes no line to follow, if it doesn't.
fn no_lines(engine: &SimulationEngine, replaying: bool) -> Option<&'static str> {
    if replaying {
        return Some("it's a replay");
    }
    vfs_sim::guide::not_offered(&engine.aircraft, engine.autopilot.law())
}

/// The tests' fault, if it's due: before the live tick's step, so the tick commits nothing, as a
/// failed step commits nothing.
#[cfg(test)]
fn injected(shared: &Shared) -> Result<()> {
    let published = lock(&shared.latest).as_ref().map_or(0, |(snapshot, _)| snapshot.sequence);
    match *lock(&shared.fault) {
        Some((after, Fault::Error)) if published >= after => anyhow::bail!("injected tick failure"),
        Some((after, Fault::Panic)) if published >= after => panic!("injected tick panic"),
        _ => Ok(()),
    }
}

/// Publishes a tick's snapshot with the engine's pause reason as the tick left it, notes a
/// failed ground solve in the flight's record, and holds a finished replay.
fn publish(engine: &SimulationEngine, snapshot: SimulationSnapshot, finished: bool, shared: &Shared) {
    let pause = engine.pause_reason.clone();
    lock(&shared.ground).note(pause.as_ref());
    *lock(&shared.latest) = Some((snapshot, pause));
    // Held only once the replay's last state is published: a reader that sees the hold reads
    // that state, never the tick before it.
    if finished {
        shared.held.store(true, Ordering::Release);
    }
}

/// Steps in real time until told to stop. Resumes by itself once missing terrain arrives.
fn fly(
    mut engine: SimulationEngine,
    terrain: &WorldTerrain,
    mut surface: Arc<SurfaceSnapshot>,
    shared: &Shared,
    messages: &Receiver<Message>,
) -> Result<()> {
    let period = Duration::from_secs_f64(PHYSICS_DT);
    let mut next = Instant::now();
    let mut replay = None;
    let mut frozen = false;
    while !shared.stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        let mut ticks = 0;
        while next <= now && ticks < MAX_CATCH_UP {
            if !frozen {
                let newest = terrain.snapshot();
                if !Arc::ptr_eq(&newest, &surface) {
                    surface = newest;
                    engine.publish_terrain_snapshot(surface.clone());
                }
            }
            for message in messages.try_iter() {
                match message {
                    Message::Command(command) => apply(&mut engine, &mut replay, shared, command),
                    Message::Freeze(reply) => {
                        frozen = true;
                        let _ = reply.send(());
                    }
                    Message::Thaw => frozen = false,
                }
            }
            next += period;
            ticks += 1;
            if frozen {
                continue;
            }
            if let Err(error) = tick(&mut engine, &mut replay, &surface, shared) {
                *lock(&shared.failure) = Some(format!("{error:#}"));
                stopped(&engine, shared, messages);
                return Ok(());
            }
        }
        if ticks == MAX_CATCH_UP {
            next = Instant::now() + period;
        }
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    Ok(())
}

/// After a tick failed: steps no more, but answers the window until the flight is dropped
/// (m8-stopped-flight.md). A freeze is answered, so a move to another airport doesn't wait for
/// it, and a recording is the flight up to its last committed tick, since a failed step commits
/// nothing. Every other command is dropped. The last published snapshot stays published.
fn stopped(engine: &SimulationEngine, shared: &Shared, messages: &Receiver<Message>) {
    let period = Duration::from_secs_f64(PHYSICS_DT);
    while !shared.stop.load(Ordering::Relaxed) {
        match messages.recv_timeout(period) {
            Ok(Message::Command(Command::Record(reply))) => {
                let _ = reply.send(engine.recording().map_err(|error| error.to_string()));
            }
            Ok(Message::Freeze(reply)) => {
                let _ = reply.send(());
            }
            Ok(Message::Command(_) | Message::Thaw) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_core::math::DEG;
    use vfs_core::types::TerrainSurface;
    use vfs_world::geoid::Geoid;
    use vfs_world::tiles::{CONTACT_ZOOM, TILE_SIZE, TerrainTile, TileKey};

    const LAT: f64 = 43.6 * DEG;
    const LON: f64 = -110.7 * DEG;
    const UTC: f64 = 1_793_545_200_000.0;

    /// Level ground `height` metres up, over the contact tiles around the test point.
    fn level(height: f32) -> SurfaceSnapshot {
        level_around(height, 1)
    }

    /// Level ground `reach` contact tiles each way from the one under `LAT`, `LON`.
    fn level_around(height: f32, reach: i32) -> SurfaceSnapshot {
        level_at(LAT, LON, height, reach)
    }

    /// The same around `lat`, `lon`.
    fn level_at(lat: f64, lon: f64, height: f32, reach: i32) -> SurfaceSnapshot {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(path).expect("geoid file")).expect("geoid");
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        let centre = TileKey::at(lat, lon, CONTACT_ZOOM).expect("tile");
        for (dx, dy) in (-reach..=reach).flat_map(|dx| (-reach..=reach).map(move |dy| (dx, dy))) {
            let key = TileKey::new(
                CONTACT_ZOOM,
                centre.x.wrapping_add_signed(dx),
                centre.y.wrapping_add_signed(dy),
            )
            .expect("tile");
            let heights = vec![height; TILE_SIZE * TILE_SIZE];
            surface
                .insert_tile(Arc::new(TerrainTile::from_heights(key, heights).expect("heights")))
                .expect("insert");
        }
        surface
    }

    /// Gate 7 of docs/design/m8-below-sea-level.md: beside Amsterdam's first runway, 3 m under the sea's
    /// level, full brakes hold full power for 10 s within 1 m, on both of the app's models. On the canal
    /// round the polder they don't, so the ground decides it.
    #[test]
    fn on_dry_ground_below_the_sea_full_brakes_hold_full_power() {
        use vfs_core::math::{norm, sub};
        use vfs_world::airports::{find_airport, metres_per_radian};
        let runway = &find_airport("EHAM").expect("EHAM").runways[0];
        let [north, east] = metres_per_radian(runway.lat);
        let middle = [(runway.lat + runway.end_lat) / 2.0, (runway.lon + runway.end_lon) / 2.0];
        let field = [
            middle[0] - 200.0 * runway.heading.sin() / north,
            middle[1] + 200.0 * runway.heading.cos() / east,
        ];
        let canal = [52.326_67_f64, 4.817_53].map(f64::to_radians);
        let crept = |model: Model, at: [f64; 2]| {
            let surface = Arc::new(level_at(at[0], at[1], -3.0, 1));
            let start = parked_at(at[0], at[1], 0.0, &surface, &model.aircraft()).expect("parked");
            let (mut engine, _) =
                engine(environment(&surface), &start, SystemsInitialCondition::Running, model)
                    .expect("engine");
            let from = engine.state.position;
            engine.controls.systems.as_mut().expect("systems").parking_brake = false;
            engine.controls =
                Controls { throttle: 1.0, brake_left: 1.0, brake_right: 1.0, ..engine.controls };
            for _ in 0..ticks(10.0) {
                assert!(!engine.step().expect("step").paused);
            }
            norm(sub(engine.state.position, from))
        };
        for model in [Model::Systems, Model::M7GroundWind] {
            let metres = crept(model, field);
            println!("{model:?}: {metres:.2} m");
            assert!(metres <= 1.0, "{model:?} crept {metres} m");
        }
        let afloat = crept(Model::Systems, canal);
        println!("on the canal: {afloat:.1} m");
        assert!(afloat > 10.0, "{afloat} m on the canal");
    }

    fn wait_for(flight: &Flight, sequence: u64) -> SimulationSnapshot {
        let started = Instant::now();
        loop {
            let snapshot = flight.snapshot().expect("snapshot");
            if snapshot.sequence >= sequence {
                return snapshot;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "stuck at {}", snapshot.sequence);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The environment `Flight::start` builds over `surface`.
    fn environment(surface: &Arc<SurfaceSnapshot>) -> EnvironmentSnapshot {
        EnvironmentSnapshot {
            terrain: surface.clone(),
            weather: Weather::default(),
            utc: UTC,
            turbulence_seed: TURBULENCE_SEED,
        }
    }

    fn ticks(seconds: f64) -> usize {
        (seconds / PHYSICS_DT).round() as usize
    }

    /// Ticks `n` times as the simulation thread does, without its clock, and returns each
    /// published snapshot with its pause reason.
    fn ticked(
        engine: &mut SimulationEngine,
        surface: &SurfaceSnapshot,
        shared: &Shared,
        n: usize,
    ) -> Vec<(SimulationSnapshot, Option<PauseReason>)> {
        (0..n)
            .map(|_| {
                tick(engine, &mut None, surface, shared).expect("tick");
                lock(&shared.latest).clone().expect("published")
            })
            .collect()
    }

    /// The window's cold runway start with `model`'s aircraft on the level surface, released as
    /// the window releases it (`Command::Begin`, recording from here). Its engine is started
    /// through the systems as `parked_cold_and_dark_the_cockpit_s_controls_start_the_engine_and_it_idles`
    /// starts it: on full brakes, the key held at START for 5 s, by when it has caught, then let
    /// go. Then it idles `idle` seconds. Returns the engine, its aircraft, the shared state and
    /// every tick flown.
    fn started_cold(
        model: Model,
        surface: &Arc<SurfaceSnapshot>,
        idle: f64,
    ) -> (SimulationEngine, AircraftDefinition, Shared, Vec<(SimulationSnapshot, Option<PauseReason>)>) {
        started_cold_at(model, surface, [LAT, LON, 0.0], idle)
    }

    /// `started_cold` parked at `at`: latitude, longitude and heading, radians.
    fn started_cold_at(
        model: Model,
        surface: &Arc<SurfaceSnapshot>,
        at: [f64; 3],
        idle: f64,
    ) -> (SimulationEngine, AircraftDefinition, Shared, Vec<(SimulationSnapshot, Option<PauseReason>)>) {
        use vfs_input::{Channel, Input};
        let start = parked_at(at[0], at[1], at[2], surface, &model.aircraft()).expect("parked");
        let (mut engine, aircraft) =
            engine(environment(surface), &start, SystemsInitialCondition::ColdAndDark, model)
                .expect("engine");
        let shared = Shared::default();
        apply(&mut engine, &mut None, &shared, Command::Begin);
        assert_eq!(*lock(&shared.notice), None);
        let mut input = Input::default();
        input.set_base(engine.controls);
        for (channel, value) in [
            (Channel::BrakeLeft, 1.0),
            (Channel::BrakeRight, 1.0),
            (Channel::MasterBattery, 1.0),
            (Channel::MasterAlternator, 1.0),
            (Channel::FuelValve, 1.0),
            (Channel::Mixture, 1.0),
            (Channel::Throttle, 0.1),
            (Channel::Magnetos, 4.0),
        ] {
            input.hold(channel, value);
        }
        *lock(&shared.controls) = input.poll(0.0, None);
        let mut flown = ticked(&mut engine, surface, &shared, ticks(5.0));
        let cranked = &flown.last().expect("cranked").0;
        assert!(cranked.systems.as_ref().expect("systems").engine.combusting, "caught within 5 s");
        input.let_go(Channel::Magnetos);
        *lock(&shared.controls) = input.poll(0.0, None);
        flown.extend(ticked(&mut engine, surface, &shared, ticks(idle)));
        (engine, aircraft, shared, flown)
    }

    /// What the dev panel's Record button gets: `Command::Record`'s reply.
    fn recorded(engine: &mut SimulationEngine, shared: &Shared) -> Recording {
        let (reply, received) = channel();
        apply(engine, &mut None, shared, Command::Record(reply));
        received.recv().expect("reply").expect("recording")
    }

    /// The accepted ground memory, if the state has one.
    fn memory(snapshot: &SimulationSnapshot) -> Option<&vfs_core::flight_model::GroundHandlingState> {
        snapshot.state.flight_model.as_ref().and_then(|m| m.ground.as_ref())
    }

    /// Gate 2, D1 (m7-adapter-step6.md): the installation's cold runway start, its engine
    /// started through the systems, idles a minute on full brakes without a pause, and stands
    /// still through the last 30 s: the CG within 0.02 m of where it was and under 0.001 m/s,
    /// and every tire and brake stuck at the end (the brakes are the mains').
    #[test]
    fn m7_s_cold_runway_start_idles_a_minute_on_full_brakes_and_stands_still() {
        use vfs_core::math::{norm, sub};
        let surface = Arc::new(level(2000.0));
        let (_, aircraft, _, flown) = started_cold(Model::M7Ground, &surface, 60.0);
        assert_eq!(model_label(&aircraft), " - M7 ground");
        for (i, (snapshot, pause)) in flown.iter().enumerate() {
            assert!(!snapshot.paused && pause.is_none(), "tick {}: {pause:?}", i + 1);
        }
        let still = &flown[flown.len() - ticks(30.0)..];
        let from = still[0].0.state.position;
        let drift = still.iter().map(|(s, _)| norm(sub(s.state.position, from))).fold(0.0, f64::max);
        let speed = still.iter().map(|(s, _)| norm(s.state.velocity)).fold(0.0, f64::max);
        eprintln!("D1: {} ticks, last 30 s: drift {drift:.3e} m, speed {speed:.3e} m/s", flown.len());
        assert!(drift <= 0.02 && speed <= 0.001, "drift {drift} m, speed {speed} m/s");
        let last = &flown.last().expect("flown").0;
        let systems = last.systems.as_ref().expect("systems");
        assert!(
            systems.engine.combusting && systems.engine.rpm > 600.0,
            "idling: {} rpm",
            systems.engine.rpm
        );
        let memory = memory(last).expect("ground memory");
        assert_eq!(memory.wheels.len(), aircraft.gear.len());
        // Every tire sticks, and every brake holds: the mains'. The nose wheel has none.
        let braked = |i: usize| aircraft.gear[i].brake_torque > 0.0;
        assert_eq!((0..3).filter(|&i| braked(i)).count(), 2);
        assert!(memory.wheels.iter().all(|w| w.tire_sticking), "{memory:?}");
        assert!(memory.wheels.iter().enumerate().all(|(i, w)| w.brake_holding || !braked(i)), "{memory:?}");
    }

    /// Gate 2, D2: 30 s of that start, recorded as the window records it (`Command::Record`),
    /// saved and loaded with the installation as the dev panel does, replays through `play`
    /// with every tick's state identical, the ground memory included (the Debug form of an f64
    /// is its exact value). The same bytes are refused with the systems trainer, and the systems
    /// trainer's v3 recording is refused with the installation.
    #[test]
    fn m7_s_cold_start_replays_through_the_window_s_recording_tick_for_tick() {
        let surface = Arc::new(level(2000.0));
        let (mut engine, aircraft, shared, mut flown) = started_cold(Model::M7Ground, &surface, 0.0);
        flown.extend(ticked(&mut engine, &surface, &shared, ticks(30.0) - flown.len()));
        let bytes = recorded(&mut engine, &shared).to_bytes().expect("bytes");
        assert!(
            Recording::from_bytes(&bytes, &trainer_with_systems()).is_err(),
            "refused with the systems trainer"
        );
        let loaded = Recording::from_bytes(&bytes, &aircraft).expect("loads with the installation");
        assert_eq!((loaded.header.version, loaded.header.ticks as usize), (4, flown.len()));
        let mut replay = None;
        apply(&mut engine, &mut replay, &shared, Command::Replay(Box::new(loaded)));
        assert!(replay.is_some(), "{:?}", lock(&shared.notice));
        // The last recorded tick finishes the replay and holds the flight.
        let mut replayed = Vec::new();
        while !shared.held.load(Ordering::Acquire) {
            assert!(replayed.len() < flown.len(), "the replay runs on");
            tick(&mut engine, &mut replay, &surface, &shared).expect("replayed tick");
            replayed.push(lock(&shared.latest).clone().expect("published").0);
        }
        let state = |s: &SimulationSnapshot| format!("{:?}", s.state);
        assert_eq!(replayed.len(), flown.len(), "every tick");
        for (i, ((live, _), again)) in flown.iter().zip(&replayed).enumerate() {
            assert!(memory(live).is_some(), "tick {} has its ground memory", i + 1);
            assert_eq!(state(live), state(again), "tick {}", i + 1);
        }

        let (mut legacy, systems, legacy_shared, _) = started_cold(Model::Systems, &surface, 0.0);
        let v3 = recorded(&mut legacy, &legacy_shared);
        assert_eq!(v3.header.version, 3);
        let v3 = v3.to_bytes().expect("bytes");
        assert!(Recording::from_bytes(&v3, &systems).is_ok());
        assert!(
            Recording::from_bytes(&v3, &aircraft).is_err(),
            "a v3 recording is refused with the installation"
        );
    }

    /// Gate 2, D3: the approach start with the switch builds with the systems trainer's trim, bit
    /// for bit, and flies a minute through `tick` without a contact tick, its legacy view the
    /// systems trainer's flight at every tick.
    #[test]
    fn m7_s_approach_start_flies_the_systems_trainer_s_minute_bit_for_bit() {
        use vfs_core::types::SimulationState;
        // Three tiles each way: a minute at 85 kt stays over the level ground.
        let surface = Arc::new(level_around(2000.0, 3));
        let start = InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: 2600.0,
            airspeed: 85.0 * KNOT,
            ..InitialCondition::default()
        };
        let fly = |model: Model| {
            let (mut engine, _) =
                engine(environment(&surface), &start, SystemsInitialCondition::Running, model)
                    .expect("engine");
            let shared = Shared::default();
            *lock(&shared.controls) = engine.controls;
            let trimmed = engine.controls;
            (trimmed, ticked(&mut engine, &surface, &shared, ticks(60.0)))
        };
        let (trim, legacy) = fly(Model::Systems);
        let (m7_trim, m7) = fly(Model::M7Ground);
        assert_eq!(format!("{m7_trim:?}"), format!("{trim:?}"), "the trim, bit for bit");
        let view = |s: &SimulationSnapshot| {
            format!("{:?}", SimulationState { flight_model: None, ..s.state.clone() })
        };
        for (i, ((a, pause), (b, _))) in m7.iter().zip(&legacy).enumerate() {
            assert!(!a.state.contact_mode && !a.paused && pause.is_none(), "tick {}: {pause:?}", i + 1);
            assert_eq!(view(a), view(b), "tick {}", i + 1);
        }
        assert_eq!(m7.len(), ticks(60.0));
    }

    /// Gate 2, D4: the pause decision. A terrain pause holds while the ground isn't ready and
    /// lifts when it is; a crash stays; a failed ground solve, set as the engine leaves one, is
    /// retried the next tick, which solves, and the flight runs on with the failure and its
    /// count still recorded. Each reason's title wording and the Ground section's line.
    #[test]
    fn the_pause_decision_waits_for_terrain_keeps_a_crash_and_retries_a_failed_ground_solve() {
        let surface = Arc::new(level(2000.0));
        let aircraft = trainer_m7_ground();
        let start = parked_at(LAT, LON, 0.0, &surface, &aircraft).expect("parked");
        let (mut engine, aircraft) =
            engine(environment(&surface), &start, SystemsInitialCondition::ColdAndDark, Model::M7Ground)
                .expect("engine");
        let shared = Shared::default();
        *lock(&shared.controls) = engine.controls;
        ticked(&mut engine, &surface, &shared, 1);
        let wording = |engine: &SimulationEngine| {
            let snapshot = engine.snapshot().expect("snapshot");
            status(false, false, &snapshot, engine.pause_reason.as_ref())
        };

        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let bare = SurfaceSnapshot::new(Arc::new(
            Geoid::parse_pgm(&std::fs::read(path).expect("geoid")).expect("geoid"),
        ));
        engine.paused = true;
        engine.pause_reason = Some(PauseReason::TerrainUnavailable { tile_key: "14/0/0".to_owned() });
        assert_eq!(wording(&engine), " - waiting for terrain");
        resume(&mut engine, &bare).expect("resume");
        assert!(engine.paused, "held while the ground isn't ready");
        resume(&mut engine, &surface).expect("resume");
        assert!(!engine.paused, "lifted once it is");

        engine.paused = true;
        engine.pause_reason = Some(PauseReason::Crashed);
        engine.state.crashed = true;
        assert_eq!(wording(&engine), " - crashed");
        resume(&mut engine, &surface).expect("resume");
        assert!(engine.paused, "a crash stays");
        engine.state.crashed = false;

        // A failed tick, as the engine leaves one: paused with its reason, the state untouched.
        // The engine numbers a failure by the ticks committed before it.
        let failed = engine.ticks();
        let reason = GroundSolveFailure::NotConverged { residual_mps: 2.5e-6 };
        let state = format!("{:?}", engine.state);
        engine.paused = true;
        engine.pause_reason = Some(PauseReason::GroundSolveFailed { tick: failed, substep: 3, reason });
        // Published, then retried and failing again at the same tick: one failed tick.
        for _ in 0..2 {
            let snapshot = engine.snapshot().expect("snapshot");
            publish(&engine, snapshot, false, &shared);
        }
        let (snapshot, pause) = lock(&shared.latest).clone().expect("published");
        assert_eq!(status(false, false, &snapshot, pause.as_ref()), " - ground solve failed");
        let record = *lock(&shared.ground);
        assert_eq!((record.last, record.failed_ticks), (Some((failed, 3, reason)), 1));
        let line = format!("Last failed ground solve: tick {failed}, substep 3: {reason}");
        let lines = crate::dev::ground_lines(&snapshot, &aircraft, &record).expect("the Ground section");
        assert!(lines.contains(&line) && lines.contains(&"Failed ticks: 1".to_owned()), "{lines:#?}");

        // The next tick retries it, and it solves: the flight runs, the record keeps the failure.
        ticked(&mut engine, &surface, &shared, 1);
        assert_eq!(engine.ticks(), failed + 1, "the failed tick, committed by its retry");
        assert_ne!(format!("{:?}", engine.state), state);
        let (snapshot, pause) = lock(&shared.latest).clone().expect("published");
        assert!(!snapshot.paused && pause.is_none(), "{pause:?}");
        assert_eq!(status(false, false, &snapshot, pause.as_ref()), "");
        let record = *lock(&shared.ground);
        assert_eq!((record.last, record.failed_ticks), (Some((failed, 3, reason)), 1));
        let lines = crate::dev::ground_lines(&snapshot, &aircraft, &record).expect("the Ground section");
        assert!(lines.contains(&line) && lines.contains(&"Failed ticks: 1".to_owned()), "{lines:#?}");

        // A later failure is another failed tick; the systems trainer has no Ground section.
        engine.paused = true;
        engine.pause_reason = Some(PauseReason::GroundSolveFailed {
            tick: failed + 1,
            substep: 0,
            reason: GroundSolveFailure::SingularBlock,
        });
        publish(&engine, engine.snapshot().expect("snapshot"), false, &shared);
        assert_eq!(lock(&shared.ground).failed_ticks, 2);
        assert!(crate::dev::ground_lines(&snapshot, &trainer_with_systems(), &record).is_none());
        assert_eq!(status(true, true, &snapshot, None), " - loading terrain");
        assert_eq!(status(false, true, &snapshot, None), " - paused");
    }

    /// Gate 2, D5: `--m7-ground` flies the installation and the title ends " - M7 ground"; without
    /// it the systems trainer flies and the title is today's.
    #[test]
    fn the_title_ends_m7_ground_with_the_switch_and_is_unchanged_without_it() {
        let args = |words: &[&str]| {
            crate::Start::from_args(
                &words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>(),
                &crate::locations::Install::Checkout,
            )
        };
        assert_eq!(args(&["vectorfs"]).model(), Model::Systems);
        assert_eq!(args(&["vectorfs", "--cold-and-dark", "--m7-ground"]).model(), Model::M7Ground);
        assert_eq!(Model::default(), Model::Systems);
        let m7 = trainer_m7_ground();
        assert_eq!(m7.flight_model.as_ref().map(|m| m.model_id.as_str()), Some(M7_GROUND_ID));
        let mut other = m7.clone();
        other.flight_model.as_mut().expect("flight model").model_id.push_str("-other");
        assert_eq!(model_label(&other), "");

        let surface = Arc::new(level(2000.0));
        let start = parked_at(LAT, LON, 0.0, &surface, &m7).expect("parked");
        for (model, ending) in
            [(Model::Systems, "Keyboard - paused"), (Model::M7Ground, "Keyboard - paused - M7 ground")]
        {
            let (engine, aircraft) =
                engine(environment(&surface), &start, SystemsInitialCondition::ColdAndDark, model)
                    .expect("engine");
            let snapshot = engine.snapshot().expect("snapshot");
            let title = crate::readout(&snapshot, "Keyboard", " - paused", model_label(&aircraft));
            assert!(title.ends_with(ending), "{model:?}: {title}");
            if model == Model::Systems {
                assert_eq!(title, crate::readout(&snapshot, "Keyboard", " - paused", ""), "unchanged");
            }
        }
    }

    /// Gate 7.5a (m7-wind-admission.md, restated 12 December 2026 on the lead's review, bus
    /// 155a4be1): cold runway start with `trainer_m7_ground_wind()`, 60 s parked on brakes at idle
    /// in moderate turbulence (`turbulence = 2/3`): no pause; over the last 30 s CG drift
    /// `<= 0.02 m`, `tire_slid == 0` and `brake_slid == 0`; `FlightModelFrame.wind` and the dev
    /// panel's Wind and Ground sections populated. The peak speed is reported, not gated: the
    /// frozen text's `speed <= 0.001 m/s` was copied from step 6's calm-air hold, and a parked
    /// aircraft in moderate turbulence rocks on its struts (approved Gate 6's criterion for the
    /// same scenario asserts only the two slip counts).
    #[test]
    fn m7_wind_cold_runway_start_idles_a_minute_on_brakes_in_moderate_turbulence() {
        use vfs_core::math::{norm, sub};
        use vfs_input::{Channel, Input};
        let surface = Arc::new(level(2000.0));
        let start = parked_at(LAT, LON, 0.0, &surface, &trainer_m7_ground_wind()).expect("parked");
        let mut env = environment(&surface);
        env.weather = Weather { wind_speed: 0.0, gust: 0.0, turbulence: 2.0 / 3.0, ..Weather::default() };
        let (mut engine, aircraft) =
            engine(env, &start, SystemsInitialCondition::ColdAndDark, Model::M7GroundWind).expect("engine");
        assert_eq!(model_label(&aircraft), " - M7 ground+wind");
        let shared = Shared::default();
        apply(&mut engine, &mut None, &shared, Command::Begin);
        let mut input = Input::default();
        input.set_base(engine.controls);
        for (channel, value) in [
            (Channel::BrakeLeft, 1.0),
            (Channel::BrakeRight, 1.0),
            (Channel::MasterBattery, 1.0),
            (Channel::MasterAlternator, 1.0),
            (Channel::FuelValve, 1.0),
            (Channel::Mixture, 1.0),
            (Channel::Throttle, 0.1),
            (Channel::Magnetos, 4.0),
        ] {
            input.hold(channel, value);
        }
        *lock(&shared.controls) = input.poll(0.0, None);
        let mut flown = ticked(&mut engine, &surface, &shared, ticks(5.0));
        assert!(flown.last().expect("cranked").0.systems.as_ref().expect("systems").engine.combusting);
        input.let_go(Channel::Magnetos);
        *lock(&shared.controls) = input.poll(0.0, None);
        flown.extend(ticked(&mut engine, &surface, &shared, ticks(60.0)));

        for (i, (snapshot, pause)) in flown.iter().enumerate() {
            assert!(!snapshot.paused && pause.is_none(), "tick {}: {pause:?}", i + 1);
            let fm = snapshot.flight_model.as_ref().expect("flight_model frame");
            assert_eq!(fm.model_id, M7_GROUND_WIND_ID);
            assert!(fm.wind.is_some(), "tick {}: wind frame", i + 1);
        }
        let still = &flown[flown.len() - ticks(30.0)..];
        let from = still[0].0.state.position;
        let drift = still.iter().map(|(s, _)| norm(sub(s.state.position, from))).fold(0.0, f64::max);
        let speed = still.iter().map(|(s, _)| norm(s.state.velocity)).fold(0.0, f64::max);
        let braked = |i: usize| aircraft.gear[i].brake_torque > 0.0;
        let mut tire_slid = 0usize;
        let mut brake_slid = 0usize;
        for (snap, _) in still {
            let gm = memory(snap).expect("ground memory");
            for (i, w) in gm.wheels.iter().enumerate() {
                if braked(i) {
                    if !w.tire_sticking {
                        tire_slid += 1;
                    }
                    if !w.brake_holding {
                        brake_slid += 1;
                    }
                }
            }
        }
        eprintln!(
            "Gate 7.5a: {} ticks, last 30 s: drift {drift:.3e} m, strut-rocking speed {speed:.3e} m/s, \
             tire_slid={tire_slid}, brake_slid={brake_slid}",
            flown.len()
        );
        // The peak speed is reported above, not gated (the restatement in the doc comment).
        assert!(drift <= 0.02, "drift {drift} m exceeded 0.02 m");
        assert_eq!(tire_slid, 0, "braked main tire slid on {tire_slid} wheel-ticks");
        assert_eq!(brake_slid, 0, "braked main brake slipped on {brake_slid} wheel-ticks");

        let last = &flown.last().expect("flown").0;
        let wind_lines = crate::dev::wind_lines(last).expect("Wind section populated");
        assert_eq!(wind_lines.len(), 5, "{wind_lines:#?}");
        let record = *lock(&shared.ground);
        assert!(crate::dev::ground_lines(last, &aircraft, &record).is_some());
    }

    /// Gate 7.5 (m7-wind-admission.md): approach start (airborne) with `trainer_m7_ground_wind()`
    /// trims cleanly via Step 7b's extended legacy-view trim, flies 30 s with moderate turbulence +
    /// thermals, saves a v4 recording via `Command::Record`, reloads via `Recording::from_bytes`,
    /// and replays tick-for-tick to the exact bit.
    #[test]
    fn m7_wind_approach_start_trims_flies_and_replays_v4_recording_to_the_bit() {
        let surface = Arc::new(level_around(2000.0, 3));
        let start = InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: 2500.0,
            airspeed: 85.0 * KNOT,
            ..InitialCondition::default()
        };
        let mut env = environment(&surface);
        env.utc = 1783020600000.0; // 2026-07-02 19:30 UTC (~solar noon at KJAC -110.7 W)
        env.weather = Weather {
            wind_direction: 270.0,
            wind_speed: 5.0,
            gust: 8.0,
            turbulence: 2.0 / 3.0,
            cloud_coverage: 0.0,
            cloud_base: 2000.0,
            ..Weather::default()
        };
        let (mut engine, aircraft) =
            engine(env, &start, SystemsInitialCondition::Running, Model::M7GroundWind).expect("engine");
        let shared = Shared::default();
        apply(&mut engine, &mut None, &shared, Command::Begin);
        *lock(&shared.controls) = engine.controls;

        let flown = ticked(&mut engine, &surface, &shared, ticks(30.0));
        let mut max_gust = 0.0_f64;
        let mut max_thermal = 0.0_f64;
        for (i, (snap, pause)) in flown.iter().enumerate() {
            assert!(!snap.paused && pause.is_none(), "tick {}: {pause:?}", i + 1);
            let wf = snap.flight_model.as_ref().and_then(|f| f.wind).expect("wind frame");
            max_gust = max_gust.max(wf.linear_gust_body_mps[0].abs());
            max_thermal = max_thermal.max(wf.thermal_updraft_mps.abs());
        }
        eprintln!("Gate 7.5b: 30 s airborne max_gust={max_gust:.3} m/s, max_thermal={max_thermal:.4} m/s");
        assert!(max_gust > 0.1, "expected active Dryden turbulence (max_gust={max_gust})");
        assert!(max_thermal > 0.0, "expected active summer thermals (max_thermal={max_thermal})");

        let rec = recorded(&mut engine, &shared);
        assert_eq!((rec.header.version, rec.header.physics_model.as_str()), (4, M7_GROUND_WIND_ID));
        let bytes = rec.to_bytes().expect("bytes");
        assert!(Recording::from_bytes(&bytes, &trainer_m7_ground()).is_err());
        let loaded = Recording::from_bytes(&bytes, &aircraft).expect("loads with ground+wind");

        let mut replay = None;
        apply(&mut engine, &mut replay, &shared, Command::Replay(Box::new(loaded)));
        assert!(replay.is_some(), "{:?}", lock(&shared.notice));
        let mut replayed = Vec::new();
        while !shared.held.load(Ordering::Acquire) {
            assert!(replayed.len() < flown.len(), "replay overrun");
            tick(&mut engine, &mut replay, &surface, &shared).expect("replayed tick");
            replayed.push(lock(&shared.latest).clone().expect("published").0);
        }
        assert_eq!(replayed.len(), flown.len(), "every tick replayed");
        for (i, ((live, _), again)) in flown.iter().zip(&replayed).enumerate() {
            assert_eq!(format!("{:?}", live.state), format!("{:?}", again.state), "tick {} state", i + 1);
            assert_eq!(
                format!("{:?}", live.flight_model),
                format!("{:?}", again.flight_model),
                "tick {} flight_model frame",
                i + 1
            );
        }
    }

    /// Gate 7.5 (m7-wind-admission.md): through `flight::tick`, a missing downwind ridge stencil
    /// tile (while the aircraft's own tile IS resident) pauses with `TerrainUnavailable`
    /// (`" - waiting for terrain"`), leaves `noise_counter` and state untouched across the pause,
    /// keeps the capture log clean, and resumes bit-identically once the tile arrives.
    #[test]
    fn m7_wind_missing_ridge_stencil_tile_pauses_and_resumes_through_flight_tick() {
        use vfs_core::geodesy::{from_ecef, ned_basis, to_ecef};
        use vfs_core::math::{add, scale};
        use vfs_world::tiles::{CONTACT_ZOOM, TileKey};
        let single = Arc::new(level_around(2000.0, 0));
        let full = Arc::new(level_around(2000.0, 2));
        // Place the aircraft inside the eastern side of the single resident tile so its own tile is
        // ready, while the +500 m downwind (east) ridge stencil probe lands in the missing tile.
        let [_n, east, _d] = ned_basis(LAT, LON);
        let own_key = TileKey::at(LAT, LON, CONTACT_ZOOM).expect("own tile");
        let mut probe_lat = LAT;
        let mut probe_lon = LON;
        for step_m in (100..=3000).step_by(50) {
            let candidate = from_ecef(add(to_ecef(LAT, LON, 0.0), scale(east, f64::from(step_m))));
            if TileKey::at(candidate.lat, candidate.lon, CONTACT_ZOOM).expect("k") != own_key {
                let inside = from_ecef(add(to_ecef(LAT, LON, 0.0), scale(east, f64::from(step_m - 150))));
                probe_lat = inside.lat;
                probe_lon = inside.lon;
                break;
            }
        }
        assert!(single.ready(probe_lat, probe_lon), "aircraft own tile must be ready");
        let downwind = from_ecef(add(to_ecef(probe_lat, probe_lon, 0.0), scale(east, 500.0)));
        assert!(!single.ready(downwind.lat, downwind.lon), "downwind stencil tile must be missing");
        assert!(full.ready(downwind.lat, downwind.lon), "full surface must have downwind tile");

        let start = InitialCondition {
            lat: probe_lat,
            lon: probe_lon,
            altitude_msl: 2300.0, // 300 m AGL (< 4 H = 1200 m -> ridge stencil active)
            airspeed: 45.0,
            heading: 90.0 * DEG,
            ..InitialCondition::default()
        };
        let make_env = |terrain: Arc<dyn TerrainSampler>| EnvironmentSnapshot {
            terrain,
            weather: Weather {
                wind_direction: 270.0,
                wind_speed: 12.0,
                gust: 14.0,
                turbulence: 1.0 / 3.0,
                ..Weather::default()
            },
            utc: UTC,
            turbulence_seed: TURBULENCE_SEED,
        };

        // Reference uninterrupted flight on `full`.
        let (mut ref_eng, _) =
            engine(make_env(full.clone()), &start, SystemsInitialCondition::Running, Model::M7GroundWind)
                .expect("ref engine");
        let ref_shared = Shared::default();
        apply(&mut ref_eng, &mut None, &ref_shared, Command::Begin);
        *lock(&ref_shared.controls) = ref_eng.controls;
        let ref_flown = ticked(&mut ref_eng, &full, &ref_shared, 60);

        // Flight that starts on `single` (missing eastern ridge stencil tile), pauses 10 ticks,
        // then receives `full` via `publish_terrain_snapshot` (as `flight::fly` does) and flies 60 ticks.
        let (mut eng, aircraft) =
            engine(make_env(single.clone()), &start, SystemsInitialCondition::Running, Model::M7GroundWind)
                .expect("paused engine");
        let shared = Shared::default();
        apply(&mut eng, &mut None, &shared, Command::Begin);
        *lock(&shared.controls) = eng.controls;
        let before_state = format!("{:?}", eng.state);
        let before_counter = eng.state.flight_model.as_ref().unwrap().wind.unwrap().noise_counter;

        for _ in 0..10 {
            tick(&mut eng, &mut None, &single, &shared).expect("paused tick");
            let (snap, pause) = lock(&shared.latest).clone().expect("published");
            assert!(snap.paused, "must pause when downwind ridge stencil tile is missing");
            assert!(
                matches!(pause, Some(PauseReason::TerrainUnavailable { .. })),
                "expected TerrainUnavailable, got {pause:?}"
            );
            assert_eq!(status(false, false, &snap, pause.as_ref()), " - waiting for terrain");
            assert_eq!(eng.ticks(), 0, "zero ticks committed during pause");
            assert_eq!(
                eng.state.flight_model.as_ref().unwrap().wind.unwrap().noise_counter,
                before_counter,
                "zero noise consumed during pause"
            );
            assert_eq!(format!("{:?}", eng.state), before_state, "state untouched during pause");
        }

        // Tile arrives: publish `full` via `publish_terrain_snapshot` and run the 60 ticks.
        eng.publish_terrain_snapshot(full.clone());
        let resumed_flown = ticked(&mut eng, &full, &shared, 60);
        for (i, ((a, pa), (b, pb))) in resumed_flown.iter().zip(&ref_flown).enumerate() {
            assert!(!a.paused && pa.is_none() && pb.is_none(), "tick {}: {pa:?}", i + 1);
            assert_eq!(format!("{:?}", a.state), format!("{:?}", b.state), "tick {} bit-exact", i + 1);
        }
        // Capture log stays clean: a valid v4 recording is produced after the pause.
        let rec = recorded(&mut eng, &shared);
        assert_eq!((rec.header.version, rec.header.ticks), (4, 60));
        assert!(Recording::from_bytes(&rec.to_bytes().expect("bytes"), &aircraft).is_ok());
    }

    /// Gate 7.5 (m7-wind-admission.md): `--m7-wind` selects `Model::M7GroundWind` with or without
    /// `--m7-ground` and ends the title readout with `" - M7 ground+wind"`; `--m7-ground` alone
    /// ends with `" - M7 ground"`; neither leaves the title unchanged; `dev::wind_lines` is `None`
    /// unless `FlightModelFrame.wind` is `Some`.
    #[test]
    fn m7_wind_switch_title_readout_and_dev_panel_visibility() {
        let args = |words: &[&str]| {
            crate::Start::from_args(
                &words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>(),
                &crate::locations::Install::Checkout,
            )
        };
        assert_eq!(args(&["vectorfs"]).model(), Model::Systems);
        assert_eq!(args(&["vectorfs", "--m7-ground"]).model(), Model::M7Ground);
        assert_eq!(args(&["vectorfs", "--m7-wind"]).model(), Model::M7GroundWind);
        assert_eq!(args(&["vectorfs", "--m7-ground", "--m7-wind"]).model(), Model::M7GroundWind);
        assert_eq!(args(&["vectorfs", "--cold-and-dark", "--m7-wind"]).model(), Model::M7GroundWind);

        let surface = Arc::new(level(2000.0));
        let start = parked_at(LAT, LON, 0.0, &surface, &trainer_m7_ground_wind()).expect("parked");
        for (model, ending, expects_wind) in [
            (Model::Systems, "Keyboard - paused", false),
            (Model::M7Ground, "Keyboard - paused - M7 ground", false),
            (Model::M7GroundWind, "Keyboard - paused - M7 ground+wind", true),
        ] {
            let (mut eng, aircraft) =
                engine(environment(&surface), &start, SystemsInitialCondition::ColdAndDark, model)
                    .expect("engine");
            let snapshot = eng.step().expect("step");
            let title = crate::readout(&snapshot, "Keyboard", " - paused", model_label(&aircraft));
            assert!(title.ends_with(ending), "{model:?}: {title}");
            let wind_lines = crate::dev::wind_lines(&snapshot);
            assert_eq!(wind_lines.is_some(), expects_wind, "{model:?}: {wind_lines:?}");
            if expects_wind {
                assert_eq!(wind_lines.unwrap().len(), 5);
            }
        }
    }

    #[test]
    fn a_runway_start_stands_its_wheels_on_the_surface_contact_resolves_at_every_runway() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Arc::new(Geoid::parse_pgm(&std::fs::read(path).expect("geoid file")).expect("geoid"));
        let aircraft = trainer_with_systems();
        let mut checked = 0;
        for airport in vfs_world::airports::airports() {
            let mut surface = SurfaceSnapshot::new(geoid.clone());
            surface.set_airport(&airport).expect("airport");
            for runway in &airport.runways {
                let start = runway_start(&airport, &runway.id, &surface, &aircraft).expect("start");
                let ground = surface.sample(start.lat, start.lon);
                assert_eq!(ground.quality, TerrainQuality::Patched, "{} {}", airport.icao, runway.id);
                let name = format!("{} {}", airport.icao, runway.id);
                assert!(crate::every_airport::stands(&name, &start, &surface, &aircraft), "{name}: level");
                assert_eq!(start.airspeed, 0.0);
                checked += 1;
            }
        }
        assert!(checked >= 12, "{checked} runways");
        assert!(runway_start(&vfs_world::airports::airports()[0], "99X", &level(0.0), &aircraft).is_err());
    }

    /// What a start left alone in wind did: how far it got (m), the most its heading changed (degrees),
    /// its speed over the ground at the start, at the end and at most (kt), and why it paused, if it did.
    #[derive(Debug)]
    struct Stood {
        far: f64,
        turned: f64,
        first: f64,
        last: f64,
        fastest: f64,
        /// When it was last over 0.5 kt, s.
        stops: f64,
        paused: Option<String>,
    }

    impl Stood {
        /// Within gate W2's limits (docs/design/m8-runway-start-in-wind.md): 0.5 m and 1 degree.
        fn still(&self) -> bool {
            self.first == 0.0 && self.far <= 0.5 && self.turned <= 1.0
        }
    }

    /// KBOS and a start on its runway 04L: asphalt, near sea level, level to 0.3 m over its length, with
    /// the ground around it at the runway's height, since M7's wind model reads that too. Bare test ground
    /// won't do for standing on: at 0 m it's water, and as slippery as ice.
    fn on_a_runway(aircraft: &AircraftDefinition) -> (Arc<SurfaceSnapshot>, InitialCondition) {
        let airport = &vfs_world::airports::airports()[0];
        let runway = airport.runways.iter().find(|r| r.id == "04L").expect("04L");
        let mut surface = level_at(runway.lat, runway.lon, runway.elevation as f32, 2);
        surface.set_airport(airport).expect("airport");
        let start = runway_start(airport, "04L", &surface, aircraft).expect("a start");
        assert_eq!(surface.sample(start.lat, start.lon).surface, TerrainSurface::Asphalt);
        (Arc::new(surface), start)
    }

    /// `model` on the runway, in `kt` of steady wind from `off` degrees off its nose, left alone for
    /// `seconds` or until it pauses. Where `moving`, it starts at the wind's speed, as every start at
    /// airspeed 0 did before docs/design/m8-runway-start-in-wind.md.
    fn left_standing(
        model: Model,
        moving: bool,
        (kt, off, condition): (f64, f64, SystemsInitialCondition),
        seconds: f64,
    ) -> Stood {
        use vfs_core::math::{norm, sub};
        let aircraft = model.aircraft();
        let (surface, start) = on_a_runway(&aircraft);
        let wind = kt * KNOT;
        let wind_direction = (start.heading / DEG + off).rem_euclid(360.0);
        let environment = EnvironmentSnapshot {
            terrain: surface.clone(),
            weather: Weather { wind_speed: wind, gust: wind, wind_direction, ..Weather::default() },
            utc: UTC,
            turbulence_seed: TURBULENCE_SEED,
        };
        let (mut engine, _) = engine(environment, &start, condition, model).expect("an engine");
        if moving {
            engine.state.velocity =
                vfs_sim::aerodynamics::wind_at(&engine.environment, 0.0, engine.state.position);
        }
        let first = engine.snapshot().expect("a snapshot").sensors;
        let (origin, speed) = (engine.state.position, first.ground_speed / KNOT);
        let mut stood = Stood {
            far: 0.0,
            turned: 0.0,
            first: speed,
            last: speed,
            fastest: speed,
            stops: 0.0,
            paused: None,
        };
        for tick in 1..=(seconds / PHYSICS_DT).round() as u32 {
            let snapshot = engine.step().expect("a step");
            if snapshot.paused {
                // A pause for anything else, such as missing terrain, would pass a gate by not flying.
                let why = engine.pause_reason.clone();
                assert!(
                    matches!(why, Some(PauseReason::GroundSolveFailed { .. })),
                    "{kt} kt from {off}: {why:?}"
                );
                stood.paused = Some(format!("{why:?} at tick {tick}"));
                break;
            }
            let heading = (snapshot.sensors.heading - first.heading + 540.0).rem_euclid(360.0) - 180.0;
            stood.far = stood.far.max(norm(sub(engine.state.position, origin)));
            stood.turned = stood.turned.max(heading.abs());
            stood.last = snapshot.sensors.ground_speed / KNOT;
            stood.fastest = stood.fastest.max(stood.last);
            if stood.last > 0.5 {
                stood.stops = f64::from(tick) * PHYSICS_DT;
            }
        }
        assert!(!engine.state.crashed, "{kt} kt from {off}");
        let end = vfs_core::geodesy::from_ecef(engine.state.position);
        assert_eq!(surface.sample(end.lat, end.lon).surface, TerrainSurface::Asphalt, "off the runway");
        stood
    }

    /// Gate W2 on `model`: 48 starts of 30 s, and 16 more at 40 kt that are only reported. The winds'
    /// angles off the nose are those of the first runs. Returns how many go past the limits without a
    /// pause.
    fn stands_in_wind(gate: &str, model: Model) -> usize {
        let conditions = [SystemsInitialCondition::Running, SystemsInitialCondition::ColdAndDark];
        let starts: Vec<(f64, f64, SystemsInitialCondition)> = [5.0, 10.0, 25.0, 40.0]
            .into_iter()
            .flat_map(|kt| (0..8).map(move |k| (kt, 45.0 * f64::from(k) - 0.7 / DEG)))
            .flat_map(|(kt, from)| conditions.map(|c| (kt, from, c)))
            .collect();
        // Four threads, each with every fourth start.
        let quarter = |t: usize| -> Vec<Stood> {
            starts.iter().skip(t).step_by(4).map(|s| left_standing(model, false, *s, 30.0)).collect()
        };
        let mut quarters: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..4)
                .map(|t| {
                    let quarter = &quarter;
                    scope.spawn(move || quarter(t))
                })
                .collect();
            threads.into_iter().map(|t| t.join().expect("a thread").into_iter()).collect()
        });
        let rows: Vec<Stood> = (0..starts.len()).map(|k| quarters[k % 4].next().expect("a row")).collect();
        let (mut failures, mut paused) = (0, 0);
        for ((kt, from, condition), stood) in starts.iter().zip(&rows) {
            let verdict = match (*kt > 25.0, stood.still()) {
                (true, _) => "reported",
                (_, true) => "stands",
                _ => "FAILS",
            };
            println!(
                "{gate} {kt} kt from {from:.1} off the nose, {condition:?}: {:.3} m, {:.3} degrees, {:.2} kt at the start, {:.2} at the end and {:.3} at most: {verdict}{}",
                stood.far,
                stood.turned,
                stood.first,
                stood.last,
                stood.fastest,
                stood.paused.as_ref().map_or(String::new(), |why| format!(", paused: {why}")),
            );
            paused += usize::from(stood.paused.is_some());
            if verdict == "FAILS" && stood.paused.is_none() {
                failures += 1;
            }
        }
        let fastest = rows[..48].iter().map(|r| r.fastest).fold(0.0, f64::max);
        println!(
            "{gate}: {failures} of 48 fail without a pause, {paused} of 64 paused, {fastest:.3} kt at most in the 48"
        );
        failures
    }

    /// What watches for a wheel meeting the ground, the sound's touchdown above all, hears none in a runway
    /// start: every wheel has its load from the first snapshot and keeps it. A level start, as they all
    /// were before docs/design/m8-runway-start-attitude.md, touches down with all three.
    #[test]
    fn a_runway_start_has_its_weight_on_its_wheels_and_never_touches_down() {
        /// The load at which vfs-audio's synthesizer hears a wheel touch, N.
        const CONTACT_N: f64 = 50.0;
        for (model, condition) in [Model::Systems, Model::M7GroundWind].into_iter().flat_map(|m| {
            [SystemsInitialCondition::Running, SystemsInitialCondition::ColdAndDark].map(|c| (m, c))
        }) {
            let aircraft = model.aircraft();
            let (surface, start) = on_a_runway(&aircraft);
            let wheels = aircraft.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
            let altitude_msl = surface.sample(start.lat, start.lon).height_msl + wheels;
            let level = InitialCondition { altitude_msl, flight_path: None, ..start };
            let touchdowns = |start: &InitialCondition| {
                let (mut engine, _) =
                    engine(environment(&surface), start, condition, model).expect("an engine");
                let first = engine.snapshot().expect("a snapshot").sensors;
                let (mut loads, mut touched) = (first.gear_loads, 0);
                for _ in 0..240 {
                    let now = engine.step().expect("a step");
                    assert!(!now.paused, "{model:?}, {condition:?}: {:?}", engine.pause_reason);
                    let now = now.sensors.gear_loads;
                    touched += loads
                        .iter()
                        .zip(now)
                        .filter(|(was, is)| **was < CONTACT_N && *is >= CONTACT_N)
                        .count();
                    loads = now;
                }
                (first.weight_on_wheels, touched)
            };
            assert_eq!(touchdowns(&start), (true, 0), "{model:?}, {condition:?}");
            let (weight, touched) = touchdowns(&level);
            assert!(!weight && touched >= 3, "level, {model:?}, {condition:?}: {weight} {touched}");
        }
    }

    /// Gate W2's worst wind for a few seconds, on the players' airplane and on M7's ground: a start stays
    /// where it was put, and one that begins at the wind's speed doesn't (gate W8).
    #[test]
    fn a_runway_start_stays_put_in_wind() {
        let cold = SystemsInitialCondition::ColdAndDark;
        for (model, condition) in [Model::Systems, Model::M7GroundWind]
            .into_iter()
            .flat_map(|m| [SystemsInitialCondition::Running, cold].map(|c| (m, c)))
        {
            let stood = left_standing(model, false, (25.0, -40.0, condition), 4.0);
            assert!(stood.still() && stood.paused.is_none(), "{model:?}, {condition:?}: {stood:?}");
        }
        let slid = left_standing(Model::Systems, true, (25.0, -40.0, cold), 4.0);
        assert!(!slid.still() && slid.far > 10.0, "{slid:?}");
    }

    #[test]
    #[ignore = "gates W2 and W9, 128 flights of 30 s: by hand, in release"]
    fn w2_and_w9_a_start_stands_in_wind_on_a_runway() {
        let failures =
            [("W2", Model::Systems), ("W9", Model::M7GroundWind)].map(|(g, m)| stands_in_wind(g, m));
        assert_eq!(failures, [0, 0], "past the limits without a pause");
    }

    #[test]
    #[ignore = "what a start moving with the wind did, the note's six rows: by hand, in release"]
    fn a_start_that_moves_with_the_wind_slides() {
        use SystemsInitialCondition::{ColdAndDark, Running};
        for (kt, off, condition) in [
            (5.0, 0.0, Running),
            (10.0, 0.0, Running),
            (25.0, 0.0, Running),
            (25.0, 0.0, ColdAndDark),
            (25.0, 120.0, ColdAndDark),
            (25.0, 180.0, Running),
        ] {
            let slid = left_standing(Model::Systems, true, (kt, off, condition), 30.0);
            println!("{kt} kt from {off} off the nose, {condition:?}: {slid:?}");
        }
    }

    #[test]
    fn a_recording_s_missing_systems_commands_are_the_running_ones() {
        let aircraft = trainer_with_systems();
        let running = aircraft.systems.as_ref().unwrap().running_controls;
        let filled = canonical(Controls { throttle: 0.3, ..Controls::default() }, &aircraft);
        assert_eq!((filled.systems, filled.throttle), (Some(running), 0.3));
        let mut set = running;
        set.engine.mixture = 0.2;
        let kept = canonical(Controls { systems: Some(set), ..Controls::default() }, &aircraft);
        assert_eq!(kept.systems, Some(set), "commands already there are kept");
        assert_eq!(canonical(Controls::default(), &vfs_sim::aircraft::trainer()).systems, None);
    }

    #[test]
    fn parked_cold_and_dark_the_cockpit_s_controls_start_the_engine_and_it_idles() {
        use vfs_input::{Channel, Input};
        let terrain = Arc::new(WorldTerrain::new(level(2000.0)));
        let gear = trainer_with_systems().gear;
        let wheels = gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
        let start = InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: 2000.0 + wheels,
            airspeed: 0.0,
            ..InitialCondition::default()
        };
        let flight = Flight::start(
            terrain,
            &start,
            SystemsInitialCondition::ColdAndDark,
            Weather::default(),
            UTC,
            Model::Systems,
        )
        .expect("flight");
        let mut input = Input::default();
        input.set_base(flight.trimmed);
        let cold = flight.snapshot().expect("snapshot").systems.expect("systems");
        assert!(!cold.engine.combusting && cold.electrical.main_bus_v == 0.0, "{cold:?}");
        flight.release();
        // Brakes on, master on, fuel in, full rich, a crack of throttle, and the key to START.
        for (channel, value) in [
            (Channel::BrakeLeft, 1.0),
            (Channel::BrakeRight, 1.0),
            (Channel::MasterBattery, 1.0),
            (Channel::MasterAlternator, 1.0),
            (Channel::FuelValve, 1.0),
            (Channel::Mixture, 1.0),
            (Channel::Throttle, 0.1),
            (Channel::Magnetos, 4.0),
        ] {
            input.hold(channel, value);
        }
        flight.set_controls(input.poll(0.0, None));
        let cranked = wait_for(&flight, 600);
        assert!(cranked.systems.as_ref().unwrap().engine.combusting, "caught within 5 s");
        input.let_go(Channel::Magnetos);
        flight.set_controls(input.poll(0.0, None));
        let idling = wait_for(&flight, cranked.sequence + 600);
        let systems = idling.systems.expect("systems");
        assert_eq!(systems.controls.engine.magnetos, vfs_core::systems::MagnetoPosition::Both);
        assert!(systems.engine.combusting && !systems.engine.starter_engaged);
        assert!(systems.engine.rpm > 600.0, "{} rpm", systems.engine.rpm);
        assert!(idling.sensors.weight_on_wheels && idling.sensors.ground_speed < 1.0, "held on the brakes");

        // Below its cut-in the alternator leaves the battery to carry the bus; a fast idle charges.
        input.hold(Channel::Throttle, 0.3);
        flight.set_controls(input.poll(0.0, None));
        let fast = wait_for(&flight, idling.sequence + 360);
        let power = fast.systems.expect("systems").electrical;
        let rpm = fast.sensors.rpm;
        assert!(power.alternator_online && power.main_bus_v > 27.0, "{rpm} rpm: {power:?}");
        assert!(power.battery_current_a > 0.0 && fast.sensors.ground_speed < 1.0, "charging, still braked");
    }

    #[test]
    fn a_flight_that_turns_its_lights_on_replays_exactly() {
        let terrain = Arc::new(WorldTerrain::new(level(2000.0)));
        let start = InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: 2600.0,
            airspeed: 85.0 * KNOT,
            ..InitialCondition::default()
        };
        let flight = Flight::start(
            terrain,
            &start,
            SystemsInitialCondition::Running,
            Weather::default(),
            UTC,
            Model::Systems,
        )
        .expect("flight");
        // Set while the flight is still held, as a capture or the window does before release.
        flight.set_held(true);
        let mut controls = canonical(flight.trimmed, &flight.aircraft);
        let systems = controls.systems.as_mut().expect("systems");
        systems.lights.switches_on = 0b11111;
        systems.lights.dimmers = [0.8, 0.5, 0.7, 0.4];
        flight.set_controls(controls);
        std::thread::sleep(Duration::from_millis(100));
        flight.release();
        let flying = wait_for(&flight, 30);
        wait_for(&flight, flying.sequence + 60);
        flight.set_held(true);
        let ticks = flight.replays_exactly().expect("the whole flight replays");
        assert!(ticks >= 60, "{ticks} ticks recorded");
    }

    #[test]
    fn a_frozen_flight_never_sees_the_world_move_and_replays_after_it_moves_back() {
        let terrain = Arc::new(WorldTerrain::new(level(2000.0)));
        let start = InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: 2600.0,
            airspeed: 85.0 * KNOT,
            ..InitialCondition::default()
        };
        let flight = Flight::start(
            terrain.clone(),
            &start,
            SystemsInitialCondition::Running,
            Weather::default(),
            UTC,
            Model::Systems,
        )
        .expect("flight");
        flight.release();
        let flying = wait_for(&flight, 30);

        flight.freeze();
        let frozen = flight.snapshot().expect("snapshot");
        // The world moves to another airport, 500 m higher, and the new flight fails to start.
        terrain.publish(level(2500.0));
        std::thread::sleep(Duration::from_millis(250));
        let still = flight.snapshot().expect("snapshot");
        assert_eq!(still.sequence, frozen.sequence, "a frozen flight does not step");
        assert_eq!(still.state.time.to_bits(), frozen.state.time.to_bits());

        terrain.publish(level(2000.0));
        flight.thaw();
        let resumed = wait_for(&flight, frozen.sequence + 30);
        let climbed = |s: &SimulationSnapshot| s.sensors.agl - flying.sensors.agl;
        assert!(climbed(&resumed).abs() < 100.0, "flew over the higher ground: {}", climbed(&resumed));
        flight.set_held(true);
        let ticks = flight.replays_exactly().expect("the whole flight replays");
        assert!(ticks >= 60, "{ticks} ticks recorded");
    }

    /// A flight over level ground, released and flying, its fault set for the tick after 30 more.
    fn failing(fault: Fault) -> (Flight, Arc<WorldTerrain>, InitialCondition, u64) {
        let terrain = Arc::new(WorldTerrain::new(level(2000.0)));
        let start = InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: 2600.0,
            airspeed: 85.0 * KNOT,
            ..InitialCondition::default()
        };
        let flight = Flight::start(
            terrain.clone(),
            &start,
            SystemsInitialCondition::Running,
            Weather::default(),
            UTC,
            Model::Systems,
        )
        .expect("flight");
        flight.release();
        let flying = wait_for(&flight, 30);
        let last = flying.sequence + 30;
        *lock(&flight.shared.fault) = Some((last, fault));
        let started = Instant::now();
        while flight.failure().is_none() {
            assert!(started.elapsed() < Duration::from_secs(10), "the fault never came");
            std::thread::sleep(Duration::from_millis(10));
        }
        (flight, terrain, start, last)
    }

    /// Whether the simulation thread ends within two seconds.
    fn ends(flight: &Flight) -> bool {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(2) {
            if flight.thread.as_ref().is_none_or(JoinHandle::is_finished) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// m8-stopped-flight.md, gate 1: a failed tick stops the flight, and the thread stays to answer.
    #[test]
    fn a_failed_tick_stops_the_flight_and_the_thread_still_answers() {
        let (flight, terrain, start, last) = failing(Fault::Error);
        assert_eq!(flight.failure().as_deref(), Some("injected tick failure"));
        let bits = |s: &SimulationSnapshot| vfs_sim::dynamics::pack(&s.state).map(f64::to_bits);
        let (stopped, _) = flight.published().expect("published");
        assert_eq!(stopped.sequence, last, "the last tick that committed");
        std::thread::sleep(Duration::from_millis(500));
        let (later, _) = flight.published().expect("published");
        assert_eq!((later.sequence, bits(&later)), (stopped.sequence, bits(&stopped)), "no more ticks");

        // The recording is the flight up to its last committed tick, and replays to it.
        let (reply, recorded) = channel();
        flight.send(Command::Record(reply));
        let recording =
            recorded.recv_timeout(Duration::from_secs(10)).expect("answered").expect("a recording");
        assert!(recording.header.ticks >= 30, "{} ticks recorded", recording.header.ticks);
        let environment = EnvironmentSnapshot {
            terrain: terrain.snapshot(),
            weather: Weather::default(),
            utc: UTC,
            turbulence_seed: TURBULENCE_SEED,
        };
        let (mut engine, _) =
            engine(environment, &start, SystemsInitialCondition::Running, Model::Systems).expect("engine");
        let mut session = engine.begin_replay(recording).expect("replay");
        loop {
            match session.advance(&mut engine, 1).expect("a replayed tick") {
                ReplayProgress::Complete(_) => break,
                ReplayProgress::Advanced { .. } => {}
                ReplayProgress::WaitingForTerrain { .. } => panic!("the ground is all there"),
            }
        }
        assert_eq!(
            vfs_sim::dynamics::pack(&engine.state).map(f64::to_bits),
            bits(&stopped),
            "the replay ends where the flight stopped"
        );

        flight.freeze();
        flight.shared.stop.store(true, Ordering::Relaxed);
        let ended = ends(&flight);
        if !ended {
            // Dropping it would wait for the thread forever: fail instead.
            std::mem::forget(flight);
        }
        assert!(ended, "a stopped flight's thread ends when the flight goes");
    }

    /// m8-stopped-flight.md, gate 2: a panic still ends the thread, with the panic as the failure.
    #[test]
    fn a_panicking_tick_ends_the_thread() {
        let (flight, ..) = failing(Fault::Panic);
        assert_eq!(flight.failure().as_deref(), Some("the simulation thread panicked: injected tick panic"));
        assert!(ends(&flight), "the thread has gone");
    }

    /// m8-stopped-flight.md, gates 3 and 4: the window logs a failure once and titles it, a flight
    /// without one is titled as before, and a new flight, which has none, clears the mark.
    #[test]
    fn the_window_logs_a_stop_once_and_titles_it() {
        let mut mark = None;
        assert_eq!(stop(&mut mark, None), None);
        assert_eq!(stop(&mut mark, Some("forces".into())).as_deref(), Some("forces"), "logged once");
        assert_eq!(stop(&mut mark, Some("forces".into())), None, "and not again");
        assert_eq!(mark.as_deref(), Some("forces"));
        assert_eq!(title_status(" - paused", mark.as_deref()), " - Stopped: forces");
        assert_eq!(stop(&mut mark, None), None, "a new flight");
        assert_eq!(mark, None);

        let environment = EnvironmentSnapshot {
            terrain: Arc::new(level(2000.0)),
            weather: Weather::default(),
            utc: UTC,
            turbulence_seed: TURBULENCE_SEED,
        };
        let start = InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: 2600.0,
            airspeed: 85.0 * KNOT,
            ..InitialCondition::default()
        };
        let (engine, _) =
            engine(environment, &start, SystemsInitialCondition::Running, Model::Systems).expect("engine");
        let flying = engine.snapshot().expect("snapshot");
        let mut crashed = flying.clone();
        crashed.state.crashed = true;
        for (held, snapshot) in [(false, &flying), (true, &flying), (false, &crashed)] {
            let today = status(false, held, snapshot, None);
            let titled = title_status(today, None);
            assert_eq!(titled.as_bytes(), today.as_bytes(), "{today:?}");
        }
    }

    #[test]
    fn replay_completion_is_not_advertised_before_its_snapshot_is_published() {
        // This is the scheduling point after play() returns and before fly() can publish it.
        // A reader may run here. Terrain is immutable; no sleeps or streaming are involved.
        let surface = Arc::new(level(2000.0));
        let environment = EnvironmentSnapshot {
            terrain: surface.clone(),
            weather: Weather::default(),
            utc: UTC,
            turbulence_seed: TURBULENCE_SEED,
        };
        let start = InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: 2600.0,
            airspeed: 85.0 * KNOT,
            ..InitialCondition::default()
        };
        let mut engine = SimulationEngine::new_with_systems(
            environment,
            &start,
            trainer_with_systems(),
            SystemsInitialCondition::Running,
        )
        .expect("engine");
        engine.paused = false;
        engine.step().expect("one live tick");
        let final_bits = vfs_sim::dynamics::pack(&engine.state).map(f64::to_bits);
        let recording = engine.recording().expect("recording");
        assert_eq!(recording.header.ticks, 1);
        let mut replay = Some(engine.begin_replay(recording).expect("replay"));
        let shared = Shared::default();
        *lock(&shared.latest) = Some((engine.snapshot().expect("initial snapshot"), None));
        let initial_bits =
            vfs_sim::dynamics::pack(&lock(&shared.latest).as_ref().unwrap().0.state).map(f64::to_bits);
        assert_ne!(initial_bits, final_bits, "one tick changes the physical state");

        // Ignore the return shape, so this works before/after play() gains a finished result.
        let _completed = play(&mut engine, &mut replay, &surface, &shared).expect("final replay tick");
        assert_eq!(vfs_sim::dynamics::pack(&engine.state).map(f64::to_bits), final_bits);
        // A false flag keeps the reader waiting; a true flag must make the final data visible.
        if shared.held.load(Ordering::Acquire) {
            assert_eq!(
                vfs_sim::dynamics::pack(&lock(&shared.latest).as_ref().unwrap().0.state).map(f64::to_bits),
                final_bits,
                "replays_exactly can observe held=true and compare tick N-1 before fly publishes tick N"
            );
        }
    }

    /// Dusk at KBOS and KJAC today: the sun 4 degrees under each one's horizon, a few hours after
    /// its local noon, and over 4 degrees under only from then.
    #[test]
    fn dusk_finds_the_sun_four_degrees_under_the_horizon() {
        for (icao, lat, lon) in [("KBOS", 42.3656, -71.0096), ("KJAC", 43.6073, -110.7377)] {
            let airport = Airport {
                icao: icao.into(),
                name: icao.into(),
                lat: lat * DEG,
                lon: lon * DEG,
                elevation: 0.0,
                runways: Vec::new(),
            };
            let at = dusk_utc(&airport);
            let [_, _, down] = vfs_core::geodesy::ned_basis(airport.lat, airport.lon);
            let elevation = |t: f64| {
                let sun = crate::sun::direction_ecef(t);
                (-(sun[0] * down[0] + sun[1] * down[1] + sun[2] * down[2])).asin().to_degrees()
            };
            let (now, before) = (elevation(at), elevation(at - 60_000.0));
            assert!(now < -DUSK_SUN_DEG && now > -DUSK_SUN_DEG - 0.3, "{icao}: {now:.2}");
            assert!(before >= -DUSK_SUN_DEG, "{icao}: a minute before, {before:.2}");
            // Local solar time, by longitude: dusk falls in the evening.
            let local_h = ((at / 3_600_000.0 + lon / 15.0) % 24.0 + 24.0) % 24.0;
            assert!((16.0..21.5).contains(&local_h), "{icao}: {local_h:.2} h local");
        }
    }

    #[test]
    fn a_still_flight_is_the_same_each_time_and_its_lights_come_on_when_switched() {
        let surface = Arc::new(level(2000.0));
        let start = InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: 2300.0,
            airspeed: 85.0 * KNOT,
            ..InitialCondition::default()
        };
        let fly = |lit: bool| {
            flown(surface.clone(), &start, Weather::default(), UTC, 1.0, |trim, aircraft| {
                if lit { crate::lit(trim, aircraft) } else { trim }
            })
            .expect("flown")
        };
        let (day, aircraft) = fly(false);
        let (again, _) = fly(false);
        assert_eq!(format!("{:?}", day.state), format!("{:?}", again.state), "flown twice, bit for bit");
        assert!((day.sensors.time - 1.0).abs() < 1e-9, "one second flown: {}", day.sensors.time);
        assert!(!day.paused && day.sensors.ias > 80.0 * KNOT, "flying: {} m/s", day.sensors.ias);
        let landing = |snapshot: &SimulationSnapshot| {
            crate::lights::exterior(snapshot, &aircraft).lamps[crate::lights::LANDING_LENS]
        };
        let (night, _) = fly(true);
        assert_eq!(landing(&day), 0.0);
        assert!(landing(&night) > 0.0, "the landing light is on once switched");
        let parked = parked_at(LAT, LON, 1.0, &level(2000.0), &aircraft).expect("parked");
        let (rolling, _) = flown(surface.clone(), &parked, Weather::default(), UTC, 1.0, |neutral, _| {
            Controls { throttle: 1.0, ..neutral }
        })
        .expect("a ground start at full power");
        let s = &rolling.sensors;
        assert!(
            s.rpm > 1_500.0 && s.ground_speed > 0.5 && s.agl < 2.0,
            "rolling: {} rpm, {} m/s",
            s.rpm,
            s.ground_speed
        );
        assert!(crate::every_airport::stands("parked", &parked, &level(2000.0), &aircraft));
        assert!(parked.heading == 1.0);
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(path).expect("geoid file")).expect("geoid");
        assert!(parked_at(LAT, LON, 1.0, &SurfaceSnapshot::new(Arc::new(geoid)), &aircraft).is_none());
    }

    /// Gate S8 of docs/design/m8-runway-start-attitude.md: past the loaded ground's edge with its nose
    /// wheel, or with its mains, the airplane starts level with its lowest wheel at the ground, as every
    /// start did before.
    #[test]
    fn s8_a_start_with_a_wheel_past_the_loaded_ground_is_level() {
        let (surface, aircraft) = (level(2000.0), trainer_with_systems());
        let known = |lat: f64| surface.sample(lat, LON).quality != TerrainQuality::Stale;
        let (mut inside, mut outside) = (LAT, LAT + 0.01);
        assert!(known(inside) && !known(outside));
        while outside - inside > 1e-12 {
            let middle = 0.5 * (inside + outside);
            *(if known(middle) { &mut inside } else { &mut outside }) = middle;
        }
        let [north, _] = vfs_world::airports::metres_per_radian(inside);
        let wheels = aircraft.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
        for (what, back, heading, stands) in [
            ("the nose wheel", 0.7, 0.0, false),
            ("the mains", 0.1, std::f64::consts::PI, false),
            ("none", 3.0, 0.0, true),
        ] {
            let lat = inside - back / north;
            let start = parked_at(lat, LON, heading, &surface, &aircraft).expect("a start");
            let altitude_msl = surface.sample(lat, LON).height_msl + wheels;
            let level = InitialCondition { lat, lon: LON, altitude_msl, heading, ..Default::default() };
            assert_eq!(format!("{start:?}") != format!("{level:?}"), stands, "{what}: {start:?}");
        }
    }

    #[test]
    fn a_final_closer_in_is_lower_on_the_same_slope_and_the_spawn_keeps_its_floor() {
        let airport = vfs_world::airports::airports().into_iter().find(|a| a.icao == "KJAC").expect("KJAC");
        let surface = level(0.0);
        let three = on_final(&airport, "19", &surface, 3.0 * 1852.0).expect("3 nm");
        let half = on_final(&airport, "19", &surface, 0.5 * 1852.0).expect("half");
        let drop = three.altitude_msl - half.altitude_msl;
        let slope = (2.5 * 1852.0 * 3_f64.to_radians().tan() - drop).abs();
        assert!(slope < 1.0, "{drop} m lower 2.5 nm closer");
        let spawn = approach_start(&airport, "19", &surface).expect("spawn");
        assert_eq!(spawn.altitude_msl, three.altitude_msl.max(airport.elevation + 200.0));
        assert_eq!((spawn.lat, spawn.lon, spawn.heading), (three.lat, three.lon, three.heading));
    }

    /// M8 part 5's gate 9, its replay part (docs/design/m8-pavement.md): at KBOS, a 60 s
    /// scripted taxi on a layout generated from the streamed tiles replays bit-identically on a
    /// surface made again from the same tiles, and is refused on one made with one tile's content
    /// changed, as a recording is refused elsewhere on other elevation tiles. Flown with the
    /// systems trainer, the window's default, and with M7's ground installation, which reads the
    /// pavement's contact materials. The elevation is level: the layout is what's tested. Run with
    /// `VFS_PAVEMENT_TILES` naming the folder `pavement::gates` reads (`KBOS/4958_6057.pbf` and so
    /// on), in release for speed.
    #[test]
    #[ignore = "reads KBOS's tiles from VFS_PAVEMENT_TILES"]
    fn gate_9_a_taxi_on_a_generated_layout_replays_from_the_same_tiles_only() {
        use vfs_input::{Channel, Input};
        use vfs_world::pavement::{area, generate};
        use vfs_world::vector::{VectorTile, decode_tile};
        const GENERATION: &str = "0d6c0060f370a3cceb3a155ca10c9b107a843e26e23174bc73174d1f31b7a45d";
        let kbos = crate::world::airport("KBOS").expect("KBOS");
        let dir = std::env::var("VFS_PAVEMENT_TILES").expect("VFS_PAVEMENT_TILES names the tiles' directory");
        let generation = std::env::var("VFS_PAVEMENT_GENERATION").unwrap_or_else(|_| GENERATION.to_owned());
        let tiles = || -> Vec<VectorTile> {
            area(&kbos)
                .expect("area")
                .into_iter()
                .map(|k| {
                    let bytes =
                        std::fs::read(format!("{dir}/KBOS/{}_{}.pbf", k.x, k.y)).expect("cached tile");
                    decode_tile(k, &generation, &bytes).expect("decodes")
                })
                .collect()
        };
        let layout =
            |tiles: &[VectorTile]| generate(&kbos, &tiles.iter().collect::<Vec<_>>()).expect("generates");

        // The start: the beginning of the layout's longest straight taxiway segment, heading
        // along it.
        let json: serde_json::Value = serde_json::from_str(layout(&tiles()).json()).expect("json");
        let mut longest = (0.0, [0.0; 3]);
        for feature in json["features"].as_array().expect("features") {
            if feature["source"]["tags"]["aeroway"] != "taxiway" {
                continue;
            }
            let points: Vec<[f64; 2]> =
                serde_json::from_value(feature["geometry"]["points"].clone()).expect("corridor");
            for pair in points.windows(2) {
                let [a, b] = [pair[0], pair[1]].map(|[lat, lon]| [lat * DEG, lon * DEG]);
                let north = (b[0] - a[0]) * 6_371_000.0;
                let east = (b[1] - a[1]) * 6_371_000.0 * a[0].cos();
                let length = north.hypot(east);
                if length > longest.0 {
                    longest = (length, [a[0], a[1], east.atan2(north).rem_euclid(std::f64::consts::TAU)]);
                }
            }
        }
        let (length, at) = longest;
        assert!(length > 150.0, "a straight of {length} m");

        // The surface as the window installs a generated layout: level ground three contact
        // tiles each way round the start, the airport's runways and the layout.
        let geoid = {
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
            Arc::new(Geoid::parse_pgm(&std::fs::read(path).expect("geoid file")).expect("geoid"))
        };
        let surface = |tiles: &[VectorTile]| {
            let mut surface = SurfaceSnapshot::new(geoid.clone());
            let centre = TileKey::at(at[0], at[1], CONTACT_ZOOM).expect("tile");
            for (dx, dy) in (-3..=3).flat_map(|dx| (-3..=3).map(move |dy| (dx, dy))) {
                let key = TileKey::new(
                    CONTACT_ZOOM,
                    centre.x.wrapping_add_signed(dx),
                    centre.y.wrapping_add_signed(dy),
                )
                .expect("tile");
                let heights = vec![5.0; TILE_SIZE * TILE_SIZE];
                surface
                    .insert_tile(Arc::new(TerrainTile::from_heights(key, heights).expect("heights")))
                    .expect("insert");
            }
            surface.set_airport_generated(&kbos, &layout(tiles)).expect("installs");
            Arc::new(surface)
        };
        let flown_on = surface(&tiles());
        let again = surface(&tiles());
        let mut changed_tiles = tiles();
        let middle = changed_tiles.len() / 2;
        changed_tiles[middle].content_hash = "0".repeat(64);
        let changed = surface(&changed_tiles);
        assert_eq!(again.patch_hash(), flown_on.patch_hash());
        assert_ne!(changed.patch_hash(), flown_on.patch_hash());

        for model in [Model::Systems, Model::M7Ground] {
            // 5 s starting the engine on the brakes, then the script: parking brake and brakes
            // off, a third of the throttle for 20 s, then idle and half brakes to the minute.
            let (mut engine, aircraft, shared, mut flown) = started_cold_at(model, &flown_on, at, 0.0);
            let mut input = Input::default();
            input.set_base(*lock(&shared.controls));
            for (channel, value) in [
                (Channel::ParkingBrake, 0.0),
                (Channel::BrakeLeft, 0.0),
                (Channel::BrakeRight, 0.0),
                (Channel::Throttle, 0.33),
            ] {
                input.hold(channel, value);
            }
            *lock(&shared.controls) = input.poll(0.0, None);
            flown.extend(ticked(&mut engine, &flown_on, &shared, ticks(20.0)));
            let rolled = flown.last().expect("rolled").0.sensors.ground_speed;
            for (channel, value) in
                [(Channel::BrakeLeft, 0.5), (Channel::BrakeRight, 0.5), (Channel::Throttle, 0.1)]
            {
                input.hold(channel, value);
            }
            *lock(&shared.controls) = input.poll(0.0, None);
            flown.extend(ticked(&mut engine, &flown_on, &shared, ticks(60.0) - flown.len()));
            assert!(rolled > 2.0, "{model:?}: taxiing at {rolled} m/s");
            for (i, (snapshot, pause)) in flown.iter().enumerate() {
                assert!(!snapshot.paused && pause.is_none(), "{model:?} tick {}: {pause:?}", i + 1);
            }
            let bytes = recorded(&mut engine, &shared).to_bytes().expect("bytes");
            let recording = || Recording::from_bytes(&bytes, &aircraft).expect("loads");
            assert_eq!(recording().header.ticks as usize, flown.len());

            // The same tiles: every tick again, bit for bit.
            engine.publish_terrain_snapshot(again.clone());
            let mut replay = None;
            apply(&mut engine, &mut replay, &shared, Command::Replay(Box::new(recording())));
            assert!(replay.is_some(), "{:?}", lock(&shared.notice));
            let mut replayed = Vec::new();
            while !shared.held.load(Ordering::Acquire) {
                assert!(replayed.len() < flown.len(), "{model:?}: the replay runs on");
                tick(&mut engine, &mut replay, &again, &shared).expect("replayed tick");
                replayed.push(lock(&shared.latest).clone().expect("published").0);
            }
            assert_eq!(replayed.len(), flown.len(), "{model:?}: every tick");
            let state = |s: &SimulationSnapshot| format!("{:?}", s.state);
            for (i, ((live, _), again)) in flown.iter().zip(&replayed).enumerate() {
                assert_eq!(state(live), state(again), "{model:?} tick {}", i + 1);
            }

            // One tile's content changed: the replay waits for the recording's ground at its
            // first tick, for a minute (`changed`), and flies nothing.
            shared.held.store(false, Ordering::Release);
            engine.publish_terrain_snapshot(changed.clone());
            let mut replay = None;
            apply(&mut engine, &mut replay, &shared, Command::Replay(Box::new(recording())));
            let start = format!("{:?}", engine.state);
            for _ in 0..ticks(2.0) {
                tick(&mut engine, &mut replay, &changed, &shared).expect("waiting tick");
                let notice = lock(&shared.notice).clone().unwrap_or_default();
                assert!(
                    notice.starts_with("Replay waiting for") && notice.ends_with("at tick 0"),
                    "{notice}"
                );
                assert!(!shared.held.load(Ordering::Acquire) && replay.is_some());
            }
            assert_eq!(format!("{:?}", engine.state), start, "{model:?}: nothing flown");
            eprintln!(
                "gate 9 {model:?}: {} ticks replayed bit for bit, refused with tile {:?} changed; \
                 taxied at {rolled:.2} m/s from a {length:.0} m straight",
                flown.len(),
                changed_tiles[middle].key
            );
        }
    }

    fn airport_surface(icao: &str) -> (vfs_world::airports::Airport, Arc<SurfaceSnapshot>) {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Arc::new(Geoid::parse_pgm(&std::fs::read(path).expect("geoid file")).expect("geoid"));
        let airport =
            vfs_world::airports::airports().into_iter().find(|a| a.icao == icao).expect("airport exists");
        let mut surface = SurfaceSnapshot::new(geoid);
        surface.set_airport(&airport).expect("set airport");
        (airport, Arc::new(surface))
    }

    fn distance_m(a: [f64; 3], b: [f64; 3]) -> f64 {
        let dx = a[0] - b[0];
        let dy = a[1] - b[1];
        let dz = a[2] - b[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    #[test]
    fn runway_ready_starts_and_holds_at_kjac_and_kbos() {
        for (icao, runway) in [("KJAC", "19"), ("KBOS", "22R")] {
            let (airport, surface) = airport_surface(icao);
            for model in [Model::Systems, Model::M7Ground, Model::M7GroundWind] {
                let aircraft_def = model.aircraft();
                let start = runway_start(&airport, runway, &surface, &aircraft_def).expect("runway_start");
                let env = EnvironmentSnapshot {
                    terrain: surface.clone(),
                    weather: Weather::default(),
                    utc: UTC,
                    turbulence_seed: TURBULENCE_SEED,
                };
                let (mut eng, _aircraft) =
                    engine(env, &start, SystemsInitialCondition::Running, model).expect("engine starts");
                assert!(!eng.paused, "{icao} {runway} {model:?}: unpaused");
                assert!(
                    eng.controls.systems.expect("systems controls").parking_brake,
                    "{icao} {runway} {model:?}: parking brake set"
                );
                assert!(
                    (eng.state.rpm - GROUND_IDLE_RPM).abs() < 1e-9,
                    "{icao} {runway} {model:?}: initial rpm {}",
                    eng.state.rpm
                );

                let origin = eng.state.position;
                // Run a 30 s hold on both airports and both ground models while keeping debug-build
                // test runtime bounded across all 6 airport/model combinations.
                let secs = match (icao, model) {
                    ("KJAC", Model::Systems) | ("KBOS", Model::M7Ground) => 30.0,
                    _ => 10.0,
                };
                let steps = (secs / PHYSICS_DT).round() as u32;
                let mut max_disp = 0.0_f64;
                let mut snap = eng.snapshot().expect("initial snapshot");
                let init_sys = snap.systems.as_ref().expect("systems");
                let init_oil_pa = init_sys.engine.oil_pressure_pa;
                assert!(
                    (255_000.0..=265_000.0).contains(&init_oil_pa),
                    "{icao} {runway} {model:?}: initial oil pressure {init_oil_pa} Pa (expected ~260 kPa at idle RPM)"
                );
                assert!(
                    !init_sys.annunciators.low_oil_pressure,
                    "{icao} {runway} {model:?}: low oil pressure annunciator active on start"
                );
                for step_idx in 0..steps {
                    snap = eng.step().expect("step");
                    assert!(!snap.paused, "{icao} {runway} {model:?}: paused at tick {step_idx}");
                    assert!(!snap.state.crashed, "{icao} {runway} {model:?}: crashed at tick {step_idx}");
                    assert!(
                        snap.systems.as_ref().expect("systems").engine.combusting,
                        "{icao} {runway} {model:?}: lost combustion at tick {step_idx}"
                    );
                    max_disp = max_disp.max(distance_m(origin, snap.state.position));
                }
                let final_rpm = snap.systems.as_ref().expect("systems").engine.rpm;
                assert!(
                    (600.0..=720.0).contains(&final_rpm),
                    "{icao} {runway} {model:?}: final rpm {final_rpm}"
                );
                assert!(max_disp < 0.25, "{icao} {runway} {model:?}: moved {max_disp:.4} m over {secs} s");
                eprintln!(
                    "runway_ready {icao} {runway} {model:?}: {secs:.0} s, init oil {init_oil_pa:.0} Pa, final rpm {final_rpm:.1}, max disp {max_disp:.4} m"
                );
            }
        }
    }

    #[test]
    fn runway_ready_records_and_replays_bit_for_bit() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Arc::new(Geoid::parse_pgm(&std::fs::read(path).expect("geoid file")).expect("geoid"));
        for (icao, runway, model) in [("KJAC", "19", Model::Systems), ("KBOS", "22R", Model::M7GroundWind)] {
            let airport =
                vfs_world::airports::airports().into_iter().find(|a| a.icao == icao).expect("airport exists");
            let mut surface = SurfaceSnapshot::new(geoid.clone());
            let centre = TileKey::at(airport.lat, airport.lon, CONTACT_ZOOM).expect("tile");
            for (dx, dy) in (-2..=2).flat_map(|dx| (-2..=2).map(move |dy| (dx, dy))) {
                let key = TileKey::new(
                    CONTACT_ZOOM,
                    centre.x.wrapping_add_signed(dx),
                    centre.y.wrapping_add_signed(dy),
                )
                .expect("tile");
                let heights = vec![airport.elevation as f32; TILE_SIZE * TILE_SIZE];
                surface
                    .insert_tile(Arc::new(TerrainTile::from_heights(key, heights).expect("heights")))
                    .expect("insert");
            }
            surface.set_airport(&airport).expect("set airport");
            let surface = Arc::new(surface);
            let aircraft_def = model.aircraft();
            let start = runway_start(&airport, runway, &surface, &aircraft_def).expect("runway_start");
            let terrain = Arc::new(WorldTerrain::new((*surface).clone()));
            let flight = Flight::start(
                terrain,
                &start,
                SystemsInitialCondition::Running,
                Weather::default(),
                UTC,
                model,
            )
            .expect("Flight::start");
            assert!(
                flight.trimmed.systems.expect("systems controls").parking_brake,
                "{icao} {runway} {model:?}: parking brake propagated to trimmed"
            );
            flight.release();
            let first = wait_for(&flight, 1);
            wait_for(&flight, first.sequence + 120);
            flight.set_held(true);
            let ticks = flight.replays_exactly().expect("runway ready flight replays");
            assert!(ticks >= 120, "{icao} {runway} {model:?}: only {ticks} ticks recorded");
            eprintln!("runway_ready replay {icao} {runway} {model:?}: {ticks} ticks replayed bit for bit");
        }
    }

    /// Keflavík, and as it was while its runways went up with their ground.
    fn keflavik() -> [Airport; 2] {
        use vfs_world::catalogue::catalogue;
        let airport = catalogue().by_exact_code("BIKF").expect("Keflavík").airport().expect("its runways");
        let mut raised = airport.clone();
        for runway in &mut raised.runways {
            let up = runway.undulation.expect("the geoid there");
            (runway.elevation, runway.end_elevation) = (runway.elevation + up, runway.end_elevation + up);
        }
        [airport, raised]
    }

    /// `airport`'s runways, on level ground `height` metres up, or before any has come.
    fn ground_at(airport: &Airport, height: Option<f32>) -> Arc<SurfaceSnapshot> {
        let mut surface = level(2000.0);
        let under = TileKey::at(airport.lat, airport.lon, CONTACT_ZOOM).expect("tile");
        for (key, height) in under.neighbours().chain([under]).zip(std::iter::repeat(height)) {
            let Some(height) = height else { continue };
            let heights = vec![height; TILE_SIZE * TILE_SIZE];
            let tile = TerrainTile::from_heights(key, heights).expect("heights");
            surface.insert_tile(Arc::new(tile)).expect("insert");
        }
        surface.set_airport(airport).expect("its runways");
        Arc::new(surface)
    }

    /// The trainer 600 m over the sea at `airport`.
    fn flying_over(airport: &Airport, surface: &Arc<SurfaceSnapshot>) -> (SimulationEngine, Shared) {
        let start = InitialCondition {
            lat: airport.lat,
            lon: airport.lon,
            altitude_msl: 600.0,
            airspeed: 85.0 * KNOT,
            ..InitialCondition::default()
        };
        let running = SystemsInitialCondition::Running;
        let (mut engine, _) = engine(environment(surface), &start, running, Model::Systems).expect("engine");
        let shared = Shared::default();
        apply(&mut engine, &mut None, &shared, Command::Begin);
        *lock(&shared.controls) = engine.controls;
        (engine, shared)
    }

    /// Half a second flown there.
    fn recorded_over(airport: &Airport, surface: &Arc<SurfaceSnapshot>) -> Box<Recording> {
        let (mut engine, shared) = flying_over(airport, surface);
        ticked(&mut engine, surface, &shared, 60);
        Box::new(engine.recording().expect("recording"))
    }

    /// Gate 10 of docs/design/m8-arctic-terrain.md: a flight recorded at Keflavík while its ground
    /// was read a geoid's height too high is refused, by the tile that changed.
    #[test]
    fn a_flight_recorded_on_the_far_north_s_old_ground_is_refused_by_its_tile() {
        let [airport, raised] = keflavik();
        let now = ground_at(&airport, Some(52.0));
        // The tiles alone changed, or its runways came down with them.
        for (before, waits) in [(&airport, 1), (&raised, ticks(60.0) + 1)] {
            let recording = recorded_over(&airport, &ground_at(before, Some(118.0)));
            let (mut engine, shared) = flying_over(&airport, &now);
            let mut replay = None;
            apply(&mut engine, &mut replay, &shared, Command::Replay(recording));
            let start = engine.snapshot().expect("snapshot").state;
            for waited in 1..=waits {
                assert!(replay.is_some(), "gave up after {waited}");
                tick(&mut engine, &mut replay, &now, &shared).expect("tick");
            }
            assert!(replay.is_none(), "{:?}", lock(&shared.notice));
            let name = TileKey::at(airport.lat, airport.lon, CONTACT_ZOOM).expect("tile").name();
            let notice = lock(&shared.notice).clone().expect("a notice");
            assert!(notice.contains(&format!("terrain {name} changed content at tick 0")), "{notice}");
            assert_eq!(format!("{:?}", engine.snapshot().expect("snapshot").state), format!("{start:?}"));
        }
    }

    /// The minute a replay gives its runways is counted from when every tile is here: tiles that
    /// took longer than that to come don't use it up.
    #[test]
    fn a_replay_whose_tiles_are_slow_still_waits_for_its_runways() {
        let [airport, raised] = keflavik();
        let recorded_on = ground_at(&airport, Some(52.0));
        let recording = recorded_over(&airport, &recorded_on);
        let (mut engine, shared) = flying_over(&airport, &recorded_on);
        let mut replay = None;
        apply(&mut engine, &mut replay, &shared, Command::Replay(recording));
        // No tiles, then the tiles under other runways, twice over, then all of it.
        let (nothing, tiles) = (ground_at(&airport, None), ground_at(&raised, Some(52.0)));
        for (surface, seconds) in [(&nothing, 61.0), (&tiles, 59.0), (&nothing, 1.0), (&tiles, 59.0)] {
            engine.publish_terrain_snapshot(surface.clone());
            for _ in 0..ticks(seconds) {
                tick(&mut engine, &mut replay, surface, &shared).expect("a waiting tick");
                let notice = lock(&shared.notice).clone().expect("a notice");
                assert!(replay.is_some() && notice.starts_with("Replay waiting for"), "{notice}");
            }
        }
        engine.publish_terrain_snapshot(recorded_on.clone());
        (0..60).for_each(|_| tick(&mut engine, &mut replay, &recorded_on, &shared).expect("tick"));
        let notice = lock(&shared.notice).clone().expect("a notice");
        assert!(replay.is_none() && notice.contains("finished"), "{notice}");
    }

    /// The trainer at 85 kt over level ground, released and with its controls where they trimmed.
    fn airborne(surface: &Arc<SurfaceSnapshot>) -> (SimulationEngine, Shared) {
        airborne_at(surface, 85.0)
    }

    /// As much at `knots`, indicated.
    fn airborne_at(surface: &Arc<SurfaceSnapshot>, knots: f64) -> (SimulationEngine, Shared) {
        let start = InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: 2_600.0,
            airspeed: knots * KNOT,
            ..InitialCondition::default()
        };
        let running = SystemsInitialCondition::Running;
        let (mut engine, _) = engine(environment(surface), &start, running, Model::Systems).expect("engine");
        let shared = Shared::default();
        apply(&mut engine, &mut None, &shared, Command::Begin);
        *lock(&shared.controls) = engine.controls;
        ticked(&mut engine, surface, &shared, 10);
        (engine, shared)
    }

    /// Gate 4 of docs/design/m8-autopilot-buttons.md: where the simulation refuses AP, it's off, and
    /// the label says why.
    #[test]
    fn a_refused_autopilot_shows_as_refused_and_why() {
        use crate::autopilot::{Control, Press, Watch};
        use vfs_avionics::PanelPower;
        let surface = Arc::new(level(2000.0));
        let trainer = trainer_with_systems();
        let definition = trainer.systems.as_ref().expect("systems");
        let breaker =
            definition.electrical.circuits.iter().find(|c| c.id == "autopilot").expect("its breaker");
        let refused = |engine: &mut SimulationEngine, shared: &Shared| {
            let mut watch = Watch::default();
            watch.pressed(Press::On);
            apply(engine, &mut None, shared, Command::Press(Press::On));
            let mut flashed = false;
            for (snapshot, _) in ticked(engine, &surface, shared, ticks(1.0)) {
                assert!(!snapshot.autopilot.enabled);
                let systems = snapshot.systems.as_ref().expect("systems");
                let power = PanelPower::of_systems(systems, Some(definition)).expect("circuits");
                watch.look(&snapshot, power, PHYSICS_DT);
                flashed |= watch.flash().is_some();
            }
            assert!(flashed, "within a second");
            Control::Engage.says(&engine.ap, &watch, |heading| heading)
        };
        let (mut engine, _, shared, _) = started_cold(Model::Systems, &surface, 1.0);
        // The avionics switch is still off: no power. With it on, it's the ground.
        assert_eq!(refused(&mut engine, &shared), "refused, it has no power");
        lock(&shared.controls).systems.as_mut().expect("systems").electrical.avionics_master = true;
        ticked(&mut engine, &surface, &shared, 10);
        assert_eq!(refused(&mut engine, &shared), "refused, the wheels are on the ground");
        for master in [false, true] {
            let (mut engine, shared) = airborne(&surface);
            let mut controls = *lock(&shared.controls);
            let electrical = &mut controls.systems.as_mut().expect("systems").electrical;
            if master {
                (electrical.master_battery, electrical.master_alternator) = (false, false);
            } else {
                electrical.breakers_closed &= !(1 << breaker.slot);
            }
            *lock(&shared.controls) = controls;
            ticked(&mut engine, &surface, &shared, 10);
            assert_eq!(refused(&mut engine, &shared), "refused, it has no power", "master {master}");
        }
        let (flight, ..) = failing(Fault::Error);
        flight.send(Command::Press(Press::On));
        let mut watch = Watch::default();
        watch.pressed(Press::On);
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(50));
            let snapshot = flight.snapshot().expect("the last one");
            assert!(!snapshot.autopilot.enabled);
            watch.look(&snapshot, PanelPower { autopilot: true, ..PanelPower::default() }, 0.05);
        }
        let label = Control::Engage.says(&AutopilotCommand::default(), &watch, |heading| heading);
        assert_eq!((label.as_str(), watch.flash().is_some()), ("refused, the flight has stopped", true));
    }

    /// Gate 8: below 70 KIAS neither the button nor the overlay switches it on, and at 70 both do.
    #[test]
    fn the_autopilot_needs_seventy_knots_to_come_on_and_none_to_stay() {
        use crate::autopilot::{Control, Edit, Press, Watch};
        use vfs_avionics::PanelPower;
        use vfs_core::types::VerticalMode;
        let surface = Arc::new(level(2000.0));
        let reads = |snapshot: &SimulationSnapshot| {
            let lines = snapshot.systems.as_ref().and_then(|s| s.pitot_static.as_ref());
            lines.expect("its instruments").indicated_airspeed_mps / KNOT
        };
        let level_off = AutopilotCommand {
            enabled: true,
            heading_hold: true,
            vertical_mode: VerticalMode::VerticalSpeed,
            ..AutopilotCommand::default()
        };
        let edit = Edit::noted(AutopilotCommand::default(), level_off, None);
        for button in [true, false] {
            let sent = || if button { Command::Press(Press::On) } else { Command::Autopilot(edit) };
            let (mut engine, shared) = airborne_at(&surface, 68.0);
            let slow = reads(&lock(&shared.latest).clone().expect("a tick").0);
            assert!((65.0..70.0).contains(&slow), "{slow}");
            let (before, mut watch) = (engine.ap, Watch::default());
            watch.pressed(Press::On);
            apply(&mut engine, &mut None, &shared, sent());
            assert_eq!(engine.ap, before);
            assert!(lock(&shared.notice).take().is_some_and(|notice| notice.contains("70 kt")));
            for (snapshot, _) in ticked(&mut engine, &surface, &shared, ticks(1.0)) {
                assert!(!snapshot.autopilot.enabled);
                watch.look(&snapshot, PanelPower { autopilot: true, ..PanelPower::default() }, PHYSICS_DT);
            }
            assert!(watch.flash().is_some());
            assert_eq!(
                Control::Engage.says(&engine.ap, &watch, |heading| heading),
                "refused, it needs 70 kt"
            );

            let (mut engine, shared) = airborne_at(&surface, 72.0);
            let fast = reads(&lock(&shared.latest).clone().expect("a tick").0);
            assert!((70.0..75.0).contains(&fast), "{fast}");
            apply(&mut engine, &mut None, &shared, sent());
            assert!(engine.ap.enabled);
            // The power comes off, and it holds on as it slows. So does a command for one that's on.
            lock(&shared.controls).throttle = 0.0;
            let slowed = (0..60).find_map(|_| {
                let (snapshot, _) = ticked(&mut engine, &surface, &shared, ticks(1.0)).pop().expect("ticks");
                assert!(snapshot.autopilot.enabled, "at {:.0} kt", reads(&snapshot));
                (reads(&snapshot) < 65.0).then_some(())
            });
            assert!(slowed.is_some(), "it never slowed");
            let faster = AutopilotCommand { airspeed: engine.ap.airspeed + 1.0, ..engine.ap };
            let again = Command::Autopilot(Edit::noted(engine.ap, faster, None));
            apply(&mut engine, &mut None, &shared, again);
            assert!(engine.ap.enabled && lock(&shared.notice).is_none());
        }
    }

    /// Gate 5: the pilot takes the yoke while knobs are turned, and it stays off.
    #[test]
    fn a_knob_turned_as_the_autopilot_drops_out_never_switches_it_on_again() {
        use crate::autopilot::{Press, Watch};
        let surface = Arc::new(level(2000.0));
        let knobs = [
            Press::TurnBug(1.0),
            Press::Select { clicks: 1, step: 30.48 },
            Press::Climb(1),
            Press::Heading,
            Press::Altitude,
            Press::VerticalSpeed,
            Press::Airspeed,
        ];
        for press in knobs {
            let (mut engine, shared) = airborne(&surface);
            apply(&mut engine, &mut None, &shared, Command::Press(Press::On));
            let flying = ticked(&mut engine, &surface, &shared, ticks(1.0));
            assert!(flying.iter().all(|(s, _)| s.autopilot.enabled));
            let (mut dropped, mut watch) = (None, Watch::default());
            for tick in 0..40 {
                if tick == 10 {
                    lock(&shared.controls).aileron += 0.5;
                }
                apply(&mut engine, &mut None, &shared, Command::Press(press));
                assert_eq!(*lock(&shared.notice), None, "{press:?} is taken");
                let (snapshot, _) = ticked(&mut engine, &surface, &shared, 1).remove(0);
                watch.look(&snapshot, vfs_avionics::PanelPower::default(), PHYSICS_DT);
                if !snapshot.autopilot.enabled {
                    dropped = dropped.or(Some(tick));
                }
                assert_eq!(snapshot.autopilot.enabled, dropped.is_none(), "{press:?} at tick {tick}");
                assert_eq!(watch.flash().is_some(), dropped.is_some(), "{press:?} at tick {tick}");
            }
            assert_eq!(dropped, Some(10), "{press:?}");
        }
    }

    /// Gate AH8 (docs/design/m7-altitude-hold.md): a flight on the newest law replays to the bit. One
    /// from before it replays on its own, and flown on from there stays on it, in one recording. A
    /// law this version doesn't know is refused, and the flight that was running goes on.
    #[test]
    fn ah8_a_recording_keeps_its_altitude_hold() {
        use crate::autopilot::Press;
        const OLDER: &str = "This flight keeps the older altitude hold";
        let surface = Arc::new(level_around(2000.0, 3));
        let climb = |engine: &mut SimulationEngine, shared: &Shared| {
            for press in [Press::On, Press::Climb(3), Press::Altitude] {
                apply(engine, &mut None, shared, Command::Press(press));
                ticked(engine, &surface, shared, ticks(5.0));
            }
            format!("{:?}", engine.state)
        };
        let started = |law: Law| {
            let (mut engine, shared) = airborne(&surface);
            engine.reset(engine.state.clone(), engine.controls).expect("a new flight");
            assert_eq!(engine.autopilot.law(), FLOWN, "the window's flights");
            engine.set_autopilot_law(law).expect("not flown yet");
            engine.paused = false;
            (engine, shared)
        };
        let replayed = |recording: &Recording| {
            let (mut engine, shared) = airborne(&surface);
            let mut replay = None;
            apply(&mut engine, &mut replay, &shared, Command::Replay(Box::new(recording.clone())));
            shared.held.store(false, Ordering::Release);
            for _ in 0..recording.header.ticks {
                assert!(replay.is_some(), "{:?}", lock(&shared.notice));
                tick(&mut engine, &mut replay, &surface, &shared).expect("replayed");
            }
            assert!(replay.is_none() && shared.held.load(Ordering::Acquire), "every tick");
            let notice = lock(&shared.notice).clone().expect("a notice");
            assert!(notice.starts_with("Replay finished"), "{notice}");
            (engine, shared, notice)
        };
        let aircraft = Model::Systems.aircraft();
        let header = |bytes: &[u8]| {
            // The first two lines: what the file is, and the header.
            let end = bytes.iter().enumerate().filter(|(_, b)| **b == b'\n').nth(1).expect("two lines").0;
            String::from_utf8(bytes[..end].to_vec()).expect("a header")
        };

        let (mut engine, shared) = started(Law::NEWEST);
        let newest = climb(&mut engine, &shared);
        let recording = recorded(&mut engine, &shared);
        let bytes = recording.to_bytes().expect("saved");
        assert!(header(&bytes).contains("\"autopilotLaw\":3"), "{}", header(&bytes));
        assert_eq!(Recording::from_bytes(&bytes, &aircraft).expect("loaded"), recording);
        let (mut again, shared, notice) = replayed(&recording);
        assert_eq!(format!("{:?}", again.state), newest);
        assert!(!notice.contains(OLDER), "{notice}");
        // Flown on from there it stays on it (m8-players-on-law-1.md, PL3).
        shared.held.store(false, Ordering::Release);
        climb(&mut again, &shared);
        assert_eq!(recorded(&mut again, &shared).header.autopilot_law, 3);
        apply(&mut again, &mut None, &shared, Command::Begin);
        assert_eq!(again.autopilot.law(), FLOWN);

        // One from before there was a second law: its bytes don't name one.
        let (mut engine, shared) = started(Law::KeptAngle);
        let before = climb(&mut engine, &shared);
        assert_ne!(before, newest, "the laws fly differently");
        assert!(engine.set_autopilot_law(Law::NEWEST).is_err(), "once flown");
        let recording = recorded(&mut engine, &shared);
        let bytes = recording.to_bytes().expect("saved");
        assert!(!header(&bytes).contains("autopilotLaw"), "{}", header(&bytes));
        let old = Recording::from_bytes(&bytes, &aircraft).expect("loaded");
        let (mut engine, shared, notice) = replayed(&old);
        assert_eq!(format!("{:?}", engine.state), before);
        assert_eq!(notice.contains(OLDER), FLOWN != Law::KeptAngle, "{notice}");
        shared.held.store(false, Ordering::Release);
        let flown_on = climb(&mut engine, &shared);
        let taken_over = recorded(&mut engine, &shared);
        assert_eq!((taken_over.header.autopilot_law, taken_over.header.ticks), (1, 2 * old.header.ticks));
        assert_eq!(format!("{:?}", replayed(&taken_over).0.state), flown_on);
        // The next flight is on the window's again.
        apply(&mut engine, &mut None, &shared, Command::Begin);
        assert_eq!(engine.autopilot.law(), FLOWN);

        // A law from later on, from a file and by hand.
        let (mut engine, shared) = started(Law::NEWEST);
        climb(&mut engine, &shared);
        let mut recording = recorded(&mut engine, &shared);
        let bytes = recording.to_bytes().expect("saved");
        let at = header(&bytes).find("\"autopilotLaw\":3").expect("named") + "\"autopilotLaw\":".len();
        let refused = "recorded with a newer autopilot (law 4); this version knows 1 to 3";
        let mut newer = bytes.clone();
        newer[at] = b'4';
        assert_eq!(Recording::from_bytes(&newer, &aircraft).unwrap_err().to_string(), refused);
        newer[at] = b'0';
        assert!(Recording::from_bytes(&newer, &aircraft).is_err());
        recording.header.autopilot_law = 4;
        let (running, mut replay) = (format!("{:?}", engine.state), None);
        apply(&mut engine, &mut replay, &shared, Command::Replay(Box::new(recording)));
        assert_eq!(lock(&shared.notice).as_deref(), Some(refused));
        assert!(replay.is_none() && engine.ap.enabled && engine.autopilot.law() == Law::NEWEST);
        assert_eq!(format!("{:?}", engine.state), running);
        let sequence = engine.snapshot().expect("a snapshot").sequence;
        let on = ticked(&mut engine, &surface, &shared, 120);
        assert_eq!(on.last().expect("flown").0.sequence, sequence + 120, "it goes on");
    }

    /// Gates PL1 and PL2 (docs/design/m8-players-on-law-1.md): the window's flight is on the first law, to
    /// the bit and in its recording. It takes no NAV or APR, from the panel or sent to it straight, and the
    /// low-speed sign stays dark.
    #[test]
    fn pl_the_window_s_flights_are_on_the_first_law() {
        use crate::autopilot::Press;
        use crate::course::{Courses, Mode};
        use crate::low_speed::LowSpeed;
        use vfs_core::types::Guide;
        let surface = Arc::new(level_around(2000.0, 3));
        // At idle and 4 m/s of climb asked for, from 85 kt.
        let slows = |law: Option<Law>| {
            let (mut engine, shared) = airborne(&surface);
            engine.reset(engine.state.clone(), engine.controls).expect("a new flight");
            if let Some(law) = law {
                engine.set_autopilot_law(law).expect("not flown yet");
            }
            engine.paused = false;
            for press in [Press::On, Press::Heading, Press::Altitude, Press::Climb(8)] {
                apply(&mut engine, &mut None, &shared, Command::Press(press));
                ticked(&mut engine, &surface, &shared, ticks(1.0));
            }
            lock(&shared.controls).throttle = 0.3;
            let [mut sign, mut by_the_guard] = [LowSpeed::default(), LowSpeed::default()];
            let mut lit = [false; 2];
            for _ in 0..45 {
                for (snapshot, _) in ticked(&mut engine, &surface, &shared, ticks(1.0)) {
                    sign.look(&snapshot, Law::numbered(shared.law.load(Ordering::Acquire)).expect("a law"));
                    by_the_guard.look(&snapshot, Law::NEWEST);
                    lit = [lit[0] || sign.lit(), lit[1] || by_the_guard.lit()];
                }
            }
            let state = format!("{:?}", engine.state);
            (engine, shared, state, lit)
        };
        let (mut engine, shared, state, lit) = slows(None);
        assert_eq!(engine.autopilot.law(), Law::KeptAngle);
        assert_eq!(lit, [false, true], "the sign, and what it would be with the guard");
        assert!(state == slows(Some(Law::KeptAngle)).2 && state != slows(Some(Law::NEWEST)).2);
        assert_eq!(recorded(&mut engine, &shared).header.autopilot_law, 1);

        let why = no_lines(&engine, false);
        assert_eq!((why, *lock(&shared.no_lines)), (Some("not on this altitude hold yet"), why));
        for mode in [Mode::Nav, Mode::Approach] {
            assert_eq!(Courses::default().press(mode, why), None);
        }
        let (mut engine, shared) = airborne(&surface);
        apply(&mut engine, &mut None, &shared, Command::Press(Press::On));
        let on = engine.ap;
        let line = Guide { latitude: LAT, longitude: LON, course: 10.0, slope: None };
        apply(&mut engine, &mut None, &shared, Command::Press(Press::Follow(line)));
        let notice = lock(&shared.notice).clone().expect("a notice");
        assert!(notice.contains("NAV or APR on the older altitude hold"), "{notice}");
        assert!(on.enabled && engine.ap == on);
        ticked(&mut engine, &surface, &shared, ticks(1.0));
        assert!(engine.ap.enabled && !engine.paused, "it goes on");
    }

    /// Gate 6: a flight with every control used replays to the bit, one input a press, and what's
    /// pressed during the replay changes nothing.
    #[test]
    fn the_autopilot_s_buttons_replay_and_a_replay_ignores_them() {
        use crate::autopilot::{Edit, Press};
        let surface = Arc::new(level_around(2000.0, 3));
        let (mut engine, shared) = airborne(&surface);
        let presses = [
            Press::On,
            Press::TurnBug(20.0),
            Press::Climb(1),
            Press::Airspeed,
            Press::Altitude,
            Press::Select { clicks: 2, step: 30.48 },
            Press::VerticalSpeed,
            Press::Climb(-1),
            Press::Heading,
            Press::Heading,
            Press::Off,
            Press::On,
        ];
        for press in presses {
            apply(&mut engine, &mut None, &shared, Command::Press(press));
            ticked(&mut engine, &surface, &shared, ticks(2.0));
        }
        let live = lock(&shared.latest).clone().expect("published").0;
        assert!(live.autopilot.enabled, "still flying: {:?}", live.autopilot);
        let recording = recorded(&mut engine, &shared);
        assert!(recording.body.events.len() <= presses.len() + 1, "{} inputs", recording.body.events.len());
        for meddling in [false, true] {
            let mut replay = None;
            apply(&mut engine, &mut replay, &shared, Command::Replay(Box::new(recording.clone())));
            shared.held.store(false, Ordering::Release);
            let mut count = 0;
            while !shared.held.load(Ordering::Acquire) {
                if meddling && count % 50 == 0 {
                    apply(&mut engine, &mut replay, &shared, Command::Press(presses[count / 50 % 12]));
                    let edit = Edit::noted(engine.ap, AutopilotCommand::default(), None);
                    apply(&mut engine, &mut replay, &shared, Command::Autopilot(edit));
                    assert!(lock(&shared.notice).as_ref().is_some_and(|notice| notice.contains("replay")));
                }
                tick(&mut engine, &mut replay, &surface, &shared).expect("replayed");
                count += 1;
                assert!(count <= recording.header.ticks as usize, "the replay runs on");
            }
            let again = lock(&shared.latest).clone().expect("published").0;
            assert_eq!(count, recording.header.ticks as usize);
            assert_eq!(format!("{:?}", again.state), format!("{:?}", live.state), "meddling {meddling}");
        }
    }
}
