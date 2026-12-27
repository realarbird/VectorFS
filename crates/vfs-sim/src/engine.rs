//! Fixed 120 Hz lifecycle and resumable, resident-terrain replay.
use crate::{
    autopilot::{Autopilot, Law},
    dynamics::PHYSICS_DT,
    error::{AeroSolveFailure, AeroSystem, GroundSolveFailure, SimError},
    ground::live::Reading,
    recording::{
        EdgeReference, InputEvent, MAX_REFERENCES, MAX_TICKS, MaterialReference, Recording, RecordingBody,
        TerrainReference, from_bits,
    },
    sensors::read_sensors,
    trim::{InitialCondition, trim_installed},
    types::*,
    validation::*,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard},
};
use vfs_core::{
    flight_model::{ContactMaterialEdge, ContactMaterialSample, FlightModelFrame, GroundHandlingDefinition},
    geodesy::{Geodetic, from_ecef, ned_basis},
    math::{Vec3, dot, max, norm},
};

#[derive(Debug, Clone, PartialEq)]
pub enum PauseReason {
    TerrainUnavailable {
        tile_key: String,
    },
    Crashed,
    /// M7's contact solve failed in this tick's substep; the tick committed nothing, and
    /// resuming retries it from the same state (m7-adapter-step2.md, question 4).
    GroundSolveFailed {
        tick: u32,
        substep: usize,
        reason: GroundSolveFailure,
    },
    /// The strips' solve failed closed in this tick's substep, 0 out of contact mode; the tick
    /// committed nothing, and resuming retries it (docs/design/m7-strip-step5.md, item 6).
    AeroSolveFailed {
        tick: u32,
        substep: usize,
        system: AeroSystem,
        reason: AeroSolveFailure,
    },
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
    materials: BTreeMap<(String, String, u8, bool), MaterialReference>,
    edges: BTreeMap<(String, String, u8), EdgeReference>,
    unavailable: Option<UnavailableTerrain>,
    unidentified: Option<UnavailableTerrain>,
    /// The first terrain reference without a complete identity: terrain references are never
    /// dropped, so a dropped tick's unidentified contact answer leaves this in `unidentified`.
    unidentified_terrain: Option<UnavailableTerrain>,
    changed: Option<UnavailableTerrain>,
    /// While a recording replays: the contact answers it lists, and the first answer during
    /// a tick that it doesn't.
    expected: Option<Expected>,
    diverged: Option<SimError>,
    /// What the step in progress, or the last one, added: dropped if that step fails before it
    /// commits its tick or a replay rolls it back, so the lists hold only the accepted ticks'
    /// answers.
    added: Vec<Added>,
}
/// One addition to the capture's contact lists by a tick.
#[derive(Debug)]
enum Added {
    Material((String, String, u8, bool)),
    Edge((String, String, u8)),
    Unidentified,
}
impl CaptureLog {
    /// A new step begins: what the last one added stays.
    fn begin_tick(&mut self) {
        self.added.clear();
    }
    /// The step in progress, or the last one, is undone: its additions go.
    fn drop_tick(&mut self) {
        for added in std::mem::take(&mut self.added) {
            match added {
                Added::Material(key) => {
                    self.materials.remove(&key);
                }
                Added::Edge(key) => {
                    self.edges.remove(&key);
                }
                Added::Unidentified => self.unidentified = self.unidentified_terrain.clone(),
            }
        }
    }
}
/// The distinct contact answers a replaying recording lists.
#[derive(Debug, Default)]
struct Expected {
    materials: BTreeSet<(String, String, u8, bool)>,
    edges: BTreeSet<(String, String, u8)>,
}
impl Expected {
    fn new(body: &RecordingBody) -> Self {
        Self {
            materials: body.materials.iter().map(MaterialReference::identity).collect(),
            edges: body.edges.iter().map(EdgeReference::identity).collect(),
        }
    }
    /// Why a material answer the recording doesn't list differs: a listed identity in its tile
    /// with another material (or inferred where it wasn't), or an answer it doesn't list at
    /// all. The list holds answers, not places, so nothing finer can be told here; the probes
    /// checked when the replay starts name the identity and a missing answer.
    fn material_cause(&self, (tile, identity, _, _): &(String, String, u8, bool)) -> &'static str {
        if self.materials.iter().any(|m| &m.0 == tile && &m.1 == identity) {
            "material"
        } else {
            "material unrecorded"
        }
    }
    fn edge_cause(&self, (tile, identity, _): &(String, String, u8)) -> &'static str {
        if self.edges.iter().any(|e| &e.0 == tile && &e.1 == identity) {
            "edge material"
        } else {
            "edge unrecorded"
        }
    }
}
fn identified(identity: &str) -> bool {
    identity.len() == 64 && identity.bytes().all(|v| v.is_ascii_hexdigit())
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
    /// Forwarded, and logged for the recording: a material without a complete identity,
    /// explicit or inferred, can't promise exact replay. The log keeps one past the cap so an
    /// overflow shows. While a recording replays, an answer it doesn't list is noted.
    fn contact_material(&self, lat: f64, lon: f64) -> Option<ContactMaterialSample> {
        let answer = self.source.contact_material(lat, lon);
        if let Some(sample) = &answer {
            let tile_key = self.source.sample(lat, lon).tile_key;
            let mut log = guard(&self.log);
            if log.tick <= MAX_TICKS {
                if !identified(&sample.content_identity) && log.unidentified.is_none() {
                    log.unidentified =
                        Some(UnavailableTerrain { tick: log.tick, tile_key: tile_key.clone() });
                    log.added.push(Added::Unidentified);
                }
                let reference =
                    MaterialReference { tile_key, sample: sample.clone(), latitude: lat, longitude: lon };
                let identity = reference.identity();
                if let Some(expected) = &log.expected
                    && log.diverged.is_none()
                    && !expected.materials.contains(&identity)
                {
                    let cause = expected.material_cause(&identity);
                    let (tick, tile_key) = (log.tick, reference.tile_key.clone());
                    log.diverged = Some(SimError::ReplayContactChanged { tick, tile_key, cause });
                }
                if log.materials.len() <= MAX_REFERENCES && !log.materials.contains_key(&identity) {
                    log.added.push(Added::Material(identity.clone()));
                    log.materials.insert(identity, reference);
                }
            }
        }
        answer
    }
    /// Forwarded and logged as materials are.
    fn contact_material_edge(&self, lat: f64, lon: f64) -> Option<ContactMaterialEdge> {
        let answer = self.source.contact_material_edge(lat, lon);
        if let Some(edge) = &answer {
            let tile_key = self.source.sample(lat, lon).tile_key;
            let mut log = guard(&self.log);
            if log.tick <= MAX_TICKS {
                if !identified(&edge.content_identity) && log.unidentified.is_none() {
                    log.unidentified =
                        Some(UnavailableTerrain { tick: log.tick, tile_key: tile_key.clone() });
                    log.added.push(Added::Unidentified);
                }
                let reference = EdgeReference {
                    tile_key,
                    content_identity: edge.content_identity.clone(),
                    beyond: edge.beyond,
                    latitude: lat,
                    longitude: lon,
                };
                let identity = reference.identity();
                if let Some(expected) = &log.expected
                    && log.diverged.is_none()
                    && !expected.edges.contains(&identity)
                {
                    let cause = expected.edge_cause(&identity);
                    let (tick, tile_key) = (log.tick, reference.tile_key.clone());
                    log.diverged = Some(SimError::ReplayContactChanged { tick, tile_key, cause });
                }
                if log.edges.len() <= MAX_REFERENCES && !log.edges.contains_key(&identity) {
                    log.added.push(Added::Edge(identity.clone()));
                    log.edges.insert(identity, reference);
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
            if content_identity.is_none() {
                let issue = UnavailableTerrain { tick: log.tick, tile_key: sample.tile_key.clone() };
                if log.unidentified_terrain.is_none() {
                    log.unidentified_terrain = Some(issue.clone());
                }
                if log.unidentified.is_none() {
                    log.unidentified = Some(issue);
                }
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
    /// The autopilot's law that a flight here starts on. A replay flies its recording's.
    autopilot_law: Law,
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
    /// M7's last accepted contact tick's mean force without gravity on the airframe, ECEF, N,
    /// for the sensors; None after a reset, out of contact mode and before the first tick
    /// (m7-adapter-step3.md, item 3).
    ground_force: Option<Vec3>,
    wind_frame: Option<vfs_core::flight_model::WindDisturbanceFrame>,
    /// Cached `(wing_span_m.to_bits(), (pi / (4 * wing_span_m))^(1/6))` computed once at
    /// installation (`docs/design/m7-wind-admission.md`, section 2.4).
    wind_span_factor: Option<(u64, f64)>,
    terrain: Arc<dyn TerrainSampler>,
    capture: Arc<Mutex<CaptureLog>>,
    #[cfg(feature = "golden-compat")]
    golden_compat_all_altitude_pause: bool,
}
fn cached_wind_span(aircraft: &AircraftDefinition) -> Option<(u64, f64)> {
    let span = aircraft.flight_model.as_ref()?.wind.as_ref()?.dryden.wing_span_m;
    Some((span.to_bits(), crate::wind::dryden::compute_span_factor(span)))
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
                let trimmed = trim_installed(&aircraft, &environment, initial)?;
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
        let wind_span_factor = cached_wind_span(&aircraft);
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
            autopilot_law: Law::default(),
            pause_reason: None,
            events: Vec::new(),
            ticks: 0,
            last_actual: None,
            ground_force: None,
            wind_frame: None,
            wind_span_factor,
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
        self.ground_force = None;
        self.wind_frame = None;
        self.wind_span_factor = cached_wind_span(&self.aircraft);
        self.ap = autopilot_off();
        self.autopilot.reset();
        self.autopilot.set_law(self.autopilot_law);
        self.sequence = 0;
        self.ticks = 0;
        self.events.clear();
        self.pause_reason = None;
        *guard(&self.capture) = CaptureLog::default();
        Ok(())
    }
    /// Starts this flight, and those after a [`reset`](Self::reset), on the autopilot's `law`. The
    /// recording has one law for all of its ticks, so it's refused once there are any.
    pub fn set_autopilot_law(&mut self, law: Law) -> Result<(), SimError> {
        if self.ticks > 0 {
            return Err(SimError::InvalidInput("the autopilot's law changed in flight"));
        }
        self.autopilot_law = law;
        self.autopilot.set_law(law);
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
        let ground = crate::ground::live::installed(&self.aircraft, &self.state);
        let wind_installed = crate::wind::field::installed(&self.aircraft, &self.state).is_some();
        // A paused snapshot is read-only: sample through the unwrapped `self.terrain` so pausing on
        // missing/streaming tiles never taints `CaptureLog` (`unavailable` / `unidentified_terrain`).
        let paused_env;
        let env = if self.paused {
            paused_env = EnvironmentSnapshot { terrain: self.terrain.clone(), ..self.environment.clone() };
            &paused_env
        } else {
            &self.environment
        };
        // The installation's own ID, which its admission has checked against its groups.
        let model_id =
            || self.aircraft.flight_model.as_ref().map_or_else(String::new, |m| m.model_id.clone());
        let flight_model = match (ground, wind_installed) {
            (Some(profile), false) => Some(FlightModelFrame {
                model_id: model_id(),
                ground: Some(crate::ground::live::frame(
                    &self.state,
                    &controls,
                    env,
                    &self.aircraft,
                    profile,
                )?),
                wind: None,
            }),
            (Some(profile), true) => Some(FlightModelFrame {
                model_id: model_id(),
                ground: Some(crate::ground::live::frame(
                    &self.state,
                    &controls,
                    env,
                    &self.aircraft,
                    profile,
                )?),
                wind: self.wind_frame,
            }),
            #[cfg(test)]
            (None, true) => Some(FlightModelFrame {
                model_id: crate::wind::field::WIND_MODEL_ID.into(),
                ground: None,
                wind: self.wind_frame,
            }),
            _ => None,
        };
        let sensors = self.sensors_in(&self.state, &controls, env, ground, None, Reading::ForASnapshot)?;
        // With the strips the stall horn is theirs, from the frame that has just read them. The
        // state's memory and the aircraft's group come together (`checked_memory`).
        let strips = ground.and(self.aircraft.flight_model.as_ref()).and_then(|m| m.strips.as_ref());
        let strips = strips.map(|d| (sensors.stall, d.propeller));
        Ok(SimulationSnapshot {
            state: self.state.clone(),
            sensors,
            controls,
            autopilot: self.ap,
            paused: self.paused,
            sequence: self.sequence,
            step_cost,
            context: None,
            flight_model,
            systems: crate::systems::frame_with_autopilot_legacy_view(
                &self.state,
                &controls,
                env,
                &self.aircraft,
                self.ap.enabled,
                strips,
            )?,
        })
    }
    fn span_factor_for(&self, wind_def: &vfs_core::flight_model::WindDisturbanceDefinition) -> Option<f64> {
        let bits = wind_def.dryden.wing_span_m.to_bits();
        match self.wind_span_factor {
            Some((cached_bits, factor)) if cached_bits == bits => Some(factor),
            _ => Some(crate::wind::dryden::cached_span_factor(wind_def.dryden.wing_span_m)),
        }
    }
    /// The sensors at `s` with `controls`, which a tick from it starts on: the legacy frame, or
    /// with M7's installation, its frame on the legacy views with the slip and load factor from
    /// the held contact force.
    fn sensors_at(
        &self,
        s: &SimulationState,
        controls: &Controls,
        ground: Option<&GroundHandlingDefinition>,
        precomputed: Option<(Geodetic, [Vec3; 3])>,
    ) -> Result<SensorFrame, SimError> {
        self.sensors_in(s, controls, &self.environment, ground, precomputed, Reading::ForTheTick)
    }
    fn sensors_in(
        &self,
        s: &SimulationState,
        controls: &Controls,
        env: &EnvironmentSnapshot,
        ground: Option<&GroundHandlingDefinition>,
        precomputed: Option<(Geodetic, [Vec3; 3])>,
        reading: Reading,
    ) -> Result<SensorFrame, SimError> {
        if let Some(wind_def) = crate::wind::field::installed(&self.aircraft, s) {
            let field = crate::wind::field::TickAirField::prepare_for_sensors(
                wind_def,
                s,
                env,
                self.terrain.as_ref(),
                &self.aircraft,
                precomputed,
                self.span_factor_for(wind_def),
            )?;
            return crate::wind::field::with_active_field(&field, || match ground {
                Some(profile) => crate::ground::live::read_sensors(
                    s,
                    controls,
                    env,
                    &self.aircraft,
                    profile,
                    self.ground_force,
                    reading,
                ),
                None => crate::sensors::read_sensors_with_force_legacy_view(
                    s,
                    controls,
                    env,
                    &self.aircraft,
                    None,
                ),
            });
        }
        match ground {
            Some(profile) => crate::ground::live::read_sensors(
                s,
                controls,
                env,
                &self.aircraft,
                profile,
                self.ground_force,
                reading,
            ),
            None => read_sensors(s, controls, env, &self.aircraft),
        }
    }
    /// The pause for a solve that failed closed in the tick being tried; None for any other error,
    /// which the step returns.
    fn failed_solve(&self, error: &SimError) -> Option<PauseReason> {
        let tick = self.ticks;
        match *error {
            SimError::GroundSolve { substep, reason } => {
                Some(PauseReason::GroundSolveFailed { tick, substep, reason })
            }
            SimError::AeroSolve { substep, system, reason } => {
                Some(PauseReason::AeroSolveFailed { tick, substep, system, reason })
            }
            _ => None,
        }
    }
    /// A tick whose solve failed commits nothing: no input, tick, state or contact answer. The
    /// engine pauses with the failure, and resuming retries the tick.
    fn pause_on(&mut self, reason: PauseReason) -> Result<SimulationSnapshot, SimError> {
        self.paused = true;
        self.pause_reason = Some(reason);
        self.snapshot()
    }
    fn contact_possible_at(&self, geo: Geodetic, ned: [Vec3; 3]) -> bool {
        #[cfg(feature = "golden-compat")]
        if self.golden_compat_all_altitude_pause {
            return true;
        }
        if self.state.contact_mode {
            return true;
        }
        let sample = self.terrain.sample(geo.lat, geo.lon);
        // A display fallback gives no bound on unloaded terrain, even at high altitude.
        if sample.quality == TerrainQuality::Stale {
            return true;
        }
        let down = ned[2];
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
        // The step's contact answers are provisional until it commits its tick: a failure before
        // then drops them, and so does a replay's rollback of the step (`restore`).
        guard(&self.capture).begin_tick();
        if !self.paused && !self.state.crashed {
            let geo = from_ecef(self.state.position);
            let ned = ned_basis(geo.lat, geo.lon);
            if !self.terrain.ready(geo.lat, geo.lon) && self.contact_possible_at(geo, ned) {
                let sample = self.environment.terrain.sample(geo.lat, geo.lon);
                self.paused = true;
                self.pause_reason = Some(PauseReason::TerrainUnavailable { tile_key: sample.tile_key });
                return self.snapshot();
            }
            if let Some(ridge_def) =
                crate::wind::field::installed(&self.aircraft, &self.state).and_then(|w| w.ridge.as_ref())
                && let Some((lat, lon)) = crate::wind::ridge::missing_stencil_tile(
                    ridge_def,
                    geo,
                    ned,
                    self.environment.weather.wind_speed,
                    self.environment.weather.wind_direction,
                    self.terrain.as_ref(),
                )
            {
                let tile_key = self.terrain.sample(lat, lon).tile_key;
                self.paused = true;
                self.pause_reason = Some(PauseReason::TerrainUnavailable { tile_key });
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
            let ground = crate::ground::live::installed(&self.aircraft, base);
            let mut command = checked_autopilot(&self.ap)?;
            if command.enabled
                && !crate::systems::autopilot_powered(base, &controls, &self.aircraft, dt, command.enabled)
            {
                command.enabled = false;
            }
            let mut before = match self
                .sensors_at(base, &controls, ground, Some((geo, ned)))
                .inspect_err(|_| guard(&self.capture).drop_tick())
            {
                Ok(before) => before,
                Err(error) => match self.failed_solve(&error) {
                    Some(reason) if ground.is_some() => return self.pause_on(reason),
                    _ => return Err(error),
                },
            };
            if command.enabled {
                crate::systems::guidance(base, &controls, &self.environment, &self.aircraft, &mut before);
            }
            let mut controller = self.autopilot.clone();
            let actual = controller
                .update_on(&self.aircraft, &mut command, &controls, &before, dt)
                .inspect_err(|_| guard(&self.capture).drop_tick())?;
            let wind = crate::wind::field::installed(&self.aircraft, base);
            let (advanced, next_wind_frame) = if let Some(wind_def) = wind {
                match crate::wind::field::advance_sensed_with_wind(
                    base,
                    &actual,
                    &self.environment,
                    self.terrain.as_ref(),
                    &self.aircraft,
                    ground,
                    wind_def,
                    dt,
                    command.enabled,
                    Some((geo, ned)),
                    self.span_factor_for(wind_def),
                ) {
                    Ok(crate::wind::field::WindStep::Advanced { state, ground_force, wind_frame }) => {
                        (Ok((state, ground_force)), Some(wind_frame))
                    }
                    Ok(crate::wind::field::WindStep::TerrainUnavailable { lat, lon }) => {
                        guard(&self.capture).drop_tick();
                        let tile_key = self.terrain.sample(lat, lon).tile_key;
                        self.paused = true;
                        self.pause_reason = Some(PauseReason::TerrainUnavailable { tile_key });
                        return self.snapshot();
                    }
                    Err(e) => (Err(e), None),
                }
            } else {
                let res = match ground {
                    Some(profile) => crate::ground::live::advance_sensed_at_geo(
                        base,
                        &actual,
                        &self.environment,
                        &self.aircraft,
                        profile,
                        dt,
                        command.enabled,
                        Some(geo),
                    ),
                    None => crate::dynamics::advance_with_autopilot(
                        base,
                        &actual,
                        &self.environment,
                        &self.aircraft,
                        dt,
                        command.enabled,
                    )
                    .map(|state| (state, None)),
                };
                (res, None)
            };
            if advanced.is_err() {
                guard(&self.capture).drop_tick();
            }
            let (state, ground_force) = match advanced {
                Ok(advanced) => advanced,
                Err(error) => match self.failed_solve(&error) {
                    Some(reason) if ground.is_some() => return self.pause_on(reason),
                    _ => return Err(error),
                },
            };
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
            self.ground_force = ground_force;
            self.wind_frame = next_wind_frame;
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
        if log.materials.len() > MAX_REFERENCES {
            return Err(SimError::RecordingContactOverflow { list: "material" });
        }
        if log.edges.len() > MAX_REFERENCES {
            return Err(SimError::RecordingContactOverflow { list: "edge" });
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
        Recording::flown_on(
            self.autopilot.law(),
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
                edges: log.edges.values().cloned().collect(),
                events,
            },
        )
    }
    pub fn begin_replay(&mut self, recording: Recording) -> Result<ReplaySession, SimError> {
        recording.validate(&self.aircraft)?;
        let law = recording.header.law()?;
        // Where the terrain is already the recording's, the world's contact answers at the
        // recorded probes must be too; otherwise they're checked once it is.
        let probed = recording.body.terrain.iter().all(|r| r.matches(self.terrain.as_ref()));
        if probed {
            checked_answers(&recording.body, self.terrain.as_ref(), 0)?;
        }
        // Validation is complete before any running state is replaced.
        let utc = from_bits(&recording.header.utc_bits)?;
        self.reset(recording.body.initial.clone(), recording.body.initial_controls)?;
        self.autopilot.set_law(law);
        self.environment.utc = utc;
        self.environment.turbulence_seed = recording.header.seed;
        self.initial_utc = utc;
        self.initial_seed = recording.header.seed;
        self.environment.weather = recording.body.initial_weather;
        self.ap = recording.body.initial_autopilot;
        self.initial_ap = self.ap;
        self.initial_weather = self.environment.weather;
        self.paused = true;
        guard(&self.capture).expected = Some(Expected::new(&recording.body));
        Ok(ReplaySession { recording, tick: 0, event_index: 0, probed })
    }
    /// Test-only: all that a failed tick must leave as it was (m7-strip-step5.md, gate S6), but the
    /// pause itself, as text: `{:?}` prints an f64 so that it reads back to the bit.
    #[cfg(test)]
    pub(crate) fn held(&self) -> String {
        let log = guard(&self.capture);
        format!(
            "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
            (&self.state, &self.controls, &self.ap, &self.autopilot, &self.environment.weather),
            (self.ticks, self.sequence, &self.events),
            (&self.accepted_faults, &self.pending_faults),
            (&self.last_actual, &self.ground_force, &self.wind_frame),
            (log.tick, &log.references),
            log.materials,
            log.edges,
            log.unavailable,
            log.unidentified,
            log.changed,
        )
    }
    /// What a replayed tick may change, for putting it back.
    fn accepted(&self) -> Accepted {
        Accepted {
            state: self.state.clone(),
            controls: self.controls,
            ap: self.ap,
            paused: self.paused,
            sequence: self.sequence,
            weather: self.environment.weather,
            autopilot: self.autopilot.clone(),
            pause_reason: self.pause_reason.clone(),
            accepted_faults: self.accepted_faults,
            pending_faults: self.pending_faults,
            ticks: self.ticks,
            last_actual: self.last_actual,
            ground_force: self.ground_force,
            wind_frame: self.wind_frame,
            events: self.events.len(),
        }
    }
    fn restore(&mut self, accepted: Accepted) {
        self.state = accepted.state;
        self.controls = accepted.controls;
        self.ap = accepted.ap;
        self.paused = accepted.paused;
        self.sequence = accepted.sequence;
        self.environment.weather = accepted.weather;
        self.autopilot = accepted.autopilot;
        self.pause_reason = accepted.pause_reason;
        self.accepted_faults = accepted.accepted_faults;
        self.pending_faults = accepted.pending_faults;
        self.ticks = accepted.ticks;
        self.last_actual = accepted.last_actual;
        self.ground_force = accepted.ground_force;
        self.wind_frame = accepted.wind_frame;
        self.events.truncate(accepted.events);
        let mut log = guard(&self.capture);
        log.drop_tick();
        log.tick = accepted.ticks;
    }
}
/// The engine's accepted state before a replayed tick, which the replay session holds for one
/// tick (m7-adapter-step3.md, item 8).
struct Accepted {
    state: SimulationState,
    controls: Controls,
    ap: AutopilotCommand,
    paused: bool,
    sequence: u64,
    weather: Weather,
    autopilot: Autopilot,
    pause_reason: Option<PauseReason>,
    accepted_faults: Option<vfs_core::systems::SystemsFaults>,
    pending_faults: Option<vfs_core::systems::SystemsFaults>,
    ticks: u32,
    last_actual: Option<Controls>,
    ground_force: Option<Vec3>,
    wind_frame: Option<vfs_core::flight_model::WindDisturbanceFrame>,
    events: usize,
}
/// The world's contact answers at a recording's probes, against the recording's: refused with
/// the cause at the first that differs.
fn checked_answers(body: &RecordingBody, terrain: &dyn TerrainSampler, tick: u32) -> Result<(), SimError> {
    for r in &body.materials {
        let changed =
            |cause| Err(SimError::ReplayContactChanged { tick, tile_key: r.tile_key.clone(), cause });
        match terrain.contact_material(r.latitude, r.longitude) {
            None => return changed("material missing"),
            Some(s) if s.material != r.sample.material || s.inferred != r.sample.inferred => {
                return changed("material");
            }
            Some(s) if s.content_identity != r.sample.content_identity => {
                return changed("material identity");
            }
            Some(_) => {}
        }
    }
    for r in &body.edges {
        let changed =
            |cause| Err(SimError::ReplayContactChanged { tick, tile_key: r.tile_key.clone(), cause });
        match terrain.contact_material_edge(r.latitude, r.longitude) {
            None => return changed("edge missing"),
            Some(e) if e.beyond != r.beyond => return changed("edge material"),
            Some(e) if e.content_identity != r.content_identity => return changed("edge identity"),
            Some(_) => {}
        }
    }
    Ok(())
}
#[derive(Debug)]
pub struct ReplaySession {
    recording: Recording,
    tick: u32,
    event_index: usize,
    /// Whether the world's contact answers at the recorded probes have been checked, which
    /// waits until the terrain is the recording's.
    probed: bool,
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
                // The terrain that comes back may answer the contact queries differently, so the
                // recorded probes are checked again once it is the recording's (step 3's review,
                // point 4).
                self.probed = false;
                return Ok(ReplayProgress::WaitingForTerrain { tick: self.tick, missing });
            }
            if !self.probed {
                checked_answers(&self.recording.body, engine.terrain.as_ref(), self.tick)?;
                self.probed = true;
            }
            // Held for one tick: a tick whose world answers a contact query the recording doesn't
            // list is put back, and the replay stops there.
            let accepted = engine.accepted();
            guard(&engine.capture).diverged = None;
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
            let stepped = engine.step();
            let diverged = guard(&engine.capture).diverged.take();
            if let Some(error) = diverged {
                engine.restore(accepted);
                engine.paused = true;
                return Err(error);
            }
            let snapshot = stepped?;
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
#[cfg(test)]
mod capture_tests {
    use super::*;
    use crate::terrain::AnalyticTerrain;
    use vfs_core::flight_model::GroundMaterial;

    /// A plane whose terrain has no replay identity east of its origin, and whose ground west
    /// of it answers an explicit material without one.
    #[derive(Debug)]
    struct Patchy(AnalyticTerrain);
    impl TerrainSampler for Patchy {
        fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
            self.0.sample(lat, lon)
        }
        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }
        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            true
        }
        fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
            (lon < 0.0).then(|| self.0.replay_identity(lat, lon)).flatten()
        }
        fn contact_material(&self, _lat: f64, lon: f64) -> Option<ContactMaterialSample> {
            (lon < 0.0).then(|| ContactMaterialSample {
                material: GroundMaterial::Grass,
                inferred: false,
                content_identity: String::new(),
            })
        }
    }

    /// A replayed tick that's put back leaves the autopilot on the line it was following.
    #[test]
    fn a_step_put_back_keeps_the_autopilot_s_guide() {
        let mut e = crate::guided::on_the_slope();
        assert!(e.ap.guide.is_some());
        let before = format!("{:?} {:?} {:?}", e.state, e.ap, e.autopilot);
        let accepted = e.accepted();
        e.ap = AutopilotCommand::default();
        e.step().unwrap();
        e.restore(accepted);
        assert_eq!(format!("{:?} {:?} {:?}", e.state, e.ap, e.autopilot), before);
    }

    /// Step 3's point 5: a dropped step takes its unidentified contact answer with it, but not
    /// the issue of a terrain reference it kept.
    #[test]
    fn a_dropped_step_keeps_its_terrain_references_issue() {
        let log = Arc::new(Mutex::new(CaptureLog::default()));
        let terrain = RecordingTerrain {
            source: Arc::new(Patchy(AnalyticTerrain::new(0.0, 0.0, 0.0))),
            log: log.clone(),
        };
        // The material alone: dropping the step clears its issue.
        guard(&log).begin_tick();
        drop(terrain.contact_material(0.0, -0.001));
        assert!(guard(&log).unidentified.is_some());
        guard(&log).drop_tick();
        assert!(guard(&log).materials.is_empty() && guard(&log).unidentified.is_none());
        // The material, then terrain without an identity, in one step: the terrain reference
        // stays, and so does its issue.
        guard(&log).begin_tick();
        drop(terrain.contact_material(0.0, -0.001));
        drop(terrain.sample(0.0, 0.001));
        guard(&log).drop_tick();
        let log = guard(&log);
        assert!(log.materials.is_empty(), "the dropped step's material stayed");
        assert!(!log.references.is_empty(), "the terrain reference went");
        assert!(log.unidentified.is_some(), "the kept terrain reference's issue went with the material's");
        assert_eq!(log.unidentified, log.unidentified_terrain);
    }
}
