//! M7 slice 3 step 6: Gate 9 (exact replay with moderate turbulence, ridge lift, and thermals)
//! and Gate 10 (release wind tick cost measurement), frozen in `docs/design/m7-wind-replay-cost.md`.
use super::{
    field::{GROUND_WIND_MODEL_ID, TickAirField, WIND_MODEL_ID, advance_with_wind},
    profile,
    thermals::solar_elevation_rad,
};
use crate::{
    aircraft::{trainer_m7_ground, trainer_m7_ground_wind, trainer_with_systems},
    dynamics::{PHYSICS_DT, advance_with_autopilot},
    engine::{PauseReason, ReplayProgress, SimulationEngine},
    error::SimError,
    ground::live,
    recording::Recording,
    systems::SystemsInitialCondition,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state_with_systems},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    hint::black_box,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::Instant,
};
use vfs_core::{
    fdlibm::oracle as fdlibm,
    flight_model::{
        ContactMaterialEdge, ContactMaterialSample, FLIGHT_MODEL_SCHEMA_VERSION, FlightModelDefinition,
        FlightModelState, GroundHandlingDefinition, GroundHandlingState, GroundMaterial, NoseSteeringState,
        WheelGroundState, WindDisturbanceState,
    },
    geodesy::{from_ecef, ned_basis, to_ecef},
    math::{DEG, Vec3, add, dot, scale, sub},
    types::{
        AircraftDefinition, Controls, EnvironmentSnapshot, SimulationSnapshot, SimulationState,
        TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface, Weather, standard_weather,
    },
};

const ORIGIN_LAT: f64 = 40.0 * DEG;
const ORIGIN_LON: f64 = -75.0 * DEG;
/// 2026-06-21T17:00:00Z (summer solstice local solar noon at 75 W; solar elevation > 70 deg).
const SUMMER_NOON_UTC_MS: f64 = 1_782_061_200_000.0;

const ASPHALT_ID: &str = "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1";
const DIRT_ID: &str = "d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1";
const EDGE_ID: &str = "e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1";

fn ground_profile() -> GroundHandlingDefinition {
    mod gp {
        include!("../../../../docs/design/m7-ground-profile-revised.rs");
    }
    gp::ground_profile()
}

fn ground_wind_aircraft() -> AircraftDefinition {
    let mut a = trainer_with_systems();
    a.flight_model = Some(FlightModelDefinition {
        schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
        model_id: GROUND_WIND_MODEL_ID.into(),
        revision: 1,
        ground: Some(ground_profile()),
        wind: Some(profile::wind_profile()),
        strips: None,
        provenance: profile::wind_provenance(),
    });
    a
}

fn initial_ground_memory(aircraft: &AircraftDefinition) -> GroundHandlingState {
    let gp = ground_profile();
    let steering = gp.steering.as_ref().unwrap();
    GroundHandlingState {
        wheels: aircraft
            .gear
            .iter()
            .map(|g| WheelGroundState { gear_id: g.id.clone(), tire_sticking: false, brake_holding: false })
            .collect(),
        steering: Some(NoseSteeringState {
            gear_id: steering.gear_id.clone(),
            linkage_angle_rad: 0.0,
            caster_angle_rad: 0.0,
            caster_rate_rad_s: 0.0,
        }),
        roughness_chart: None,
    }
}

/// Multi-tile east-west Gaussian ridge world (`ridge-tile-west`, `ridge-tile-center`,
/// `ridge-tile-east`) with independent per-tile readiness and content revision.
#[derive(Debug)]
pub(crate) struct MultiTileRidgeWorld {
    origin_ecef: Vec3,
    east: Vec3,
    up: Vec3,
    ready_west: AtomicBool,
    pub(crate) ready_center: AtomicBool,
    ready_east: AtomicBool,
    rev_west: AtomicU8,
    rev_center: AtomicU8,
    rev_east: AtomicU8,
}

impl MultiTileRidgeWorld {
    pub(crate) fn new() -> Arc<Self> {
        let [_n, e, d] = ned_basis(ORIGIN_LAT, ORIGIN_LON);
        Arc::new(Self {
            origin_ecef: to_ecef(ORIGIN_LAT, ORIGIN_LON, 0.0),
            east: e,
            up: scale(d, -1.0),
            ready_west: AtomicBool::new(true),
            ready_center: AtomicBool::new(true),
            ready_east: AtomicBool::new(true),
            rev_west: AtomicU8::new(0),
            rev_center: AtomicU8::new(0),
            rev_east: AtomicU8::new(0),
        })
    }

    fn east_m(&self, lat: f64, lon: f64) -> f64 {
        dot(sub(to_ecef(lat, lon, 0.0), self.origin_ecef), self.east)
    }

    fn tile_index(&self, lat: f64, lon: f64) -> usize {
        let x = self.east_m(lat, lon);
        if x < -200.0 {
            0
        } else if x <= 200.0 {
            1
        } else {
            2
        }
    }

    fn tile_key(idx: usize) -> &'static str {
        match idx {
            0 => "ridge-tile-west",
            1 => "ridge-tile-center",
            _ => "ridge-tile-east",
        }
    }

    fn tile_rev(&self, idx: usize) -> u8 {
        match idx {
            0 => self.rev_west.load(Ordering::SeqCst),
            1 => self.rev_center.load(Ordering::SeqCst),
            _ => self.rev_east.load(Ordering::SeqCst),
        }
    }

    fn tile_ready(&self, idx: usize) -> bool {
        match idx {
            0 => self.ready_west.load(Ordering::SeqCst),
            1 => self.ready_center.load(Ordering::SeqCst),
            _ => self.ready_east.load(Ordering::SeqCst),
        }
    }
}

impl TerrainSampler for MultiTileRidgeWorld {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let idx = self.tile_index(lat, lon);
        let rev = self.tile_rev(idx);
        let x = self.east_m(lat, lon);
        let u = x / 700.0;
        let h = 350.0 * fdlibm::exp(-(u * u)) + f64::from(rev) * 25.0;
        TerrainSample {
            height_msl: h,
            height_ellipsoid: h,
            normal: self.up,
            surface: TerrainSurface::Grass,
            friction: 0.7,
            quality: TerrainQuality::Dem,
            tile_key: Self::tile_key(idx).to_owned(),
            patch_hash: "ridge-v1".to_owned(),
        }
    }

    fn ready(&self, lat: f64, lon: f64) -> bool {
        self.tile_ready(self.tile_index(lat, lon))
    }

    fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
        0.0
    }

    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
        let idx = self.tile_index(lat, lon);
        let rev = self.tile_rev(idx);
        let mut h = Sha256::new();
        h.update(Self::tile_key(idx).as_bytes());
        h.update([rev]);
        Some(format!("{:x}", h.finalize()))
    }
}

/// Flat world with explicit asphalt/dirt + edge for Flight B (ground + wind combined replay).
#[derive(Debug)]
struct GroundWindWorld {
    plane: AnalyticTerrain,
    origin: Vec3,
    north: Vec3,
}

impl GroundWindWorld {
    fn new() -> Arc<Self> {
        let lat = 40.05 * DEG;
        let lon = -75.0 * DEG;
        Arc::new(Self {
            plane: AnalyticTerrain::new(lat, lon, 0.0),
            origin: to_ecef(lat, lon, 0.0),
            north: ned_basis(lat, lon)[0],
        })
    }

    fn north_m(&self, lat: f64, lon: f64) -> f64 {
        dot(sub(to_ecef(lat, lon, 0.0), self.origin), self.north)
    }
}

impl TerrainSampler for GroundWindWorld {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        self.plane.sample(lat, lon)
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        true
    }
    fn geoid(&self, lat: f64, lon: f64) -> f64 {
        self.plane.geoid(lat, lon)
    }
    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
        self.plane.replay_identity(lat, lon)
    }
    fn contact_material(&self, lat: f64, lon: f64) -> Option<ContactMaterialSample> {
        let y = self.north_m(lat, lon);
        if y < 15.0 {
            Some(ContactMaterialSample {
                material: GroundMaterial::Asphalt,
                inferred: false,
                content_identity: ASPHALT_ID.into(),
            })
        } else {
            Some(ContactMaterialSample {
                material: GroundMaterial::Dirt,
                inferred: false,
                content_identity: DIRT_ID.into(),
            })
        }
    }
    fn contact_material_edge(&self, lat: f64, lon: f64) -> Option<ContactMaterialEdge> {
        let y = self.north_m(lat, lon);
        if (y - 15.0).abs() > 8.0 {
            return None;
        }
        let d = y - 15.0;
        let (beyond, distance_m, gradient_ecef) = if d < 0.0 {
            (GroundMaterial::Dirt, d, self.north)
        } else {
            (GroundMaterial::Asphalt, -d, scale(self.north, -1.0))
        };
        Some(ContactMaterialEdge { beyond, distance_m, gradient_ecef, content_identity: EDGE_ID.into() })
    }
}

/// Slice 2 step 6's T7 (docs/design/m7-strip-step6.md): the two flights' recordings, byte for byte,
/// as they were at 743d4647, before the strips were recorded.
const FLIGHT_A_SHA256: &str = "e5db4c05b5f58c73e588ba0f9adfa3b910dc2e25c7a424d0d0b56f3e7fd78c48";
const FLIGHT_B_SHA256: &str = "9c8fa0d1250919cf30750971930b6d26664b5b472fceb20ed889dc61918a1826";

fn state_digest(s: &SimulationState) -> [u8; 32] {
    Sha256::digest(serde_json::to_string(s).unwrap()).into()
}

fn frame_digest(snap: &SimulationSnapshot) -> [u8; 32] {
    Sha256::digest(serde_json::to_string(&snap.flight_model).unwrap()).into()
}

#[derive(Default, PartialEq, Debug)]
struct Trace {
    states: Vec<[u8; 32]>,
    frames: Vec<[u8; 32]>,
}

impl Trace {
    fn push(&mut self, snap: &SimulationSnapshot) {
        self.states.push(state_digest(&snap.state));
        self.frames.push(frame_digest(snap));
    }
}

pub(crate) fn flight_a_engine(
    world: Arc<MultiTileRidgeWorld>,
    aircraft: AircraftDefinition,
) -> (SimulationEngine, Controls) {
    let weather = Weather {
        wind_direction: 250.0,
        wind_speed: 12.0,
        gust: 15.0,
        turbulence: 2.0 / 3.0,
        cloud_coverage: 0.0,
        cloud_base: 2000.0,
        ..standard_weather()
    };
    let env = EnvironmentSnapshot {
        terrain: world.clone(),
        weather,
        utc: SUMMER_NOON_UTC_MS,
        turbulence_seed: 172,
    };
    let [n, e, _d] = ned_basis(ORIGIN_LAT, ORIGIN_LON);
    let start_geo = from_ecef(add(to_ecef(ORIGIN_LAT, ORIGIN_LON, 0.0), scale(e, -120.0)));
    let ground_h = world.sample(start_geo.lat, start_geo.lon).height_msl;
    let ic = InitialCondition {
        lat: start_geo.lat,
        lon: start_geo.lon,
        altitude_msl: ground_h + 350.0,
        airspeed: 45.0,
        heading: 55.0 * DEG,
        fuel: Some(144.0),
        ..Default::default()
    };
    // Place the initial session thermal anchor deterministically so the 10 s ridge flight
    // crosses an active thermal core (while Flight B tests `thermal_anchor: None` auto-anchoring).
    let thermal_def = profile::wind_profile().thermals.unwrap();
    let p_start = to_ecef(start_geo.lat, start_geo.lon, 0.0);
    let mut best_anchor = [start_geo.lat, start_geo.lon];
    let mut best_w = 0.0f64;
    for ix in 0..40 {
        for iy in 0..40 {
            let ox = -((ix as f64 + 0.5) * 60.0);
            let oy = -((iy as f64 + 0.5) * 60.0);
            let ag = from_ecef(add(add(p_start, scale(e, ox)), scale(n, oy)));
            let w = super::thermals::evaluate_thermal_updraft(
                &thermal_def,
                172,
                [ag.lat, ag.lon],
                [0.0, 0.0],
                SUMMER_NOON_UTC_MS + 3000.0,
                start_geo.lat,
                start_geo.lon,
                350.0,
                &weather,
            );
            if w > best_w {
                best_w = w;
                best_anchor = [ag.lat, ag.lon];
            }
        }
    }
    let systems = trainer_with_systems();
    let (mut state, mut controls) =
        create_state_with_systems(&systems, &env, &ic, 0.03, SystemsInitialCondition::Running).unwrap();
    controls.throttle = 0.72;
    state.flight_model = Some(FlightModelState {
        ground: Some(initial_ground_memory(&aircraft)),
        wind: Some(WindDisturbanceState { thermal_anchor: Some(best_anchor), ..Default::default() }),
        strips: None,
    });
    let mut engine = SimulationEngine::from_state(env, state, controls, aircraft).unwrap();
    engine.paused = false;
    (engine, controls)
}

pub(crate) fn apply_flight_a_script(tick: u32, base_controls: Controls, engine: &mut SimulationEngine) {
    let mut c = base_controls;
    if tick >= 300 {
        c.elevator = -0.02;
        c.aileron = 0.03;
    }
    if tick >= 700 {
        engine.environment.weather.wind_speed = 14.0;
        engine.environment.weather.gust = 18.0;
    }
    engine.set_controls(c).unwrap();
}

fn replay_recording(
    recording: Recording,
    world: Arc<dyn TerrainSampler>,
    aircraft: AircraftDefinition,
    start_state: SimulationState,
    start_controls: Controls,
) -> (SimulationEngine, Trace) {
    let env = EnvironmentSnapshot {
        terrain: world,
        weather: standard_weather(),
        utc: SUMMER_NOON_UTC_MS,
        turbulence_seed: 999,
    };
    let mut target = SimulationEngine::from_state(env, start_state, start_controls, aircraft).unwrap();
    let ticks = recording.header.ticks;
    let mut session = target.begin_replay(recording).unwrap();
    let mut trace = Trace::default();
    for t in 0..ticks {
        match session.advance(&mut target, 1).unwrap() {
            ReplayProgress::Advanced { tick, snapshot } => {
                assert_eq!(tick, t + 1);
                trace.push(&snapshot);
            }
            ReplayProgress::Complete(snapshot) => {
                assert_eq!(t + 1, ticks);
                trace.push(&snapshot);
            }
            ReplayProgress::WaitingForTerrain { tick, missing } => {
                panic!("unexpected terrain wait at tick {tick}: {missing:?}");
            }
        }
    }
    (target, trace)
}

#[test]
fn gate9_exact_replay_resume_ridge_stencil_and_fail_closed() {
    // Sanity check solar elevation > 50 deg at SUMMER_NOON_UTC_MS.
    let sun_deg = solar_elevation_rad(SUMMER_NOON_UTC_MS, ORIGIN_LAT, ORIGIN_LON) / DEG;
    assert!(sun_deg > 50.0, "expected high summer sun, got {sun_deg:.2} deg");

    let aircraft = ground_wind_aircraft();
    let world_a = MultiTileRidgeWorld::new();
    let (mut src_a, base_c_a) = flight_a_engine(world_a.clone(), aircraft.clone());
    let fresh_state_a = src_a.state.clone();
    let fresh_controls_a = base_c_a;

    // Fly Flight A: 1,200 ticks (10 s) across multi-tile ridge with Dryden + ridge + thermals.
    let mut trace_a = Trace::default();
    let mut max_lin = 0.0f64;
    let mut max_rot = 0.0f64;
    let mut max_ridge = 0.0f64;
    let mut max_thermal = 0.0f64;
    let mut checkpoint_state: Option<SimulationState> = None;
    let mut checkpoint_controls: Option<Controls> = None;
    let mut checkpoint_weather: Option<Weather> = None;

    for tick in 0..1200u32 {
        apply_flight_a_script(tick, base_c_a, &mut src_a);
        let snap = src_a.step().unwrap();
        assert!(!snap.paused, "Flight A paused at tick {tick}: {:?}", src_a.pause_reason);
        let fm = snap.flight_model.as_ref().expect("FlightModelFrame present");
        assert_eq!(fm.model_id, GROUND_WIND_MODEL_ID);
        let wf = fm.wind.expect("WindDisturbanceFrame present");
        assert_eq!(wf.noise_counter, u64::from(tick));
        max_lin = max_lin.max(wf.linear_gust_body_mps.iter().map(|v| v.abs()).fold(0.0f64, f64::max));
        max_rot = max_rot.max(wf.rotary_gust_body_rad_s.iter().map(|v| v.abs()).fold(0.0f64, f64::max));
        max_ridge = max_ridge.max(wf.ridge_updraft_mps.abs());
        max_thermal = max_thermal.max(wf.thermal_updraft_mps.abs());
        trace_a.push(&snap);

        if tick + 1 == 600 {
            checkpoint_state = Some(src_a.state.clone());
            checkpoint_controls = Some(src_a.controls);
            checkpoint_weather = Some(src_a.environment.weather);
        }
    }

    // Pre-conditions: all three wind components actually ran!
    assert!(max_lin > 0.2, "expected non-trivial linear Dryden gust, got {max_lin}");
    assert!(max_rot > 0.01, "expected non-trivial rotary Dryden gust, got {max_rot}");
    assert!(max_ridge > 0.5, "expected non-trivial ridge updraft, got {max_ridge}");
    assert!(max_thermal > 0.05, "expected non-trivial thermal velocity, got {max_thermal}");
    let end_wind_a = src_a.state.flight_model.as_ref().unwrap().wind.unwrap();
    assert_eq!(end_wind_a.noise_counter, 1200);
    assert!(end_wind_a.thermal_anchor.is_some());

    // Check 9.1: Round trip (Flight A).
    let rec_a = src_a.recording().unwrap();
    assert_eq!(rec_a.header.version, 4);
    assert_eq!(rec_a.header.physics_model, GROUND_WIND_MODEL_ID);
    assert_eq!(rec_a.header.ticks, 1200);
    let bytes_a = rec_a.to_bytes().unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes_a)), FLIGHT_A_SHA256, "Flight A's bytes");
    let decoded_a = Recording::from_bytes(&bytes_a, &aircraft).unwrap();
    assert_eq!(decoded_a, rec_a);
    assert_eq!(decoded_a.to_bytes().unwrap(), bytes_a);

    // Check 9.4 (part 1): All three ridge stencil tiles are in RecordingBody.terrain.
    let tile_keys: BTreeSet<&str> = rec_a.body.terrain.iter().map(|r| r.tile_key.as_str()).collect();
    for expected_key in ["ridge-tile-west", "ridge-tile-center", "ridge-tile-east"] {
        assert!(
            tile_keys.contains(expected_key),
            "expected ridge stencil tile {expected_key} in recording terrain refs: {tile_keys:?}"
        );
    }

    // Check 9.2: Exact replay twice (Flight A), tick-by-tick state + FlightModelFrame.
    for run in 0..2 {
        let (_, rtrace) = replay_recording(
            decoded_a.clone(),
            MultiTileRidgeWorld::new(),
            aircraft.clone(),
            fresh_state_a.clone(),
            fresh_controls_a,
        );
        assert_eq!(rtrace, trace_a, "Flight A replay run {run} diverged from source");
    }

    // Check 9.3: Mid-flight resume at tick 600 + anchor preservation + mutation check.
    let ck_state = checkpoint_state.unwrap();
    let ck_controls = checkpoint_controls.unwrap();
    let ck_weather = checkpoint_weather.unwrap();
    let ck_wind = ck_state.flight_model.as_ref().unwrap().wind.unwrap();
    assert_eq!(ck_wind.noise_counter, 600);
    assert!(ck_wind.thermal_anchor.is_some());
    assert!(ck_wind.u_state != 0.0);

    let world_resume = MultiTileRidgeWorld::new();
    let (mut resumed, _) = flight_a_engine(world_resume.clone(), aircraft.clone());
    resumed.environment.weather = ck_weather;
    resumed.reset(ck_state.clone(), ck_controls).unwrap();
    resumed.paused = false;
    let mut resume_trace = Trace::default();
    for tick in 600..1200u32 {
        apply_flight_a_script(tick, base_c_a, &mut resumed);
        let snap = resumed.step().unwrap();
        assert!(!snap.paused);
        resume_trace.push(&snap);
    }
    assert_eq!(resume_trace.states, trace_a.states[600..1200], "resumed states must match exact bits");
    assert_eq!(resume_trace.frames, trace_a.frames[600..1200], "resumed frames must match exact bits");

    let rec_resume = resumed.recording().unwrap();
    assert_eq!(rec_resume.header.version, 4);
    assert_eq!(rec_resume.header.physics_model, GROUND_WIND_MODEL_ID);
    assert_eq!(rec_resume.header.ticks, 600);
    let rec_resume_bytes = rec_resume.to_bytes().unwrap();
    let rec_resume_dec = Recording::from_bytes(&rec_resume_bytes, &aircraft).unwrap();
    let (_, rec_resume_trace) = replay_recording(
        rec_resume_dec,
        MultiTileRidgeWorld::new(),
        aircraft.clone(),
        fresh_state_a.clone(),
        fresh_controls_a,
    );
    assert_eq!(rec_resume_trace, resume_trace, "resumed recording replay must match exact bits");

    // Mutation: clearing thermal_anchor on resume must diverge (proving anchor is loaded from memory).
    let mut mutated_state = ck_state.clone();
    mutated_state.flight_model.as_mut().unwrap().wind.as_mut().unwrap().thermal_anchor = None;
    let (mut mut_eng, _) = flight_a_engine(MultiTileRidgeWorld::new(), aircraft.clone());
    mut_eng.environment.weather = ck_weather;
    mut_eng.reset(mutated_state, ck_controls).unwrap();
    mut_eng.paused = false;
    let mut mut_trace = Trace::default();
    for tick in 600..1200u32 {
        apply_flight_a_script(tick, base_c_a, &mut mut_eng);
        mut_trace.push(&mut_eng.step().unwrap());
    }
    assert_ne!(
        mut_trace.states,
        trace_a.states[600..1200],
        "mutation check: clearing thermal_anchor must diverge"
    );

    // Check 9.4 (part 2): Live missing downwind stencil tile pauses cleanly with zero noise consumed.
    let world_pause = MultiTileRidgeWorld::new();
    let (mut paused_eng, _) = flight_a_engine(world_pause.clone(), aircraft.clone());
    let mut paused_trace = Trace::default();
    let mut paused_once = false;
    for tick in 0..1200u32 {
        apply_flight_a_script(tick, base_c_a, &mut paused_eng);
        if tick == 20 {
            // At tick 20, aircraft is in ridge-tile-center (ready_center == true),
            // while the +500 m downwind stencil probe reaches ridge-tile-east.
            let g = from_ecef(paused_eng.state.position);
            assert_eq!(world_pause.tile_index(g.lat, g.lon), 1, "expected aircraft in center tile");
            world_pause.ready_east.store(false, Ordering::SeqCst);
            let before_digest = state_digest(&paused_eng.state);
            let before_counter = paused_eng.state.flight_model.as_ref().unwrap().wind.unwrap().noise_counter;
            for _ in 0..10 {
                let s = paused_eng.step().unwrap();
                assert!(s.paused);
                assert_eq!(
                    paused_eng.pause_reason,
                    Some(PauseReason::TerrainUnavailable { tile_key: "ridge-tile-east".into() })
                );
                assert_eq!(paused_eng.ticks(), tick);
                assert_eq!(state_digest(&paused_eng.state), before_digest);
                assert_eq!(
                    paused_eng.state.flight_model.as_ref().unwrap().wind.unwrap().noise_counter,
                    before_counter
                );
            }
            world_pause.ready_east.store(true, Ordering::SeqCst);
            paused_eng.paused = false;
            paused_once = true;
        }
        let snap = paused_eng.step().unwrap();
        assert!(!snap.paused, "paused unexpectedly at tick {tick}: {:?}", paused_eng.pause_reason);
        paused_trace.push(&snap);
    }
    assert!(paused_once);
    assert_eq!(paused_trace, trace_a, "live missing stencil tile pause + resume must match exact bits");
    let rec_paused = paused_eng.recording().expect("recording after clean stencil pause must succeed");
    assert_eq!(rec_paused, rec_a);

    // Check 9.4 (part 3): Replay missing stencil tile waits without consuming ticks/noise, then completes.
    let world_wait = MultiTileRidgeWorld::new();
    let (mut wait_eng, _) = flight_a_engine(world_wait.clone(), aircraft.clone());
    let mut wait_session = wait_eng.begin_replay(decoded_a.clone()).unwrap();
    world_wait.ready_east.store(false, Ordering::SeqCst);
    let before_wait = state_digest(&wait_eng.state);
    match wait_session.advance(&mut wait_eng, 10).unwrap() {
        ReplayProgress::WaitingForTerrain { tick, missing } => {
            assert_eq!(tick, 0);
            assert!(
                missing.iter().any(|m| m.tile_key == "ridge-tile-east"),
                "expected ridge-tile-east in missing list: {missing:?}"
            );
        }
        other => panic!("expected WaitingForTerrain, got {other:?}"),
    }
    assert_eq!(wait_session.tick(), 0);
    assert_eq!(wait_eng.ticks(), 0);
    assert_eq!(state_digest(&wait_eng.state), before_wait);
    world_wait.ready_east.store(true, Ordering::SeqCst);
    let mut wait_trace = Trace::default();
    for _ in 0..1200 {
        match wait_session.advance(&mut wait_eng, 1).unwrap() {
            ReplayProgress::Advanced { snapshot, .. } | ReplayProgress::Complete(snapshot) => {
                wait_trace.push(&snapshot);
            }
            ReplayProgress::WaitingForTerrain { tick, missing } => {
                panic!("unexpected wait at {tick}: {missing:?}");
            }
        }
    }
    assert_eq!(wait_trace, trace_a, "replay after stencil terrain wait must match exact bits");

    // Check 9.4 (part 4): Changed stencil tile content under same key refuses to advance.
    let world_changed = MultiTileRidgeWorld::new();
    world_changed.rev_east.store(1, Ordering::SeqCst);
    let (mut chg_eng, _) = flight_a_engine(world_changed, aircraft.clone());
    let mut chg_session = chg_eng.begin_replay(decoded_a.clone()).unwrap();
    let before_chg = state_digest(&chg_eng.state);
    match chg_session.advance(&mut chg_eng, 1).unwrap() {
        ReplayProgress::WaitingForTerrain { tick, missing } => {
            assert_eq!(tick, 0);
            assert!(missing.iter().any(|m| m.tile_key == "ridge-tile-east"));
        }
        other => panic!("expected WaitingForTerrain on changed stencil tile, got {other:?}"),
    }
    assert_eq!(state_digest(&chg_eng.state), before_chg);

    // Check 9.5: Changed dependencies, versions, memory, and closed wind admission fail closed atomically.
    let (mut guard_eng, _) = flight_a_engine(MultiTileRidgeWorld::new(), aircraft.clone());
    guard_eng.step().unwrap();
    let before_snap = serde_json::to_string(&guard_eng.snapshot().unwrap()).unwrap();
    let assert_refused = |eng: &mut SimulationEngine, rec: Recording, label: &str| {
        assert!(eng.begin_replay(rec).is_err(), "expected refusal for {label}");
        assert_eq!(
            serde_json::to_string(&eng.snapshot().unwrap()).unwrap(),
            before_snap,
            "refusal {label} must not mutate target engine"
        );
    };

    // Wrong physics_model IDs
    for bad_id in [live::MODEL_ID, WIND_MODEL_ID, crate::recording::SYSTEMS_PHYSICS_MODEL_ID] {
        let mut r = decoded_a.clone();
        r.header.physics_model = bad_id.to_owned();
        assert_refused(&mut guard_eng, r, bad_id);
    }
    // Wrong versions
    for bad_ver in [1u32, 2, 3, 5] {
        let mut r = decoded_a.clone();
        r.header.version = bad_ver;
        assert_refused(&mut guard_eng, r, &format!("version {bad_ver}"));
    }
    // Edited initial wind memory without recomputed body digest
    {
        let mut r = decoded_a.clone();
        r.body.initial.flight_model.as_mut().unwrap().wind.as_mut().unwrap().noise_counter = 99;
        assert_refused(&mut guard_eng, r, "edited noise_counter");
    }
    {
        let mut r = decoded_a.clone();
        r.body.initial.flight_model.as_mut().unwrap().wind.as_mut().unwrap().u_state = 1.25;
        assert_refused(&mut guard_eng, r, "edited u_state");
    }
    // Non-finite wind memory refused by validation
    {
        let mut r = decoded_a.clone();
        r.body.initial.flight_model.as_mut().unwrap().wind.as_mut().unwrap().u_state = f64::NAN;
        assert_refused(&mut guard_eng, r, "NaN u_state");
    }
    {
        let mut r = decoded_a.clone();
        r.body.initial.flight_model.as_mut().unwrap().wind.as_mut().unwrap().thermal_anchor =
            Some([f64::NAN, 0.0]);
        assert_refused(&mut guard_eng, r, "NaN thermal_anchor");
    }
    {
        let mut r = decoded_a.clone();
        r.body.initial.flight_model.as_mut().unwrap().wind.as_mut().unwrap().thermal_air_offset_m[0] += 10.0;
        assert_refused(&mut guard_eng, r, "edited thermal_air_offset_m");
    }
    {
        let mut r = decoded_a.clone();
        r.body.initial.flight_model.as_mut().unwrap().wind.as_mut().unwrap().thermal_air_offset_m =
            [f64::NAN, 0.0];
        assert_refused(&mut guard_eng, r, "NaN thermal_air_offset_m");
    }
    // Changed wind aircraft definition parameters (aircraft_digest mismatch)
    for (label, mutate) in [
        (
            "min_convection_speed_mps",
            Box::new(|a: &mut AircraftDefinition| {
                a.flight_model.as_mut().unwrap().wind.as_mut().unwrap().dryden.min_convection_speed_mps +=
                    0.5;
            }) as Box<dyn FnOnce(&mut AircraftDefinition)>,
        ),
        (
            "ridge.height_scale_m",
            Box::new(|a: &mut AircraftDefinition| {
                a.flight_model
                    .as_mut()
                    .unwrap()
                    .wind
                    .as_mut()
                    .unwrap()
                    .ridge
                    .as_mut()
                    .unwrap()
                    .height_scale_m += 10.0;
            }),
        ),
        (
            "thermals.max_core_speed_mps",
            Box::new(|a: &mut AircraftDefinition| {
                a.flight_model
                    .as_mut()
                    .unwrap()
                    .wind
                    .as_mut()
                    .unwrap()
                    .thermals
                    .as_mut()
                    .unwrap()
                    .max_core_speed_mps += 0.5;
            }),
        ),
        (
            "pitot_position_body_m",
            Box::new(|a: &mut AircraftDefinition| {
                a.flight_model.as_mut().unwrap().wind.as_mut().unwrap().pitot_position_body_m[1] -= 0.1;
            }),
        ),
    ] {
        let mut alt = aircraft.clone();
        mutate(&mut alt);
        let (mut alt_eng, _) = flight_a_engine(MultiTileRidgeWorld::new(), alt);
        let alt_before = serde_json::to_string(&alt_eng.snapshot().unwrap()).unwrap();
        assert!(alt_eng.begin_replay(decoded_a.clone()).is_err(), "changed {label} must fail");
        assert_eq!(serde_json::to_string(&alt_eng.snapshot().unwrap()).unwrap(), alt_before);
    }

    // Flight B: Ground taxi + gusty crosswind + thermals (combined ground materials/edges + wind replay).
    let world_b = GroundWindWorld::new();
    let weather_b = Weather {
        wind_direction: 270.0,
        wind_speed: 8.0,
        gust: 12.0,
        turbulence: 2.0 / 3.0,
        cloud_coverage: 0.0,
        cloud_base: 2000.0,
        ..standard_weather()
    };
    let env_b = EnvironmentSnapshot {
        terrain: world_b.clone(),
        weather: weather_b,
        utc: SUMMER_NOON_UTC_MS,
        turbulence_seed: 42,
    };
    let ic_b = InitialCondition {
        lat: 40.05 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 1.35,
        heading: 0.0,
        fuel: Some(144.0),
        ..Default::default()
    };
    let systems = trainer_with_systems();
    // FLIGHT_B_SHA256 is older than the rule that a start at airspeed 0 stands still
    // (docs/design/m8-runway-start-in-wind.md). Its velocity is zeroed below, but its airspeed line's
    // first pressure was the drifting airplane's, without the wind in it, so it's made that way here.
    let (mut st_b, mut ctrl_b) = crate::trim::drifting(|| {
        create_state_with_systems(&systems, &env_b, &ic_b, 0.0, SystemsInitialCondition::Running).unwrap()
    });
    st_b.velocity = [0.0; 3];
    st_b.wheels = [0.0; 3];
    ctrl_b.throttle = 0.25;
    st_b.flight_model = Some(FlightModelState {
        ground: Some(initial_ground_memory(&aircraft)),
        wind: Some(WindDisturbanceState::default()),
        strips: None,
    });
    let init_b = st_b.clone();
    let mut src_b = SimulationEngine::from_state(env_b, st_b, ctrl_b, aircraft.clone()).unwrap();
    src_b.paused = false;
    let mut trace_b = Trace::default();
    for tick in 0..600u32 {
        let mut c = ctrl_b;
        c.throttle = if tick < 120 { 0.0 } else { 0.35 };
        c.brake_left = if tick < 120 { 1.0 } else { 0.0 };
        c.brake_right = if tick < 120 { 1.0 } else { 0.0 };
        src_b.set_controls(c).unwrap();
        let snap = src_b.step().unwrap();
        assert!(!snap.paused, "Flight B paused at tick {tick}: {:?}", src_b.pause_reason);
        trace_b.push(&snap);
    }
    let rec_b = src_b.recording().unwrap();
    assert!(
        src_b.state.flight_model.as_ref().unwrap().wind.unwrap().thermal_anchor.is_some(),
        "Flight B must auto-anchor thermal lattice from None"
    );
    assert_eq!(rec_b.header.version, 4);
    assert_eq!(rec_b.header.physics_model, GROUND_WIND_MODEL_ID);
    assert!(!rec_b.body.materials.is_empty(), "Flight B must record ground contact materials");
    let bytes_b = rec_b.to_bytes().unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes_b)), FLIGHT_B_SHA256, "Flight B's bytes");
    let dec_b = Recording::from_bytes(&bytes_b, &aircraft).unwrap();
    assert_eq!(dec_b, rec_b);
    for run in 0..2 {
        let (_, rtrace_b) =
            replay_recording(dec_b.clone(), GroundWindWorld::new(), aircraft.clone(), init_b.clone(), ctrl_b);
        assert_eq!(rtrace_b, trace_b, "Flight B replay run {run} diverged");
    }

    // Check 9.5 (identity-based admission): stripping wind from the aircraft or targeting an
    // unadmitted model ID fails closed on both Recording::from_bytes and begin_replay.
    let ground_only = trainer_m7_ground();
    assert!(
        Recording::from_bytes(&bytes_a, &ground_only).is_err(),
        "GROUND_WIND_MODEL_ID recording must be refused against a ground-only aircraft"
    );
    let mut bad_aircraft = aircraft.clone();
    bad_aircraft.flight_model.as_mut().unwrap().model_id = "vectorfs-native-m7-ground-wind-v2".into();
    assert!(
        Recording::from_bytes(&bytes_a, &bad_aircraft).is_err(),
        "unadmitted wind model ID must be refused on Recording::from_bytes"
    );
    let mut tampered = decoded_a;
    tampered.header.physics_model = "vectorfs-native-m7-ground-wind-v2".into();
    assert!(
        matches!(guard_eng.begin_replay(tampered), Err(SimError::InvalidRecording(_))),
        "begin_replay must refuse unadmitted wind physics_model"
    );

    eprintln!(
        "Gate 9 PASS: Flight A (1200 ticks, max_lin={max_lin:.3} m/s, max_rot={max_rot:.4} rad/s, \
         max_ridge={max_ridge:.3} m/s, max_thermal={max_thermal:.3} m/s, tiles={tile_keys:?}) & \
         Flight B (600 ticks, materials={}, edges={}) roundtrip, double-replay, resume, stencil-pause \
         and fail-closed checks all passed.",
        rec_b.body.materials.len(),
        rec_b.body.edges.len()
    );
}

fn percentile_us(sorted_ns: &[u128], p: f64) -> f64 {
    let idx = (((sorted_ns.len() - 1) as f64) * p).round() as usize;
    sorted_ns[idx.min(sorted_ns.len() - 1)] as f64 / 1000.0
}

#[test]
#[ignore = "Gate 10 release timing benchmark; run with --release -- --ignored --nocapture"]
fn gate10_wind_tick_cost() {
    let world = MultiTileRidgeWorld::new();
    let weather = Weather {
        wind_direction: 250.0,
        wind_speed: 12.0,
        gust: 15.0,
        turbulence: 2.0 / 3.0,
        cloud_coverage: 0.0,
        cloud_base: 2000.0,
        ..standard_weather()
    };
    let env = EnvironmentSnapshot {
        terrain: world.clone(),
        weather,
        utc: SUMMER_NOON_UTC_MS,
        turbulence_seed: 172,
    };
    let [_n, e, _d] = ned_basis(ORIGIN_LAT, ORIGIN_LON);
    let start_geo = from_ecef(add(to_ecef(ORIGIN_LAT, ORIGIN_LON, 0.0), scale(e, -120.0)));
    let ground_h = world.sample(start_geo.lat, start_geo.lon).height_msl;
    let ic = InitialCondition {
        lat: start_geo.lat,
        lon: start_geo.lon,
        altitude_msl: ground_h + 350.0,
        airspeed: 45.0,
        heading: 55.0 * DEG,
        fuel: Some(144.0),
        ..Default::default()
    };
    let legacy_aircraft = trainer_with_systems();
    let (legacy_init, mut controls) =
        create_state_with_systems(&legacy_aircraft, &env, &ic, 0.03, SystemsInitialCondition::Running)
            .unwrap();
    controls.throttle = 0.72;

    let wind_def = profile::wind_profile();
    let mut wind_aircraft = legacy_aircraft.clone();
    wind_aircraft.flight_model = Some(FlightModelDefinition {
        schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
        model_id: WIND_MODEL_ID.into(),
        revision: 1,
        ground: None,
        wind: Some(wind_def.clone()),
        strips: None,
        provenance: profile::wind_provenance(),
    });
    let mut wind_init = legacy_init.clone();
    wind_init.flight_model =
        Some(FlightModelState { ground: None, wind: Some(WindDisturbanceState::default()), strips: None });

    let ground_aircraft = trainer_m7_ground();
    let (mut st_g, _) =
        create_state_with_systems(&ground_aircraft, &env, &ic, 0.03, SystemsInitialCondition::Running)
            .unwrap();
    let gw_aircraft = trainer_m7_ground_wind();
    let (mut st_gw, _) =
        create_state_with_systems(&gw_aircraft, &env, &ic, 0.03, SystemsInitialCondition::Running).unwrap();

    let surface_offsets: [Vec3; 4] = [[0.0, -2.7, 0.0], [0.0, 2.7, 0.0], [-4.5, 0.0, 0.0], [-4.6, 0.0, -0.7]];

    const TICKS: usize = 1200;

    // Warm-up
    let mut ws = WindDisturbanceState::default();
    for _ in 0..100 {
        let (f, next, _) =
            TickAirField::prepare(&wind_def, &ws, &wind_init, &env, &wind_aircraft, PHYSICS_DT).unwrap();
        black_box(f.air_at_cg(wind_init.position));
        ws = next;
    }

    // 1) Isolated wind group share per tick (prepare + 4 surface gradients + CG + pitot),
    //    plus per-component breakdown (Dryden, Ridge, Thermals).
    let mut wind_only_ns = Vec::with_capacity(TICKS);
    let mut dryden_ns = Vec::with_capacity(TICKS);
    let mut ridge_ns = Vec::with_capacity(TICKS);
    let mut thermal_ns = Vec::with_capacity(TICKS);
    let mut st_w = wind_init.clone();
    let mut ws = WindDisturbanceState::default();
    let geo_0 = from_ecef(st_w.position);
    let ridge_def = wind_def.ridge.unwrap();
    let thermal_def = wind_def.thermals.unwrap();
    let anchor = [geo_0.lat, geo_0.lon];
    for _ in 0..TICKS {
        let t0 = Instant::now();
        let (field, next_ws, _) =
            TickAirField::prepare(&wind_def, &ws, &st_w, &env, &wind_aircraft, PHYSICS_DT).unwrap();
        let mut acc = field.air_at_cg(st_w.position);
        let pit = field.air_at_pitot(st_w.position);
        acc[0] += pit[0];
        for &r in &surface_offsets {
            let g = field.gradient_body_at(st_w.attitude, r);
            acc[0] += g[0] + g[1] + g[2];
        }
        black_box(acc);
        wind_only_ns.push(t0.elapsed().as_nanos());

        let td = Instant::now();
        let eta =
            super::noise::white_noise_quad(u64::from(env.turbulence_seed), ws.noise_counter, PHYSICS_DT);
        let coeffs = super::dryden::DrydenTickCoeffs::new(
            &wind_def.dryden,
            350.0,
            45.0,
            env.weather.turbulence,
            env.weather.wind_speed,
            env.weather.gust,
            PHYSICS_DT,
        );
        let (dout, _) = coeffs.step(&ws, eta);
        black_box(dout.linear_body_mps);
        dryden_ns.push(td.elapsed().as_nanos());

        let tr = Instant::now();
        let wr = super::ridge::evaluate_ridge_updraft(
            &ridge_def,
            geo_0.lat,
            geo_0.lon,
            350.0,
            env.weather.wind_speed,
            env.weather.wind_direction,
            env.terrain.as_ref(),
        )
        .unwrap();
        black_box(wr);
        ridge_ns.push(tr.elapsed().as_nanos());

        let tt = Instant::now();
        let wt = super::thermals::evaluate_thermal_updraft(
            &thermal_def,
            u64::from(env.turbulence_seed),
            anchor,
            ws.thermal_air_offset_m,
            env.utc,
            geo_0.lat,
            geo_0.lon,
            350.0,
            &env.weather,
        );
        black_box(wt);
        thermal_ns.push(tt.elapsed().as_nanos());

        ws = next_ws;
    }
    wind_only_ns.sort_unstable();
    dryden_ns.sort_unstable();
    ridge_ns.sort_unstable();
    thermal_ns.sort_unstable();

    // 2) Full airborne tick WITHOUT wind (legacy).
    let mut legacy_ns = Vec::with_capacity(TICKS);
    let mut st_l = legacy_init.clone();
    for _ in 0..TICKS {
        let t0 = Instant::now();
        st_l = advance_with_autopilot(&st_l, &controls, &env, &legacy_aircraft, PHYSICS_DT, false).unwrap();
        black_box(st_l.position);
        legacy_ns.push(t0.elapsed().as_nanos());
    }
    legacy_ns.sort_unstable();

    // 3) Full airborne tick WITH wind (Dryden + 6-probe ridge + 9-cell thermals, zero-clone).
    let mut full_wind_ns = Vec::with_capacity(TICKS);
    for _ in 0..TICKS {
        let t0 = Instant::now();
        st_w =
            advance_with_wind(&st_w, &controls, &env, &wind_aircraft, &wind_def, PHYSICS_DT, false).unwrap();
        black_box(st_w.position);
        full_wind_ns.push(t0.elapsed().as_nanos());
    }
    full_wind_ns.sort_unstable();

    // 4) Production admitted paths: trainer_m7_ground() vs trainer_m7_ground_wind() airborne.
    let mut ground_ns = Vec::with_capacity(TICKS);
    for _ in 0..TICKS {
        let t0 = Instant::now();
        st_g = advance_with_autopilot(&st_g, &controls, &env, &ground_aircraft, PHYSICS_DT, false).unwrap();
        black_box(st_g.position);
        ground_ns.push(t0.elapsed().as_nanos());
    }
    ground_ns.sort_unstable();

    let mut gw_ns = Vec::with_capacity(TICKS);
    for _ in 0..TICKS {
        let t0 = Instant::now();
        st_gw = advance_with_autopilot(&st_gw, &controls, &env, &gw_aircraft, PHYSICS_DT, false).unwrap();
        black_box(st_gw.position);
        gw_ns.push(t0.elapsed().as_nanos());
    }
    gw_ns.sort_unstable();

    let legacy_p50 = percentile_us(&legacy_ns, 0.50);
    let wind_p50 = percentile_us(&full_wind_ns, 0.50);
    let ground_p50 = percentile_us(&ground_ns, 0.50);
    let gw_p50 = percentile_us(&gw_ns, 0.50);

    println!(
        "Gate 10 (1200 ticks, Dryden + 6-probe ridge + 9-cell thermals, admitted production path):\n\
         - Wind group isolated:    p50={:.3} us, p95={:.3} us, p99={:.3} us, max={:.3} us\n\
         -   Dryden (noise+8st):   p50={:.3} us, p95={:.3} us, p99={:.3} us\n\
         -   Ridge (6-probe):      p50={:.3} us, p95={:.3} us, p99={:.3} us\n\
         -   Thermals (9-cell):    p50={:.3} us, p95={:.3} us, p99={:.3} us\n\
         - Airborne tick (legacy): p50={:.3} us, p95={:.3} us, p99={:.3} us, max={:.3} us\n\
         - Airborne tick (+wind):  p50={:.3} us, p95={:.3} us, p99={:.3} us, max={:.3} us (paired delta={:+.3} us)\n\
         - Airborne (m7_ground):   p50={:.3} us, p95={:.3} us, p99={:.3} us, max={:.3} us\n\
         - Airborne (ground+wind): p50={:.3} us, p95={:.3} us, p99={:.3} us, max={:.3} us (paired delta={:+.3} us)",
        percentile_us(&wind_only_ns, 0.50),
        percentile_us(&wind_only_ns, 0.95),
        percentile_us(&wind_only_ns, 0.99),
        *wind_only_ns.last().unwrap() as f64 / 1000.0,
        percentile_us(&dryden_ns, 0.50),
        percentile_us(&dryden_ns, 0.95),
        percentile_us(&dryden_ns, 0.99),
        percentile_us(&ridge_ns, 0.50),
        percentile_us(&ridge_ns, 0.95),
        percentile_us(&ridge_ns, 0.99),
        percentile_us(&thermal_ns, 0.50),
        percentile_us(&thermal_ns, 0.95),
        percentile_us(&thermal_ns, 0.99),
        legacy_p50,
        percentile_us(&legacy_ns, 0.95),
        percentile_us(&legacy_ns, 0.99),
        *legacy_ns.last().unwrap() as f64 / 1000.0,
        wind_p50,
        percentile_us(&full_wind_ns, 0.95),
        percentile_us(&full_wind_ns, 0.99),
        *full_wind_ns.last().unwrap() as f64 / 1000.0,
        wind_p50 - legacy_p50,
        ground_p50,
        percentile_us(&ground_ns, 0.95),
        percentile_us(&ground_ns, 0.99),
        *ground_ns.last().unwrap() as f64 / 1000.0,
        gw_p50,
        percentile_us(&gw_ns, 0.95),
        percentile_us(&gw_ns, 0.99),
        *gw_ns.last().unwrap() as f64 / 1000.0,
        gw_p50 - ground_p50,
    );
}
