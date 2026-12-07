//! Fixed 120 Hz lifecycle and resumable, resident-terrain replay.
use crate::{
    autopilot::Autopilot,
    dynamics::PHYSICS_DT,
    error::SimError,
    recording::{
        InputEvent, MAX_TICKS, MaterialReference, Recording, RecordingBody, TerrainReference, from_bits,
    },
    sensors::read_sensors,
    trim::{InitialCondition, trim_aircraft},
    types::*,
    validation::*,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard},
};
use vfs_core::{
    flight_model::ContactMaterialSample,
    geodesy::{from_ecef, ned_basis},
    math::{dot, max, norm},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PauseReason {
    TerrainUnavailable { tile_key: String },
    Crashed,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnavailableTerrain {
    pub tick: u32,
    pub tile_key: String,
}
#[derive(Debug, Default)]
struct CaptureLog {
    tick: u32,
    references: BTreeMap<(String, String, u8), TerrainReference>,
    materials: BTreeMap<(String, String, String, bool), MaterialReference>,
    unavailable: Option<UnavailableTerrain>,
    unidentified: Option<UnavailableTerrain>,
    changed: Option<UnavailableTerrain>,
}
fn guard(log: &Mutex<CaptureLog>) -> MutexGuard<'_, CaptureLog> {
    log.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
#[derive(Debug)]
struct RecordingTerrain {
    source: Arc<dyn TerrainSampler>,
    log: Arc<Mutex<CaptureLog>>,
}
impl TerrainSampler for RecordingTerrain {
    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
        self.source.replay_identity(lat, lon)
    }
    /// Forwarded, and logged for the recording: an explicit material without a complete
    /// identity can't promise exact replay.
    fn contact_material(&self, lat: f64, lon: f64) -> Option<ContactMaterialSample> {
        let answer = self.source.contact_material(lat, lon);
        if let Some(sample) = &answer {
            let tile_key = self.source.sample(lat, lon).tile_key;
            let mut log = guard(&self.log);
            if log.tick <= MAX_TICKS {
                let identified = sample.content_identity.len() == 64
                    && sample.content_identity.bytes().all(|v| v.is_ascii_hexdigit());
                if !sample.inferred && !identified && log.unidentified.is_none() {
                    log.unidentified =
                        Some(UnavailableTerrain { tick: log.tick, tile_key: tile_key.clone() });
                }
                let reference =
                    MaterialReference { tile_key, sample: sample.clone(), latitude: lat, longitude: lon };
                if log.materials.len() <= 65536 {
                    log.materials.entry(reference.identity()).or_insert(reference);
                }
            }
        }
        answer
    }
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let sample = self.source.sample(lat, lon);
        let resident = self.source.ready(lat, lon) && sample.quality != TerrainQuality::Stale;
        let content_identity = self.source.replay_identity(lat, lon);
        let mut log = guard(&self.log);
        if log.tick <= MAX_TICKS {
            if !resident && log.unavailable.is_none() {
                log.unavailable =
                    Some(UnavailableTerrain { tick: log.tick, tile_key: sample.tile_key.clone() });
            }
            if content_identity.is_none() && log.unidentified.is_none() {
                log.unidentified =
                    Some(UnavailableTerrain { tick: log.tick, tile_key: sample.tile_key.clone() });
            }
            let reference = TerrainReference {
                tile_key: sample.tile_key.clone(),
                patch_hash: sample.patch_hash.clone(),
                content_identity: content_identity.unwrap_or_default(),
                quality: sample.quality,
                latitude: lat,
                longitude: lon,
            };
            if log.references.len() <= 65536 {
                if log
                    .references
                    .get(&reference.identity())
                    .is_some_and(|old| old.content_identity != reference.content_identity)
                    && log.changed.is_none()
                {
                    log.changed =
                        Some(UnavailableTerrain { tick: log.tick, tile_key: sample.tile_key.clone() });
                }
                log.references.entry(reference.identity()).or_insert(reference);
            }
        }
        sample
    }
    fn ready(&self, lat: f64, lon: f64) -> bool {
        self.source.ready(lat, lon)
    }
    fn geoid(&self, lat: f64, lon: f64) -> f64 {
        self.source.geoid(lat, lon)
    }
}
#[derive(Debug)]
pub struct SimulationEngine {
    pub state: SimulationState,
    pub controls: Controls,
    pub ap: AutopilotCommand,
    pub paused: bool,
    pub sequence: u64,
    pub environment: EnvironmentSnapshot,
    pub aircraft: AircraftDefinition,
    pub autopilot: Autopilot,
    pub pause_reason: Option<PauseReason>,
    initial_utc: f64,
    initial_seed: u32,
    initial_aircraft_digest: String,
    recording_surface: Arc<dyn TerrainSampler>,
    initial: SimulationState,
    initial_controls: Controls,
    initial_weather: Weather,
    initial_ap: AutopilotCommand,
    events: Vec<InputEvent>,
    accepted_faults: Option<vfs_core::systems::SystemsFaults>,
    pending_faults: Option<vfs_core::systems::SystemsFaults>,
    ticks: u32,
    last_actual: Option<Controls>,
    terrain: Arc<dyn TerrainSampler>,
    capture: Arc<Mutex<CaptureLog>>,
    #[cfg(feature = "golden-compat")]
    golden_compat_all_altitude_pause: bool,
}
impl SimulationEngine {
    pub fn new(
        environment: EnvironmentSnapshot,
        initial: &InitialCondition,
        aircraft: AircraftDefinition,
    ) -> Result<Self, SimError> {
        Self::new_with_systems(environment, initial, aircraft, Default::default())
    }
    pub fn new_with_systems(
        environment: EnvironmentSnapshot,
        initial: &InitialCondition,
        aircraft: AircraftDefinition,
        condition: vfs_core::systems::SystemsInitialCondition,
    ) -> Result<Self, SimError> {
        let (state, controls) = match condition {
            vfs_core::systems::SystemsInitialCondition::Running => {
                let trimmed = trim_aircraft(&aircraft, &environment, initial)?;
                (trimmed.state, trimmed.controls)
            }
            vfs_core::systems::SystemsInitialCondition::ColdAndDark => {
                crate::trim::create_state_with_systems(&aircraft, &environment, initial, 0.0, condition)?
            }
        };
        Self::from_state(environment, state, controls, aircraft)
    }
    pub fn from_state(
        mut environment: EnvironmentSnapshot,
        state: SimulationState,
        controls: Controls,
        aircraft: AircraftDefinition,
    ) -> Result<Self, SimError> {
        checked_state(&state, &aircraft)?;
        let controls = checked_controls(&controls)?;
        crate::systems::checked_pair(&state, &controls, &aircraft)?;
        checked_weather(&environment.weather)?;
        if !environment.utc.is_finite() {
            return Err(SimError::InvalidInput("UTC"));
        }
        let terrain = environment.terrain.clone();
        let capture = Arc::new(Mutex::new(CaptureLog::default()));
        environment.terrain = Arc::new(RecordingTerrain { source: terrain.clone(), log: capture.clone() });
        let recording_surface = environment.terrain.clone();
        let initial_aircraft_digest = crate::recording::definition_hash(&aircraft)?;
        Ok(Self {
            initial_utc: environment.utc,
            initial_seed: environment.turbulence_seed,
            initial_aircraft_digest,
            recording_surface,
            accepted_faults: state.systems.as_ref().map(|s| s.faults),
            pending_faults: None,
            initial: state.clone(),
            initial_controls: controls,
            initial_weather: environment.weather,
            initial_ap: autopilot_off(),
            state,
            controls,
            ap: autopilot_off(),
            paused: true,
            sequence: 0,
            environment,
            aircraft,
            autopilot: Autopilot::new(),
            pause_reason: None,
            events: Vec::new(),
            ticks: 0,
            last_actual: None,
            terrain,
            capture,
            #[cfg(feature = "golden-compat")]
            golden_compat_all_altitude_pause: false,
        })
    }
    /// Only the frozen-source comparison harness enables the old all-altitude gate.
    #[cfg(feature = "golden-compat")]
    pub fn enable_golden_compat_all_altitude_pause(&mut self) {
        self.golden_compat_all_altitude_pause = true;
    }
    pub fn reset(&mut self, state: SimulationState, controls: Controls) -> Result<(), SimError> {
        checked_state(&state, &self.aircraft)?;
        let controls = checked_controls(&controls)?;
        crate::systems::checked_pair(&state, &controls, &self.aircraft)?;
        self.initial_utc = self.environment.utc;
        self.initial_seed = self.environment.turbulence_seed;
        self.initial_aircraft_digest = crate::recording::definition_hash(&self.aircraft)?;
        self.accepted_faults = state.systems.as_ref().map(|s| s.faults);
        self.pending_faults = None;
        self.initial = state.clone();
        self.state = state;
        self.controls = controls;
        self.initial_controls = controls;
        self.initial_weather = self.environment.weather;
        self.initial_ap = autopilot_off();
        self.last_actual = None;
        self.ap = autopilot_off();
        self.autopilot.reset();
        self.sequence = 0;
        self.ticks = 0;
        self.events.clear();
        self.pause_reason = None;
        *guard(&self.capture) = CaptureLog::default();
        Ok(())
    }
    pub fn set_controls(&mut self, controls: Controls) -> Result<(), SimError> {
        let controls = checked_controls(&controls)?;
        crate::systems::checked_pair(&self.state, &controls, &self.aircraft)?;
        self.controls = controls;
        Ok(())
    }
    pub fn ticks(&self) -> u32 {
        self.ticks
    }
    pub fn recording_issue(&self) -> Option<UnavailableTerrain> {
        guard(&self.capture).unavailable.clone()
    }
    /// Queue a full replacement for the next accepted tick. Latest request wins; setting the
    /// accepted value cancels a pending change. Pauses, terrain waits and errors consume nothing.
    pub fn queue_faults(&mut self, faults: vfs_core::systems::SystemsFaults) -> Result<(), SimError> {
        self.checked_fault_inputs()?;
        crate::systems::checked_pair(&self.state, &self.controls, &self.aircraft)?;
        let d = self.aircraft.systems.as_ref().ok_or(SimError::InvalidInput("faults require systems"))?;
        crate::systems::checked_faults(faults, d)?;
        self.pending_faults = (Some(faults) != self.accepted_faults).then_some(faults);
        Ok(())
    }
    fn checked_fault_inputs(&self) -> Result<(), SimError> {
        if self.state.systems.as_ref().map(|s| s.faults) != self.accepted_faults {
            return Err(SimError::InvalidInput("fault changes must use queue_faults or reset"));
        }
        Ok(())
    }
    pub fn snapshot(&self) -> Result<SimulationSnapshot, SimError> {
        self.snapshot_with_cost(0.0)
    }
    pub fn snapshot_with_cost(&self, step_cost: f64) -> Result<SimulationSnapshot, SimError> {
        if !Arc::ptr_eq(&self.recording_surface, &self.environment.terrain) {
            return Err(SimError::InvalidInput(
                "publish terrain through the existing sampler; replacing it requires a new engine",
            ));
        }
        if !step_cost.is_finite() || step_cost < 0.0 {
            return Err(SimError::InvalidInput("step cost"));
        }
        let controls = self.last_actual.unwrap_or(self.controls);
        Ok(SimulationSnapshot {
            state: self.state.clone(),
            sensors: read_sensors(&self.state, &controls, &self.environment, &self.aircraft)?,
            controls,
            autopilot: self.ap,
            paused: self.paused,
            sequence: self.sequence,
            step_cost,
            context: None,
            flight_model: None,
            systems: crate::systems::frame_with_autopilot(
                &self.state,
                &controls,
                &self.environment,
                &self.aircraft,
                self.ap.enabled,
            )?,
        })
    }
    fn contact_possible(&self) -> bool {
        #[cfg(feature = "golden-compat")]
        if self.golden_compat_all_altitude_pause {
            return true;
        }
        if self.state.contact_mode {
            return true;
        }
        let geo = from_ecef(self.state.position);
        let sample = self.terrain.sample(geo.lat, geo.lon);
        // A display fallback gives no bound on unloaded terrain, even at high altitude.
        if sample.quality == TerrainQuality::Stale {
            return true;
        }
        let down = ned_basis(geo.lat, geo.lon)[2];
        // Contact band plus a two-second descent/terrain-rise lookahead.
        // Tile prefetch operates outside this pure lookup path.
        let margin = 100.0 + 2.0 * max(0.0, dot(self.state.velocity, down)) + norm(self.state.velocity);
        geo.altitude - sample.height_ellipsoid <= margin
    }
    pub fn step(&mut self) -> Result<SimulationSnapshot, SimError> {
        self.step_with_dt(PHYSICS_DT)
    }
    pub fn step_with_dt(&mut self, dt: f64) -> Result<SimulationSnapshot, SimError> {
        if !Arc::ptr_eq(&self.recording_surface, &self.environment.terrain) {
            return Err(SimError::InvalidInput("terrain sampler replaced during capture"));
        }
        if dt.to_bits() != PHYSICS_DT.to_bits() {
            return Err(SimError::InvalidTimestep);
        }
        if !self.paused && !self.state.crashed {
            let geo = from_ecef(self.state.position);
            if !self.terrain.ready(geo.lat, geo.lon) && self.contact_possible() {
                let sample = self.environment.terrain.sample(geo.lat, geo.lon);
                self.paused = true;
                self.pause_reason = Some(PauseReason::TerrainUnavailable { tile_key: sample.tile_key });
                return self.snapshot();
            }
            self.checked_fault_inputs()?;
            let controls = checked_controls(&self.controls)?;
            checked_state(&self.state, &self.aircraft)?;
            crate::systems::checked_pair(&self.state, &controls, &self.aircraft)?;
            checked_weather(&self.environment.weather)?;
            let mut candidate;
            let base = if let Some(faults) = self.pending_faults {
                candidate = self.state.clone();
                candidate.systems.as_mut().ok_or(SimError::InvalidInput("faults require systems"))?.faults =
                    faults;
                crate::systems::checked_pair(&candidate, &controls, &self.aircraft)?;
                &candidate
            } else {
                &self.state
            };
            let mut command = checked_autopilot(&self.ap)?;
            if command.enabled
                && !crate::systems::autopilot_powered(base, &controls, &self.aircraft, dt, command.enabled)
            {
                command.enabled = false;
            }
            let mut before = read_sensors(base, &controls, &self.environment, &self.aircraft)?;
            if command.enabled {
                crate::systems::guidance(base, &controls, &self.environment, &self.aircraft, &mut before);
            }
            let mut controller = self.autopilot.clone();
            let actual = controller.update(&mut command, &controls, &before, dt)?;
            let state = crate::dynamics::advance_with_autopilot(
                base,
                &actual,
                &self.environment,
                &self.aircraft,
                dt,
                command.enabled,
            )?;
            let event = InputEvent {
                tick: self.ticks,
                controls,
                weather: self.environment.weather,
                autopilot: command,
                systems_faults: self.pending_faults,
            };
            if self.ticks <= MAX_TICKS
                && (event.systems_faults.is_some()
                    || self.events.last().is_none_or(|last| {
                        last.controls != event.controls
                            || last.weather != event.weather
                            || last.autopilot != event.autopilot
                    }))
            {
                self.events.push(event);
            }
            // A breaker may trip during the accepted tick. Record the command used for that
            // tick, then disconnect at its boundary; replay performs the identical transition.
            if command.enabled
                && (!crate::systems::autopilot_powered(&state, &actual, &self.aircraft, dt, true)
                    || !crate::systems::guidance_valid(&state, &actual, &self.aircraft))
            {
                command.enabled = false;
                controller.reset();
            }
            self.controls = controls;
            self.ap = command;
            self.autopilot = controller;
            self.accepted_faults = state.systems.as_ref().map(|s| s.faults);
            self.pending_faults = None;
            self.state = state;
            self.last_actual = Some(actual);
            self.sequence = self.sequence.saturating_add(1);
            self.ticks = self.ticks.saturating_add(1);
            guard(&self.capture).tick = self.ticks;
            self.pause_reason = None;
            if self.state.crashed {
                self.paused = true;
                self.ap.enabled = false;
                self.pause_reason = Some(PauseReason::Crashed);
            }
        }
        self.snapshot()
    }
    /// Replace a complete immutable surface between ticks. Existing snapshots stay pinned.
    /// A change to already-used content invalidates capture instead of silently changing replay.
    pub fn publish_terrain_snapshot(&mut self, terrain: Arc<dyn TerrainSampler>) {
        self.terrain = terrain.clone();
        let surface: Arc<dyn TerrainSampler> =
            Arc::new(RecordingTerrain { source: terrain, log: self.capture.clone() });
        self.environment.terrain = surface.clone();
        self.recording_surface = surface;
    }
    pub fn recording(&self) -> Result<Recording, SimError> {
        if self.initial_utc.to_bits() != self.environment.utc.to_bits()
            || self.initial_seed != self.environment.turbulence_seed
            || self.initial_aircraft_digest != crate::recording::definition_hash(&self.aircraft)?
        {
            return Err(SimError::InvalidRecording(
                "UTC, seed or aircraft changed during capture; start a new recording",
            ));
        }
        self.checked_fault_inputs()?;
        // Include the final diagnostic lookups in the captured surface set.
        self.snapshot()?;
        let log = guard(&self.capture);
        if let Some(issue) = &log.unavailable {
            return Err(SimError::RecordingTerrainUnavailable {
                tick: issue.tick,
                tile_key: issue.tile_key.clone(),
            });
        }
        if let Some(issue) = &log.unidentified {
            return Err(SimError::RecordingTerrainUnidentified {
                tick: issue.tick,
                tile_key: issue.tile_key.clone(),
            });
        }
        if let Some(issue) = &log.changed {
            return Err(SimError::RecordingTerrainChanged {
                tick: issue.tick,
                tile_key: issue.tile_key.clone(),
            });
        }
        let mut events = self.events.clone();
        if events.is_empty() {
            events.push(InputEvent {
                tick: 0,
                controls: self.controls,
                weather: self.initial_weather,
                autopilot: self.initial_ap,
                systems_faults: None,
            });
        }
        Recording::new(
            &self.aircraft,
            self.environment.utc,
            self.environment.turbulence_seed,
            self.ticks,
            RecordingBody {
                initial: self.initial.clone(),
                initial_controls: self.initial_controls,
                initial_weather: self.initial_weather,
                initial_autopilot: self.initial_ap,
                terrain: log.references.values().cloned().collect(),
                materials: log.materials.values().cloned().collect(),
                events,
            },
        )
    }
    pub fn begin_replay(&mut self, recording: Recording) -> Result<ReplaySession, SimError> {
        recording.validate(&self.aircraft)?;
        // Validation is complete before any running state is replaced.
        let utc = from_bits(&recording.header.utc_bits)?;
        self.reset(recording.body.initial.clone(), recording.body.initial_controls)?;
        self.environment.utc = utc;
        self.environment.turbulence_seed = recording.header.seed;
        self.initial_utc = utc;
        self.initial_seed = recording.header.seed;
        self.environment.weather = recording.body.initial_weather;
        self.ap = recording.body.initial_autopilot;
        self.initial_ap = self.ap;
        self.initial_weather = self.environment.weather;
        self.paused = true;
        Ok(ReplaySession { recording, tick: 0, event_index: 0 })
    }
}
#[derive(Debug)]
pub struct ReplaySession {
    recording: Recording,
    tick: u32,
    event_index: usize,
}
#[derive(Debug)]
pub enum ReplayProgress {
    Advanced { tick: u32, snapshot: SimulationSnapshot },
    WaitingForTerrain { tick: u32, missing: Vec<TerrainReference> },
    Complete(SimulationSnapshot),
}
impl ReplaySession {
    pub fn tick(&self) -> u32 {
        self.tick
    }
    pub fn advance(
        &mut self,
        engine: &mut SimulationEngine,
        budget: u32,
    ) -> Result<ReplayProgress, SimError> {
        for _ in 0..budget.min(MAX_TICKS) {
            if self.tick >= self.recording.header.ticks {
                engine.paused = true;
                return Ok(ReplayProgress::Complete(engine.snapshot()?));
            }
            let missing: Vec<_> = self
                .recording
                .body
                .terrain
                .iter()
                .filter(|r| !r.matches(engine.terrain.as_ref()))
                .cloned()
                .collect();
            if !missing.is_empty() {
                engine.paused = true;
                return Ok(ReplayProgress::WaitingForTerrain { tick: self.tick, missing });
            }
            while self.event_index + 1 < self.recording.body.events.len()
                && self.recording.body.events[self.event_index + 1].tick <= self.tick
            {
                self.event_index += 1;
            }
            let event = &self.recording.body.events[self.event_index];
            if event.tick == self.tick
                && let Some(faults) = event.systems_faults
            {
                engine.queue_faults(faults)?;
            }
            engine.set_controls(event.controls)?;
            engine.environment.weather = event.weather;
            engine.ap = event.autopilot;
            engine.paused = false;
            let snapshot = engine.step()?;
            if engine.ticks != self.tick + 1 {
                return Err(SimError::InvalidRecording("replay did not advance the expected tick"));
            }
            self.tick += 1;
            if snapshot.paused && self.tick < self.recording.header.ticks {
                return Err(SimError::InvalidRecording(
                    "replay reached a contact limit before the recorded end",
                ));
            }
        }
        if self.tick >= self.recording.header.ticks {
            engine.paused = true;
            Ok(ReplayProgress::Complete(engine.snapshot()?))
        } else {
            Ok(ReplayProgress::Advanced { tick: self.tick, snapshot: engine.snapshot()? })
        }
    }
}
