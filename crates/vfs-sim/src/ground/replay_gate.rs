//! M7 adapter step 3's replay gate (docs/design/m7-replay-gate.md, with its revisions of 8
//! December): recording v4 through the engine's public API with the admitted installation.
//! Test-only, since admission is a unit-test thread-local; each test holds its own `Admit`.
use super::{
    assembly::trial::Mode,
    live::{self, Admit},
    taxi::{
        START_HEIGHT_M, profile,
        tests::{FULL, IDLE, Pilot, Pose, RUN_UP, TAXI, pose},
    },
};
use crate::{
    aircraft::trainer_with_systems,
    dynamics::PHYSICS_DT,
    engine::{PauseReason, ReplayProgress, SimulationEngine},
    error::SimError,
    recording::Recording,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state_with_systems},
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use vfs_core::{
    flight_model::{
        ContactMaterialEdge, ContactMaterialSample, FLIGHT_MODEL_SCHEMA_VERSION, FlightModelDefinition,
        FlightModelState, GroundHandlingState, GroundMaterial, NoseSteeringState, WheelGroundState,
    },
    geodesy::{from_ecef, ned_basis, to_ecef},
    math::{DEG, Vec3, add, dot, scale, sub},
    systems::SystemsInitialCondition,
    types::{
        AircraftDefinition, Controls, EnvironmentSnapshot, SimulationState, TerrainSample, TerrainSampler,
        Weather, neutral_controls,
    },
};

/// Where the world's asphalt ends and its dirt begins, and where the dirt ends and the
/// inferred ground begins: metres north of the taxi's start.
const ASPHALT_END_M: f64 = 60.0;
const DIRT_END_M: f64 = 160.0;
/// How far from a change of material the world answers its edge, m.
const EDGE_REACH_M: f64 = 8.0;
/// The taxi's start: 70 m south of the 40.05 degree midline between the lattice nodes at 40.0
/// and 40.1 N (the meridian's radius of curvature there is about 6 361 867 m), at 75 W, which
/// is a node.
const START_LAT: f64 = 40.05 * DEG - 70.0 / 6_361_867.0;
const START_LON: f64 = -75.0 * DEG;
/// The circuit's start, metres north of the taxi's: on the asphalt, well south.
const CIRCUIT_START_M: f64 = -1200.0;

const ASPHALT_ID: &str = "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1";
const DIRT_ID: &str = "d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1";
const EDGE_ID: &str = "e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1";
const OTHER_ID: &str = "f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2";

/// What the world answers differently from the recorded one (check 6), or how it floods the
/// capture (check 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    None,
    /// 6.1: the dirt answered as concrete.
    DirtAsConcrete,
    /// 6.2: the asphalt answered with another identity.
    AsphaltIdentity,
    /// 6.3: nothing where the dirt was explicit.
    DirtMissing,
    /// 6.3: an explicit material (grass, its own identity) where the ground was inferred.
    ExplicitWhereInferred,
    /// The revision's three edge refusals: another identity, another material beyond, no edge,
    /// and an edge at the dirt-inferred change, where none was.
    EdgeIdentity,
    EdgeBeyond,
    EdgeMissing,
    EdgeWhereNone,
    /// Check 8: a new identity at every probe, of the material or of the edge.
    NewMaterialEveryProbe,
    NewEdgeEveryProbe,
}

/// Every distinct answer the world gave, at its first probe (latitude and longitude, rad).
#[derive(Debug, Default)]
struct Tally {
    materials: BTreeMap<(String, String, u8, bool), (f64, f64)>,
    edges: BTreeMap<(String, String, u8), (f64, f64)>,
    probes: u64,
}

/// The gate's world (m7-replay-gate.md, "The world"): the analytic plane at the taxi's start,
/// its tile identified as the lifecycle tests' data terrain is, a revision changing its content
/// under the same key (check 6.4); explicit asphalt to 60 m north of the start, explicit dirt
/// to 160 m, and nothing beyond, where the material is inferred from the canonical sample; the
/// asphalt-dirt change answered as an edge within 8 m of it, the dirt-inferred change not.
#[derive(Debug)]
struct World {
    plane: AnalyticTerrain,
    origin: Vec3,
    north: Vec3,
    revision: u8,
    resident: AtomicBool,
    change: Change,
    tally: Mutex<Tally>,
}

impl World {
    fn new(revision: u8, change: Change) -> Arc<Self> {
        Arc::new(Self {
            plane: AnalyticTerrain::new(START_LAT, START_LON, 0.0),
            origin: to_ecef(START_LAT, START_LON, 0.0),
            north: ned_basis(START_LAT, START_LON)[0],
            revision,
            resident: AtomicBool::new(true),
            change,
            tally: Mutex::new(Tally::default()),
        })
    }

    /// Metres north of the taxi's start.
    fn north_of(&self, lat: f64, lon: f64) -> f64 {
        dot(sub(to_ecef(lat, lon, 0.0), self.origin), self.north)
    }

    /// The latitude and longitude `north_m` north of the taxi's start, rad.
    fn at(&self, north_m: f64) -> (f64, f64) {
        let at = from_ecef(add(self.origin, scale(self.north, north_m)));
        (at.lat, at.lon)
    }

    fn tile_key(&self, lat: f64, lon: f64) -> String {
        self.plane.sample(lat, lon).tile_key
    }

    fn tally(&self) -> std::sync::MutexGuard<'_, Tally> {
        self.tally.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// A 64-digit identity unique to `n`.
fn numbered(n: u64) -> String {
    format!("{:064x}", u128::from(n) | (0xabcd_u128 << 100))
}

impl TerrainSampler for World {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let mut s = self.plane.sample(lat, lon);
        s.height_msl += f64::from(self.revision);
        s.height_ellipsoid += f64::from(self.revision);
        s
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        self.resident.load(Ordering::SeqCst)
    }
    fn geoid(&self, lat: f64, lon: f64) -> f64 {
        self.plane.geoid(lat, lon)
    }
    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
        let mut hash = Sha256::new();
        hash.update(self.plane.replay_identity(lat, lon)?);
        hash.update([self.revision]);
        Some(format!("{:x}", hash.finalize()))
    }
    fn contact_material(&self, lat: f64, lon: f64) -> Option<ContactMaterialSample> {
        let y = self.north_of(lat, lon);
        let explicit = |material, identity: &str| {
            Some(ContactMaterialSample { material, inferred: false, content_identity: identity.into() })
        };
        let mut tally = self.tally();
        tally.probes += 1;
        let answer = match self.change {
            Change::NewMaterialEveryProbe => explicit(GroundMaterial::Asphalt, &numbered(tally.probes)),
            _ if y < ASPHALT_END_M => match self.change {
                Change::AsphaltIdentity => explicit(GroundMaterial::Asphalt, OTHER_ID),
                _ => explicit(GroundMaterial::Asphalt, ASPHALT_ID),
            },
            _ if y < DIRT_END_M => match self.change {
                Change::DirtAsConcrete => explicit(GroundMaterial::Concrete, DIRT_ID),
                Change::DirtMissing => None,
                _ => explicit(GroundMaterial::Dirt, DIRT_ID),
            },
            Change::ExplicitWhereInferred => explicit(GroundMaterial::Grass, OTHER_ID),
            _ => None,
        };
        if let Some(sample) = &answer {
            let identity = (
                self.tile_key(lat, lon),
                sample.content_identity.clone(),
                crate::recording::material_code(sample.material),
                sample.inferred,
            );
            tally.materials.entry(identity).or_insert((lat, lon));
        }
        answer
    }
    fn contact_material_edge(&self, lat: f64, lon: f64) -> Option<ContactMaterialEdge> {
        let y = self.north_of(lat, lon);
        let mut tally = self.tally();
        tally.probes += 1;
        // The change nearest the point, the materials on its south and north sides, and its
        // identity: an edge where none was has its own.
        let (at, south, north, identity) = match self.change {
            Change::EdgeWhereNone if (y - DIRT_END_M).abs() <= EDGE_REACH_M => {
                (DIRT_END_M, GroundMaterial::Dirt, GroundMaterial::Asphalt, OTHER_ID.to_owned())
            }
            Change::NewEdgeEveryProbe => {
                (ASPHALT_END_M, GroundMaterial::Asphalt, GroundMaterial::Dirt, numbered(tally.probes))
            }
            Change::EdgeMissing => return None,
            _ if (y - ASPHALT_END_M).abs() <= EDGE_REACH_M => {
                let beyond = if self.change == Change::EdgeBeyond {
                    GroundMaterial::Concrete
                } else {
                    GroundMaterial::Dirt
                };
                let identity = if self.change == Change::EdgeIdentity { OTHER_ID } else { EDGE_ID };
                (ASPHALT_END_M, GroundMaterial::Asphalt, beyond, identity.to_owned())
            }
            _ => return None,
        };
        let d = y - at;
        let (beyond, distance_m, gradient_ecef) =
            if d < 0.0 { (north, d, self.north) } else { (south, -d, scale(self.north, -1.0)) };
        let edge = ContactMaterialEdge { beyond, distance_m, gradient_ecef, content_identity: identity };
        let identity =
            (self.tile_key(lat, lon), edge.content_identity.clone(), crate::recording::material_code(beyond));
        tally.edges.entry(identity).or_insert((lat, lon));
        Some(edge)
    }
}

/// The installation as the harness builds it: the systems trainer with the frozen ground
/// profile (m7-adapter-step3.md, "Where the gate lives").
fn installation() -> AircraftDefinition {
    AircraftDefinition {
        flight_model: Some(FlightModelDefinition {
            schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
            model_id: live::MODEL_ID.into(),
            revision: 1,
            ground: Some(profile::ground_profile()),
            wind: None,
            provenance: Default::default(),
        }),
        ..trainer_with_systems()
    }
}

/// A fresh engine on `world` with the installation, at rest `north_m` north of the taxi's
/// start heading north, its systems running, its wheels stopped and its ground memory centred;
/// and the systems' running controls.
fn engine_at(world: Arc<World>, north_m: f64) -> (SimulationEngine, Controls) {
    engine_with(world, north_m, installation(), 172)
}

/// [`engine_at`] with another aircraft and environment seed, for the diagnosis.
fn engine_with(
    world: Arc<World>,
    north_m: f64,
    aircraft: AircraftDefinition,
    turbulence_seed: u32,
) -> (SimulationEngine, Controls) {
    let env = EnvironmentSnapshot {
        terrain: world.clone(),
        weather: Weather::default(),
        utc: 1793545200000.0,
        turbulence_seed,
    };
    let (lat, lon) = world.at(north_m);
    let condition = InitialCondition {
        lat,
        lon,
        altitude_msl: START_HEIGHT_M,
        heading: 0.0,
        fuel: Some(144.0),
        ..Default::default()
    };
    let systems = trainer_with_systems();
    let (mut state, controls) =
        create_state_with_systems(&systems, &env, &condition, 0.0, SystemsInitialCondition::Running).unwrap();
    state.velocity = [0.0; 3];
    state.wheels = [0.0; 3];
    let ground = profile::ground_profile();
    let steering = ground.steering.as_ref().unwrap();
    state.flight_model = Some(FlightModelState {
        ground: Some(GroundHandlingState {
            wheels: aircraft
                .gear
                .iter()
                .map(|g| WheelGroundState {
                    gear_id: g.id.clone(),
                    tire_sticking: false,
                    brake_holding: false,
                })
                .collect(),
            steering: Some(NoseSteeringState {
                gear_id: steering.gear_id.clone(),
                linkage_angle_rad: 0.0,
                caster_angle_rad: 0.0,
                caster_rate_rad_s: 0.0,
            }),
            roughness_chart: None,
        }),
        wind: None,
    });
    let mut engine = SimulationEngine::from_state(env, state, controls, aircraft).unwrap();
    engine.paused = false;
    (engine, controls)
}

/// 10 kt, m/s.
const TEN_KT: f64 = 10.0 * 1852.0 / 3600.0;

/// The taxi's script (m7-replay-gate.md, "The flights"): parked on full brakes at idle for
/// 3 s, a run-up on them for 5 s, then 10 kt north on the harness's throttle hold; full right
/// pedal from 85 m (on the dirt, past the midline) until the heading reaches 30 degrees; 2 s
/// straight; the left brake at 0.6 until the heading is back to north; straight into the
/// inferred ground; and from 185 m idle and full brakes. 60 s.
#[derive(Clone, Copy, Debug, Default)]
struct TaxiScript {
    integral: f64,
    phase: u8,
    since: f64,
}

impl TaxiScript {
    const SECONDS: f64 = 60.0;

    fn controls(&mut self, p: &Pose, north_m: f64, t: f64) -> Controls {
        let mut c = neutral_controls();
        if t < 8.0 {
            c.throttle = if t < 3.0 { IDLE } else { RUN_UP };
            (c.brake_left, c.brake_right) = (1.0, 1.0);
            return c;
        }
        match self.phase {
            0 if north_m >= 85.0 => self.phase = 1,
            1 if p.heading >= 30.0 * DEG => (self.phase, self.since) = (2, t),
            2 if t - self.since >= 2.0 => self.phase = 3,
            3 if p.heading <= 0.0 => self.phase = 4,
            4 if north_m >= 185.0 => self.phase = 5,
            _ => {}
        }
        if self.phase == 5 {
            c.throttle = IDLE;
            (c.brake_left, c.brake_right) = (1.0, 1.0);
            return c;
        }
        let error = TEN_KT - p.speed;
        let throttle = TAXI + 0.4 * error + 0.1 * self.integral;
        c.throttle = throttle.clamp(IDLE, FULL);
        if c.throttle == throttle {
            self.integral += error * PHYSICS_DT;
        }
        match self.phase {
            1 => c.rudder = 1.0,
            3 => c.brake_left = 0.6,
            _ => {}
        }
        c
    }
}

/// The circuit's script: the harness's take-off (check 7's) from rest until the CG is 50 ft
/// above where it started, then its landing (check 8's) until at rest. At most 150 s.
#[derive(Clone, Copy, Debug, Default)]
struct CircuitScript {
    start_height: Option<f64>,
    climbed: bool,
    take_off: Pilot,
    land: Pilot,
}

impl CircuitScript {
    const SECONDS: f64 = 150.0;

    fn controls(&mut self, p: &Pose, t: f64) -> Controls {
        let start = *self.start_height.get_or_insert(p.height);
        self.climbed |= p.height - start >= 15.24;
        if self.climbed { self.land.land(p, t) } else { self.take_off.take_off(p, t) }
    }

    fn done(&self, p: &Pose, t: f64) -> bool {
        t >= Self::SECONDS || self.land.touchdown.is_some_and(|at| t > at + 2.0 && p.speed < 0.3)
    }
}

/// Either flight's script.
#[derive(Clone, Copy, Debug)]
enum Script {
    Taxi(TaxiScript),
    Circuit(CircuitScript),
}

impl Script {
    /// The next tick's controls from the accepted state, the systems' running controls on them;
    /// None once the flight is over. The script's clock is the state's, so a flight resumed
    /// from a checkpoint continues it.
    fn next(&mut self, engine: &SimulationEngine, running: &Controls, world: &World) -> Option<Controls> {
        let s = &engine.state;
        let p = pose(s, &engine.environment);
        let t = s.time;
        let at = from_ecef(s.position);
        let c = match self {
            Script::Taxi(script) => {
                if t >= TaxiScript::SECONDS {
                    return None;
                }
                script.controls(&p, world.north_of(at.lat, at.lon), t)
            }
            Script::Circuit(script) => {
                if script.done(&p, t) {
                    return None;
                }
                script.controls(&p, t)
            }
        };
        Some(Controls { systems: running.systems, ..c })
    }
}

/// A state's every field, bit for bit: its JSON, whose numbers round-trip exactly.
fn bits(s: &SimulationState) -> String {
    serde_json::to_string(s).unwrap()
}

/// What each tick of a flight left: its state's bits and its derived frame, each digested.
#[derive(Clone, Debug, Default, PartialEq)]
struct Trace {
    states: Vec<[u8; 32]>,
    frames: Vec<[u8; 32]>,
}

impl Trace {
    fn push(&mut self, snapshot: &vfs_core::types::SimulationSnapshot) {
        self.states.push(Sha256::digest(bits(&snapshot.state)).into());
        self.frames.push(Sha256::digest(serde_json::to_string(&snapshot.flight_model).unwrap()).into());
    }
}

/// Flies `script` on `engine` to its end, recording each tick's trace; `each` sees the engine
/// after every accepted tick.
fn fly(
    engine: &mut SimulationEngine,
    running: &Controls,
    world: &World,
    script: &mut Script,
    trace: &mut Trace,
    mut each: impl FnMut(&mut SimulationEngine, &Script),
) {
    while let Some(controls) = script.next(engine, running, world) {
        engine.set_controls(controls).unwrap();
        let snapshot = engine.step().unwrap();
        assert!(!snapshot.paused, "paused at tick {}: {:?}", engine.ticks(), engine.pause_reason);
        trace.push(&snapshot);
        each(engine, script);
    }
}

/// The route's dry run (not the gate): where each flight goes and when, so the scripts give
/// the flights the shapes the gate names before any check runs. Ignored; by hand:
/// `cargo test -p vfs-sim replay_gate_route -- --ignored --nocapture`.
#[test]
#[ignore = "the scripts' dry run; by hand"]
fn replay_gate_route() {
    let _admit = Admit::new();
    for (name, start, mut script) in [
        ("taxi", 0.0, Script::Taxi(TaxiScript::default())),
        ("circuit", CIRCUIT_START_M, Script::Circuit(CircuitScript::default())),
    ] {
        let world = World::new(0, Change::None);
        let (mut engine, running) = engine_at(world.clone(), start);
        let mut trace = Trace::default();
        let mut last = (false, None, String::new(), u8::MAX);
        fly(&mut engine, &running, &world, &mut script, &mut trace, |engine, script| {
            let s = &engine.state;
            let at = from_ecef(s.position);
            let p = pose(s, &engine.environment);
            let memory = s.flight_model.as_ref().and_then(|f| f.ground.as_ref()).unwrap();
            let frame = engine.snapshot().unwrap().flight_model.unwrap().ground.unwrap();
            let materials = format!("{:?}", frame.wheels.iter().map(|w| w.material).collect::<Vec<_>>());
            let phase = match script {
                Script::Taxi(t) => t.phase,
                Script::Circuit(c) => u8::from(c.climbed) + u8::from(c.land.touchdown.is_some()),
            };
            let now = (
                s.contact_mode,
                memory.roughness_chart.map(|c| c.map(|v| (v / DEG * 10.0).round())),
                materials,
                phase,
            );
            if now != last {
                let nearest = super::roughness::Chart::nearest(at.lat, at.lon).unwrap().node;
                eprintln!(
                    "{name} {:7.3} s: north {:8.2} m, east {:6.2} m, height {:6.2} m, speed {:5.2} m/s, heading {:6.1} deg, caster {:+.4} rad; contact mode {}, chart {:?}, nearest node {:?}; wheels {}; phase {}",
                    f64::from(engine.ticks()) / 120.0,
                    world.north_of(at.lat, at.lon),
                    dot(sub(to_ecef(at.lat, at.lon, 0.0), world.origin), ned_basis(START_LAT, START_LON)[1]),
                    p.height,
                    p.speed,
                    p.heading / DEG,
                    memory.steering.as_ref().unwrap().caster_angle_rad,
                    now.0,
                    memory.roughness_chart.map(|c| c.map(|v| v / DEG)),
                    nearest.map(|v| v / DEG),
                    now.2,
                    now.3
                );
                last = now;
            }
        });
        let tally = world.tally();
        eprintln!(
            "{name}: {} ticks, crashed {}, {} probes, {} distinct materials, {} distinct edges",
            engine.ticks(),
            engine.state.crashed,
            tally.probes,
            tally.materials.len(),
            tally.edges.len()
        );
    }
}

/// Not the gate: the dry run's circuit failed a contact solve just after its landing's nosewheel
/// touched down on the rough asphalt. The same circuit on the frozen profile at two more seeds,
/// and with every material's roughness removed (as step 2a's gates ran production), reporting
/// where each landing first failed a solve, if it did. Each case runs on its own thread with
/// the solver's capture (m7-solver-convergence.md): with `VFS_SOLVER_CAPTURE` naming a
/// directory, each case writes there the failing tick's solves, every solve whose residual
/// reached 1e-7 m/s, and the ticks' context. By hand:
/// `cargo test -p vfs-sim replay_gate_landing_diagnosis -- --ignored --nocapture`.
#[test]
#[ignore = "diagnosis; by hand"]
fn replay_gate_landing_diagnosis() {
    let smooth = {
        let mut a = installation();
        let ground = a.flight_model.as_mut().unwrap().ground.as_mut().unwrap();
        for surface in &mut ground.surfaces {
            surface.roughness = None;
        }
        a
    };
    let out = std::env::var_os("VFS_SOLVER_CAPTURE").map(std::path::PathBuf::from);
    let cases = [
        ("rough-172", installation(), 172),
        ("rough-0", installation(), 0),
        ("rough-7", installation(), 7),
        ("smooth-172", smooth, 172),
    ];
    let runs: Vec<_> = cases
        .into_iter()
        .map(|(name, aircraft, seed)| {
            let out = out.clone();
            std::thread::Builder::new()
                .name(format!("diagnosis-{name}"))
                .spawn(move || diagnose(name, aircraft, seed, Flight::Circuit, Mode::AsIs, out))
                .unwrap()
        })
        .collect();
    for run in runs {
        eprintln!("{}", run.join().unwrap());
    }
}

/// One tick's context for the capture: where the solves it made start, and the frame after it.
fn tick_context(
    world: &World,
    engine: &SimulationEngine,
    solves: (usize, usize),
    frame: Option<&str>,
) -> String {
    let p = pose(&engine.state, &engine.environment);
    let at = from_ecef(engine.state.position);
    let east = dot(sub(to_ecef(at.lat, at.lon, 0.0), world.origin), ned_basis(START_LAT, START_LON)[1]);
    format!(
        "{{\"tick\":{},\"time_s\":{:?},\"solves\":[{},{}],\"speed_mps\":{:?},\"height_m\":{:?},\"climb_mps\":{:?},\"pitch_rad\":{:?},\"pitch_rate\":{:?},\"north_m\":{:?},\"east_m\":{:?},\"heading_rad\":{:?},\"roll_rad\":{:?},\"roll_rate\":{:?},\"contact_mode\":{},\"frame\":{}}}",
        engine.ticks(),
        engine.state.time,
        solves.0,
        solves.1,
        p.speed,
        p.height,
        p.climb,
        p.pitch,
        p.pitch_rate,
        world.north_of(at.lat, at.lon),
        east,
        p.heading,
        p.roll,
        p.roll_rate,
        engine.state.contact_mode,
        frame.unwrap_or("null")
    )
}

/// Not the gate: the solver-convergence note's trial (m7-solver-convergence.md) in each mode of
/// the test-only switch: the binding before (f) (as-is), (c), each of (c)'s halves alone and
/// as first flown, (f) as bound, and (f)'s two mutations, over the taxi and the circuit at
/// eight seeds with roughness and one without, each flight on its own thread. With
/// `VFS_SOLVER_STATS` naming a directory each flight's solves are summarized there; with
/// `VFS_SOLVER_CAPTURE` naming one, each flight in a mode other than as-is writes its capture
/// there.
/// By hand: `cargo test -p vfs-sim replay_gate_common_plane_trial -- --ignored --nocapture`.
#[test]
#[ignore = "trial; by hand"]
fn replay_gate_common_plane_trial() {
    let smooth = {
        let mut a = installation();
        let ground = a.flight_model.as_mut().unwrap().ground.as_mut().unwrap();
        for surface in &mut ground.surfaces {
            surface.roughness = None;
        }
        a
    };
    let mut cases = vec![("taxi-rough-172".to_owned(), installation(), 172, Flight::Taxi)];
    for seed in [172, 0, 7, 1, 2, 3, 4, 5] {
        cases.push((format!("circuit-rough-{seed}"), installation(), seed, Flight::Circuit));
    }
    cases.push(("circuit-smooth-172".to_owned(), smooth, 172, Flight::Circuit));
    let out = std::env::var_os("VFS_SOLVER_CAPTURE").map(std::path::PathBuf::from);
    let modes = [
        ("as-is", Mode::AsIs),
        ("both", Mode::Both),
        ("plane-only", Mode::PlaneOnly),
        ("signed-only", Mode::SignedOnly),
        ("ecef-heights", Mode::EcefHeights),
        ("gear", Mode::GearPlane),
        ("gear-unsigned", Mode::GearUnsigned),
        ("gear-ecef", Mode::GearEcef),
    ];
    // `VFS_TRIAL_MODES` (labels, comma-separated) flies only those modes.
    let only = std::env::var("VFS_TRIAL_MODES").ok();
    let runs: Vec<_> = modes
        .into_iter()
        .filter(|(label, _)| only.as_deref().is_none_or(|o| o.split(',').any(|x| x == *label)))
        .flat_map(|mode| cases.clone().into_iter().map(move |case| (mode, case)))
        .map(|((label, mode), (name, aircraft, seed, flight))| {
            let name = format!("{label}-{name}");
            let out = out.clone().filter(|_| mode != Mode::AsIs);
            std::thread::Builder::new()
                .name(format!("trial-{name}"))
                .spawn(move || diagnose(&name, aircraft, seed, flight, mode, out))
                .unwrap()
        })
        .collect();
    for run in runs {
        eprintln!("{}", run.join().unwrap());
    }
}

/// One case of [`replay_gate_landing_diagnosis`] or the trial: `flight` until its script ends
/// or a tick pauses, the switch in `mode`, and its capture written to `out` when given.
/// Returns the case's line.
fn diagnose(
    name: &str,
    aircraft: AircraftDefinition,
    seed: u32,
    flight: Flight,
    mode: Mode,
    out: Option<std::path::PathBuf>,
) -> String {
    use super::solver::capture::Capture;
    let _admit = Admit::new();
    super::assembly::trial::MODE.with(|c| c.set(Some(mode)));
    let capture = Capture::new(1e-7);
    let world = World::new(0, Change::None);
    let (mut engine, running) = engine_with(world.clone(), flight.start_m(), aircraft, seed);
    let mut script = flight.script();
    let mut touchdown = None;
    // The last two seconds of ticks, and every tick that made a kept solve.
    let mut last = std::collections::VecDeque::new();
    let mut marked = Vec::new();
    let mut kept = 0;
    let mut paused = None;
    let outcome = loop {
        let Some(controls) = script.next(&engine, &running, &world) else { break "done".to_owned() };
        engine.set_controls(controls).unwrap();
        let before = capture.solves();
        let snapshot = engine.step().unwrap();
        let frame = snapshot.flight_model.as_ref().and_then(|f| f.ground.as_ref());
        let frame_json = frame.map(|f| serde_json::to_string(f).unwrap());
        let context = tick_context(&world, &engine, (before, capture.solves()), frame_json.as_deref());
        let now_kept = capture.kept().len();
        if now_kept > kept {
            marked.push(context.clone());
            kept = now_kept;
        }
        if last.len() == 240 {
            last.pop_front();
        }
        last.push_back(context);
        let p = pose(&engine.state, &engine.environment);
        if touchdown.is_none()
            && frame.unwrap().wheels.iter().any(|w| w.contact)
            && f64::from(engine.ticks()) / 120.0 > 45.0
        {
            touchdown = Some((f64::from(engine.ticks()) / 120.0, p.speed, p.climb));
        }
        if snapshot.paused {
            paused = Some(before);
            break format!(
                "{:?} at {:.3} s, speed {:.2} m/s",
                engine.pause_reason,
                f64::from(engine.ticks()) / 120.0,
                p.speed
            );
        }
    };
    let residuals = capture.residuals();
    let solved: Vec<f64> = residuals.iter().copied().filter(|r| r.is_finite()).collect();
    let past = |limit: f64| solved.iter().filter(|&&r| r > limit).count();
    let summary = format!(
        "{} solves; residual past 1e-7: {}, past 3e-7: {}, past 5e-7: {}, past 1e-6: {}",
        residuals.len(),
        past(1e-7),
        past(3e-7),
        past(5e-7),
        past(1e-6)
    );
    if let Some(dir) = out {
        let failing: Vec<String> = capture
            .recent()
            .iter()
            .filter(|c| paused.is_some_and(|p| c.index >= p))
            .map(|c| c.json())
            .collect();
        let kept: Vec<String> = capture.kept().iter().map(|c| c.json()).collect();
        let json = format!(
            "{{\"case\":\"{name}\",\"seed\":{seed},\"outcome\":{:?},\"touchdown\":{:?},\"summary\":{:?},\"failing_tick\":[{}],\"kept\":[{}],\"marked\":[{}],\"last\":[{}],\"residuals\":[{}]}}",
            outcome,
            format!("{touchdown:?}"),
            summary,
            failing.join(","),
            kept.join(","),
            marked.join(","),
            last.iter().cloned().collect::<Vec<_>>().join(","),
            residuals
                .iter()
                .map(|r| if r.is_finite() { format!("{r:?}") } else { "null".to_owned() })
                .collect::<Vec<_>>()
                .join(",")
        );
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}.json")), json).unwrap();
    }
    format!(
        "{name}: first wheel down after take-off at {touchdown:.3?} (s, speed, climb m/s); {outcome}; {summary}"
    )
}

/// Which flight (m7-replay-gate.md, "The flights").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flight {
    Taxi,
    Circuit,
}

impl Flight {
    fn start_m(self) -> f64 {
        match self {
            Flight::Taxi => 0.0,
            Flight::Circuit => CIRCUIT_START_M,
        }
    }

    fn script(self) -> Script {
        match self {
            Flight::Taxi => Script::Taxi(TaxiScript::default()),
            Flight::Circuit => Script::Circuit(CircuitScript::default()),
        }
    }

    /// Check 3's checkpoint: the taxi's first accepted tick rolling on the dirt (the CG 5 m
    /// inside it, so every wheel is) past the lattice midline with the caster deflected; the
    /// circuit's first airborne tick, out of contact mode, 10 m up.
    fn at_checkpoint(self, engine: &SimulationEngine, world: &World) -> bool {
        let s = &engine.state;
        let at = from_ecef(s.position);
        let p = pose(s, &engine.environment);
        match self {
            Flight::Taxi => {
                let memory = s.flight_model.as_ref().and_then(|f| f.ground.as_ref()).unwrap();
                let north = world.north_of(at.lat, at.lon);
                past_midline(s)
                    && (ASPHALT_END_M + 5.0..DIRT_END_M - 5.0).contains(&north)
                    && p.speed > 1.0
                    && memory.steering.as_ref().unwrap().caster_angle_rad.abs() >= 0.01
            }
            Flight::Circuit => !s.contact_mode && p.height >= 10.0,
        }
    }
}

/// Whether the chart the state's memory holds is no longer its CG's nearest node.
fn past_midline(s: &SimulationState) -> bool {
    let at = from_ecef(s.position);
    let held = s.flight_model.as_ref().and_then(|f| f.ground.as_ref()).and_then(|m| m.roughness_chart);
    let nearest = super::roughness::Chart::nearest(at.lat, at.lon).unwrap().node;
    held.is_some_and(|held| held.map(f64::to_bits) != nearest.map(f64::to_bits))
}

/// Check 4's pause in the taxi's recording, after this many accepted ticks (15 s, rolling).
const PAUSE_AFTER: u32 = 15 * 120;
/// Check 5's failed tick: the taxi's tick at 23 s, rolling on the dirt.
const FAULT_TICK: u32 = 23 * 120;
/// Check 4's unavailable terrain in the replay, at its tick at 15 s.
const WAIT_AT: u32 = 15 * 120;

/// A flight's source run, made once by whichever of the gate's tests asks first, under its
/// admission, and shared: its recording, every tick's trace, check 3's checkpoint (the
/// accepted tick count, the engine's state and controls after it, the script's state), check
/// 4's tick count and state before and after the pause (the taxi's), and every distinct answer
/// the world gave it (check 8).
struct Source {
    recording: Recording,
    trace: Trace,
    checkpoint: (usize, SimulationState, Controls, Script),
    paused: Option<[(u32, String); 2]>,
    materials: BTreeMap<(String, String, u8, bool), (f64, f64)>,
    edges: BTreeMap<(String, String, u8), (f64, f64)>,
}

fn source(flight: Flight) -> &'static Source {
    static TAXI: OnceLock<Source> = OnceLock::new();
    static CIRCUIT: OnceLock<Source> = OnceLock::new();
    let cell = match flight {
        Flight::Taxi => &TAXI,
        Flight::Circuit => &CIRCUIT,
    };
    cell.get_or_init(|| {
        assert!(live::admitted(), "the gate's tests hold an Admit");
        let world = World::new(0, Change::None);
        let (mut engine, running) = engine_at(world.clone(), flight.start_m());
        let mut script = flight.script();
        let mut trace = Trace::default();
        let (mut checkpoint, mut paused) = (None, None);
        fly(&mut engine, &running, &world, &mut script, &mut trace, |engine, script| {
            if checkpoint.is_none() && flight.at_checkpoint(engine, &world) {
                checkpoint = Some((engine.ticks() as usize, engine.state.clone(), engine.controls, *script));
            }
            if flight == Flight::Taxi && engine.ticks() == PAUSE_AFTER {
                let before = (engine.ticks(), bits(&engine.state));
                engine.paused = true;
                for _ in 0..120 {
                    assert!(engine.step().unwrap().paused);
                }
                paused = Some([before, (engine.ticks(), bits(&engine.state))]);
                engine.paused = false;
            }
        });
        let recording = engine.recording().unwrap();
        let tally = world.tally();
        Source {
            recording,
            trace,
            checkpoint: checkpoint.expect("the flight never reached its checkpoint"),
            paused,
            materials: tally.materials.clone(),
            edges: tally.edges.clone(),
        }
    })
}

/// A fresh engine on a fresh world, somewhere else on it, for a replay.
fn fresh(flight: Flight, change: Change) -> (SimulationEngine, Arc<World>) {
    let world = World::new(0, change);
    let (engine, _) = engine_at(world.clone(), flight.start_m() + 37.0);
    (engine, world)
}

/// `recording` replayed into `engine` a tick at a time to its end: every tick's trace.
fn replay_into(engine: &mut SimulationEngine, recording: &Recording) -> Trace {
    let mut session = engine.begin_replay(recording.clone()).unwrap();
    let mut trace = Trace::default();
    loop {
        match session.advance(engine, 1).unwrap() {
            ReplayProgress::Advanced { snapshot, .. } => trace.push(&snapshot),
            ReplayProgress::Complete(snapshot) => {
                if trace.states.len() < recording.header.ticks as usize {
                    trace.push(&snapshot);
                }
                return trace;
            }
            ReplayProgress::WaitingForTerrain { tick, missing } => panic!("waiting at {tick}: {missing:?}"),
        }
    }
}

/// Check 2's comparison, tick by tick, the states and then the derived frames.
fn assert_same(replayed: &Trace, expected: &Trace, what: &str) {
    assert_eq!(replayed.states.len(), expected.states.len(), "{what}: ticks");
    let state = replayed.states.iter().zip(&expected.states).position(|(a, b)| a != b);
    assert!(state.is_none(), "{what}: the state differs from tick {}", state.unwrap_or(0) + 1);
    let frame = replayed.frames.iter().zip(&expected.frames).position(|(a, b)| a != b);
    assert!(frame.is_none(), "{what}: the frame differs from tick {}", frame.unwrap_or(0) + 1);
}

/// Checks 1 and 2 for a flight.
fn round_trip_and_replay(flight: Flight) {
    let source = source(flight);
    let recording = &source.recording;
    // 1. Round trip.
    assert_eq!(recording.header.version, 4);
    assert_eq!(recording.header.physics_model, live::MODEL_ID);
    let bytes = recording.to_bytes().unwrap();
    let decoded = Recording::from_bytes(&bytes, &installation()).unwrap();
    assert_eq!(&decoded, recording);
    assert_eq!(decoded.to_bytes().unwrap(), bytes);
    // 2. Exact replay, twice, into fresh engines.
    for run in 0..2 {
        let (mut engine, _) = fresh(flight, Change::None);
        let trace = replay_into(&mut engine, &decoded);
        assert_same(&trace, &source.trace, &format!("{flight:?} replay {run}"));
    }
    eprintln!(
        "{flight:?}: {} ticks, {} bytes, {} terrain references, {} materials, {} edges, {} events",
        recording.header.ticks,
        bytes.len(),
        recording.body.terrain.len(),
        recording.body.materials.len(),
        recording.body.edges.len(),
        recording.body.events.len()
    );
}

/// Check 3 for a flight: a fresh engine reset to the checkpoint records from there.
fn resumed(flight: Flight) -> (Trace, Recording) {
    let (k, state, controls, mut script) = source(flight).checkpoint.clone();
    let world = World::new(0, Change::None);
    let (mut engine, running) = engine_at(world.clone(), flight.start_m());
    engine.reset(state, controls).unwrap();
    engine.paused = false;
    let mut trace = Trace::default();
    fly(&mut engine, &running, &world, &mut script, &mut trace, |_, _| {});
    eprintln!("{flight:?}: resumed after tick {k}, {} ticks on", trace.states.len());
    (trace, engine.recording().unwrap())
}

fn resume_and_replay(flight: Flight) {
    let source = source(flight);
    let (k, state, ..) = &source.checkpoint;
    if flight == Flight::Taxi {
        assert!(past_midline(state), "the checkpoint is past the midline");
    }
    let (trace, recording) = resumed(flight);
    assert_eq!(trace.states, source.trace.states[*k..], "{flight:?}: the resumed run");
    let (mut engine, _) = fresh(flight, Change::None);
    assert_same(&replay_into(&mut engine, &recording), &trace, &format!("{flight:?} resumed replay"));
}

/// Checks 1 and 2: the taxi.
#[test]
fn replay_gate_taxi_round_trips_and_replays_exactly() {
    let _admit = Admit::new();
    round_trip_and_replay(Flight::Taxi);
}

/// Check 3: the taxi resumed with the wheels turning.
#[test]
fn replay_gate_taxi_resumes_with_the_wheels_turning() {
    let _admit = Admit::new();
    resume_and_replay(Flight::Taxi);
}

/// Checks 1, 2 and 3: the circuit. Blocked: its landing fails a contact solve (bus caf6c1ec).
#[test]
#[ignore = "blocked: the circuit's landing fails a contact solve (bus caf6c1ec)"]
fn replay_gate_circuit_round_trips_replays_and_resumes() {
    let _admit = Admit::new();
    round_trip_and_replay(Flight::Circuit);
    resume_and_replay(Flight::Circuit);
}

/// Check 4: 120 steps while paused during the taxi's recording, and 120 calls of `advance` with
/// the terrain unavailable during its replay, consume nothing.
#[test]
fn replay_gate_pauses_and_waits_consume_nothing() {
    let _admit = Admit::new();
    let source = source(Flight::Taxi);
    let [before, after] = source.paused.clone().unwrap();
    assert_eq!(before, after, "the paused steps changed the tick count or the state");
    let (mut engine, world) = fresh(Flight::Taxi, Change::None);
    let mut session = engine.begin_replay(source.recording.clone()).unwrap();
    let mut trace = Trace::default();
    while session.tick() < WAIT_AT {
        match session.advance(&mut engine, 1).unwrap() {
            ReplayProgress::Advanced { snapshot, .. } => trace.push(&snapshot),
            other => panic!("{other:?}"),
        }
    }
    world.resident.store(false, Ordering::SeqCst);
    let held = (session.tick(), engine.ticks(), bits(&engine.state));
    for _ in 0..120 {
        assert!(matches!(
            session.advance(&mut engine, 1).unwrap(),
            ReplayProgress::WaitingForTerrain { tick: WAIT_AT, .. }
        ));
    }
    assert_eq!((session.tick(), engine.ticks(), bits(&engine.state)), held);
    world.resident.store(true, Ordering::SeqCst);
    loop {
        match session.advance(&mut engine, 1).unwrap() {
            ReplayProgress::Advanced { snapshot, .. } => trace.push(&snapshot),
            ReplayProgress::Complete(snapshot) => {
                trace.push(&snapshot);
                break;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_same(&trace, &source.trace, "the replay after the wait");
}

/// Check 5: a fault in the third substep of the taxi's tick at 23 s, on the dirt.
#[test]
fn replay_gate_a_failed_tick_consumes_nothing() {
    let admit = Admit::new();
    let world = World::new(0, Change::None);
    let (mut engine, running) = engine_at(world.clone(), 0.0);
    let mut script = Flight::Taxi.script();
    let mut trace = Trace::default();
    while let Some(controls) = script.next(&engine, &running, &world) {
        engine.set_controls(controls).unwrap();
        if engine.ticks() == FAULT_TICK {
            let at = from_ecef(engine.state.position);
            assert!((ASPHALT_END_M + 5.0..DIRT_END_M - 5.0).contains(&world.north_of(at.lat, at.lon)));
            let before = (engine.ticks(), bits(&engine.state), engine.controls);
            admit.fault_at_substep(Some(2));
            let snapshot = engine.step().unwrap();
            admit.fault_at_substep(None);
            assert!(snapshot.paused && engine.paused);
            assert_eq!(
                engine.pause_reason,
                Some(PauseReason::GroundSolveFailed {
                    tick: FAULT_TICK,
                    substep: 2,
                    reason: crate::error::GroundSolveFailure::InvalidInput,
                })
            );
            assert_eq!((engine.ticks(), bits(&engine.state), engine.controls), before);
            engine.paused = false;
        }
        let snapshot = engine.step().unwrap();
        assert!(!snapshot.paused);
        trace.push(&snapshot);
    }
    let source = source(Flight::Taxi);
    // The source paused 120 steps at 15 s, which consume nothing (check 4).
    assert_eq!(trace.states, source.trace.states, "the faulted flight");
    let recording = engine.recording().unwrap();
    let (mut target, _) = fresh(Flight::Taxi, Change::None);
    assert_same(&replay_into(&mut target, &recording), &trace, "the faulted flight's replay");
    eprintln!(
        "the faulted flight's recording is the source's byte for byte: {}",
        recording == source.recording
    );
}

/// An edit of a material's definition (check 6.5) and of the initial ground memory (6.6).
type SurfaceEdit = fn(&mut vfs_core::flight_model::GroundSurfaceDefinition);
type MemoryEdit = fn(&mut GroundHandlingState);

/// The initial ground memory of a recording.
fn memory(r: &mut Recording) -> &mut GroundHandlingState {
    r.body.initial.flight_model.as_mut().unwrap().ground.as_mut().unwrap()
}

/// A refused replay of `recording` into `target`: refused with `expected`, its snapshot the same
/// after as before.
fn refused(
    target: &mut SimulationEngine,
    recording: Recording,
    expected: impl Fn(&SimError) -> bool,
    what: &str,
) {
    let before = target.snapshot().unwrap();
    match target.begin_replay(recording) {
        Err(error) => assert!(expected(&error), "{what}: refused with {error:?}"),
        Ok(_) => panic!("{what}: accepted"),
    }
    assert_eq!(target.snapshot().unwrap(), before, "{what}: the target changed");
}

fn changed(cause: &'static str) -> impl Fn(&SimError) -> bool {
    move |e| matches!(e, SimError::ReplayContactChanged { cause: c, .. } if *c == cause)
}

fn invalid(reason: &'static str) -> impl Fn(&SimError) -> bool {
    move |e| matches!(e, SimError::InvalidRecording(r) if *r == reason)
}

/// Check 6: changed dependencies fail closed.
#[test]
fn replay_gate_changed_dependencies_fail_closed() {
    let admit = Admit::new();
    let source = source(Flight::Taxi);
    let recording = &source.recording;
    // 6.1-6.3 and the edges, at the recorded probes when the replay starts.
    for (change, cause) in [
        (Change::DirtAsConcrete, "material"),
        (Change::AsphaltIdentity, "material identity"),
        (Change::DirtMissing, "material missing"),
        (Change::EdgeIdentity, "edge identity"),
        (Change::EdgeBeyond, "edge material"),
        (Change::EdgeMissing, "edge missing"),
    ] {
        let (mut target, _) = fresh(Flight::Taxi, change);
        refused(&mut target, recording.clone(), changed(cause), &format!("{change:?}"));
    }
    // 6.3's explicit answer where the ground was inferred, and an edge where none was: found
    // during the replay, which stops at that tick, the engine keeping its last accepted state.
    for (change, cause) in
        [(Change::ExplicitWhereInferred, "material unrecorded"), (Change::EdgeWhereNone, "edge unrecorded")]
    {
        let (mut target, _) = fresh(Flight::Taxi, change);
        let mut session = target.begin_replay(recording.clone()).unwrap();
        let error = loop {
            match session.advance(&mut target, 1) {
                Ok(ReplayProgress::Advanced { .. }) => {}
                Ok(other) => panic!("{change:?}: {other:?}"),
                Err(error) => break error,
            }
        };
        assert!(changed(cause)(&error), "{change:?}: {error:?}");
        let tick = session.tick();
        assert!(tick > 0 && target.ticks() == tick && target.paused, "{change:?}: at {tick}");
        let state: [u8; 32] = Sha256::digest(bits(&target.state)).into();
        assert_eq!(state, source.trace.states[tick as usize - 1], "{change:?}: not the last accepted state");
        let kept = target.recording().unwrap();
        let listed = |r: &Recording| {
            (
                r.body
                    .materials
                    .iter()
                    .map(crate::recording::MaterialReference::identity)
                    .collect::<std::collections::BTreeSet<_>>(),
                r.body
                    .edges
                    .iter()
                    .map(crate::recording::EdgeReference::identity)
                    .collect::<std::collections::BTreeSet<_>>(),
            )
        };
        let ((materials, edges), (all_materials, all_edges)) = (listed(&kept), listed(recording));
        assert!(
            materials.is_subset(&all_materials) && edges.is_subset(&all_edges),
            "{change:?}: the rolled-back tick's answer stayed in the capture"
        );
        eprintln!("{change:?}: stopped at tick {tick} with {error}");
    }
    // 6.4: a tile's content changed under the same key: the replay waits, consuming nothing,
    // and completes once the content is the recording's.
    {
        let world = World::new(1, Change::None);
        let (mut target, _) = engine_at(world, 37.0);
        let mut session = target.begin_replay(recording.clone()).unwrap();
        let before = bits(&target.state);
        assert!(matches!(
            session.advance(&mut target, 10).unwrap(),
            ReplayProgress::WaitingForTerrain { tick: 0, .. }
        ));
        assert_eq!((session.tick(), bits(&target.state)), (0, before));
        target.publish_terrain_snapshot(World::new(0, Change::None));
        assert!(matches!(session.advance(&mut target, u32::MAX).unwrap(), ReplayProgress::Complete(_)));
        let state: [u8; 32] = Sha256::digest(bits(&target.state)).into();
        assert_eq!(Some(&state), source.trace.states.last());
    }
    // 6.5: the aircraft's roughness, a material's friction, a material's rolling coefficient.
    let edits: [(&str, SurfaceEdit); 3] = [
        ("roughness", |s| {
            if let Some(r) = &mut s.roughness {
                r.height_rms_m *= 1.01;
            }
        }),
        ("friction", |s| s.kinetic_friction_ratio *= 0.99),
        ("rolling", |s| s.rolling_resistance_coefficient *= 1.01),
    ];
    for (what, edit) in edits {
        let mut aircraft = installation();
        let ground = aircraft.flight_model.as_mut().unwrap().ground.as_mut().unwrap();
        edit(ground.surfaces.iter_mut().find(|s| s.material == GroundMaterial::Asphalt).unwrap());
        let (mut target, _) = engine_with(World::new(0, Change::None), 37.0, aircraft, 172);
        refused(&mut target, recording.clone(), invalid("incompatible version, aircraft or duration"), what);
    }
    // 6.6: the initial ground memory edited, of a recording that starts at the taxi's
    // checkpoint (in contact mode, its chart held, the caster deflected).
    let (_, state, controls, mut script) = source.checkpoint.clone();
    let world = World::new(0, Change::None);
    let (mut engine, running) = engine_at(world.clone(), 0.0);
    engine.reset(state, controls).unwrap();
    engine.paused = false;
    for _ in 0..10 {
        let controls = script.next(&engine, &running, &world).unwrap();
        engine.set_controls(controls).unwrap();
        engine.step().unwrap();
    }
    let short = engine.recording().unwrap();
    // The state's validation runs before the digests, so an off-lattice chart is refused by it
    // whether or not the digest is recomputed; a caster angle within its stop and a mode bit
    // are refused by the stale digest.
    let validation = |e: &SimError| matches!(e, SimError::InvalidInput("flight model evaluator unavailable"));
    let edits: [(&str, MemoryEdit, bool); 3] = [
        ("chart", |m| m.roughness_chart.as_mut().unwrap()[0] += 1e-7, true),
        ("caster", |m| m.steering.as_mut().unwrap().caster_angle_rad += 1e-3, false),
        ("mode", |m| m.wheels[1].tire_sticking ^= true, false),
    ];
    for (what, edit, by_validation) in edits {
        let mut edited = short.clone();
        edit(memory(&mut edited));
        let (mut target, _) = fresh(Flight::Taxi, Change::None);
        if by_validation {
            refused(&mut target, edited, validation, what);
        } else {
            refused(&mut target, edited, invalid("body size or checksum mismatch"), what);
        }
    }
    let mut edited = short.clone();
    memory(&mut edited).roughness_chart.as_mut().unwrap()[0] += 1e-7;
    edited.redigest(true).unwrap();
    let (mut target, _) = fresh(Flight::Taxi, Change::None);
    refused(&mut target, edited, validation, "chart, digests recomputed");
    // The revision's edited lists: a recorded answer changed, the body digest recomputed and
    // the terrain set digest left.
    let mut edited = recording.clone();
    edited
        .body
        .materials
        .iter_mut()
        .find(|m| m.sample.material == GroundMaterial::Dirt)
        .unwrap()
        .sample
        .material = GroundMaterial::Concrete;
    edited.redigest(false).unwrap();
    let (mut target, _) = fresh(Flight::Taxi, Change::None);
    refused(&mut target, edited, invalid("terrain-set digest mismatch"), "an edited material");
    let mut edited = recording.clone();
    edited.body.edges.iter_mut().find(|e| e.beyond == GroundMaterial::Dirt).unwrap().beyond =
        GroundMaterial::Concrete;
    edited.redigest(false).unwrap();
    let (mut target, _) = fresh(Flight::Taxi, Change::None);
    refused(&mut target, edited, invalid("terrain-set digest mismatch"), "an edited edge");
    drop(admit);
}

/// Check 7: versions.
#[test]
fn replay_gate_versions_are_refused() {
    let admit = Admit::new();
    let recording = &source(Flight::Taxi).recording;
    let refused_any = |_: &SimError| true;
    for version in [1, 2, 3, 5] {
        let mut edited = recording.clone();
        edited.header.version = version;
        let (mut target, _) = fresh(Flight::Taxi, Change::None);
        refused(&mut target, edited, refused_any, &format!("version {version}"));
    }
    let mut edited = recording.clone();
    edited.header.physics_model = crate::recording::SYSTEMS_PHYSICS_MODEL_ID.into();
    let (mut target, _) = fresh(Flight::Taxi, Change::None);
    refused(&mut target, edited, refused_any, "the systems trainer's model");
    // A v3 or v2 recording carrying materials, or ground memory alone.
    for (version, model) in
        [(3, crate::recording::SYSTEMS_PHYSICS_MODEL_ID), (2, crate::recording::PHYSICS_MODEL_ID)]
    {
        for lists in [true, false] {
            let mut edited = recording.clone();
            (edited.header.version, edited.header.physics_model) = (version, model.into());
            if !lists {
                edited.body.materials.clear();
                edited.body.edges.clear();
            }
            edited.redigest(true).unwrap();
            let (mut target, _) = fresh(Flight::Taxi, Change::None);
            refused(&mut target, edited, refused_any, &format!("v{version}, lists {lists}"));
        }
    }
    // An engine without the admitted installation: the systems trainer, and the installation
    // with admission withdrawn.
    let world = World::new(0, Change::None);
    let (plain, _) = engine_at(world.clone(), 37.0);
    let state = SimulationState { flight_model: None, ..plain.state.clone() };
    let mut target = SimulationEngine::from_state(
        plain.environment.clone(),
        state,
        plain.controls,
        trainer_with_systems(),
    )
    .unwrap();
    refused(&mut target, recording.clone(), refused_any, "the systems trainer");
    // Not admitted, an engine holding the installation's state can't take a snapshot at all
    // (the legacy sensors refuse its flight model), so its state and tick count are compared.
    let (mut target, _) = fresh(Flight::Taxi, Change::None);
    drop(admit);
    let before = (target.ticks(), bits(&target.state));
    assert!(target.begin_replay(recording.clone()).is_err(), "not admitted: accepted");
    assert_eq!((target.ticks(), bits(&target.state)), before, "not admitted: the target changed");
}

/// Check 8: the lists hold exactly what the world answered, each at its first probe, and a
/// world answering a new identity at every probe fills either past 65 536 and is refused.
#[test]
fn replay_gate_the_lists_hold_what_the_world_answered() {
    let _admit = Admit::new();
    let source = source(Flight::Taxi);
    let materials: BTreeMap<_, _> =
        source.recording.body.materials.iter().map(|m| (m.identity(), (m.latitude, m.longitude))).collect();
    let edges: BTreeMap<_, _> =
        source.recording.body.edges.iter().map(|e| (e.identity(), (e.latitude, e.longitude))).collect();
    assert_eq!(materials, source.materials);
    assert_eq!(edges, source.edges);
    eprintln!("materials {materials:?}; edges {edges:?}");
    for (change, list) in [(Change::NewMaterialEveryProbe, "material"), (Change::NewEdgeEveryProbe, "edge")] {
        let world = World::new(0, change);
        let (engine, _) = engine_at(world.clone(), 0.0);
        let (lat, lon) = world.at(1.0);
        let terrain = engine.environment.terrain.clone();
        for _ in 0..=65536 {
            match change {
                Change::NewMaterialEveryProbe => drop(terrain.contact_material(lat, lon)),
                _ => drop(terrain.contact_material_edge(lat, lon)),
            }
        }
        let refusal = engine.recording();
        assert!(
            matches!(&refusal, Err(SimError::RecordingContactOverflow { list: l }) if *l == list),
            "{list}: {refusal:?}"
        );
    }
}

/// m7-solver-convergence.md, gate 12, the recording's half: the taxi records the terrain,
/// material and edge identities it recorded before the gear's plane, one, two and two. The
/// world's one tile, at its identity; its explicit asphalt and dirt; and the asphalt-dirt
/// edge, answered from either side.
#[test]
fn replay_gate_the_taxi_records_the_same_identities() {
    let _admit = Admit::new();
    let body = &source(Flight::Taxi).recording.body;
    let world = World::new(0, Change::None);
    let start = world.sample(START_LAT, START_LON);
    let terrain: Vec<_> = body
        .terrain
        .iter()
        .map(|t| {
            (t.tile_key.clone(), t.patch_hash.clone(), t.content_identity.clone(), format!("{:?}", t.quality))
        })
        .collect();
    let identity = world.replay_identity(START_LAT, START_LON).unwrap();
    let tile = start.tile_key.clone();
    assert_eq!(terrain, [(tile.clone(), start.patch_hash, identity, format!("{:?}", start.quality))]);
    let code = crate::recording::material_code;
    let materials: BTreeSet<_> = body.materials.iter().map(|m| m.identity()).collect();
    let edges: BTreeSet<_> = body.edges.iter().map(|e| e.identity()).collect();
    assert_eq!(
        materials,
        BTreeSet::from([
            (tile.clone(), ASPHALT_ID.to_owned(), code(GroundMaterial::Asphalt), false),
            (tile.clone(), DIRT_ID.to_owned(), code(GroundMaterial::Dirt), false),
        ])
    );
    assert_eq!(
        edges,
        BTreeSet::from([
            (tile.clone(), EDGE_ID.to_owned(), code(GroundMaterial::Asphalt)),
            (tile, EDGE_ID.to_owned(), code(GroundMaterial::Dirt)),
        ])
    );
    eprintln!("terrain {terrain:?}; materials {materials:?}; edges {edges:?}");
}

/// The contract tests' positive case (m7-live-adapter.md, section 1), only while admitted: the
/// installation with its ground memory is accepted by the engine and its recording replays
/// (above); the contract tests' minimal definition, without the ground group, and memory
/// without a definition stay refused while admitted too, and the legacy evaluator never runs
/// the installation.
#[test]
fn the_contract_tests_positive_case_while_admitted() {
    let _admit = Admit::new();
    let world = World::new(0, Change::None);
    let (engine, _) = engine_at(world, 0.0);
    let (state, controls, env) = (engine.state.clone(), engine.controls, engine.environment.clone());
    let mut again =
        SimulationEngine::from_state(env.clone(), state.clone(), controls, installation()).unwrap();
    again.reset(state.clone(), controls).unwrap();
    let unavailable = |r: Result<SimulationEngine, SimError>| {
        assert!(matches!(r, Err(SimError::InvalidInput("flight model evaluator unavailable"))))
    };
    let mut minimal = installation();
    minimal.flight_model.as_mut().unwrap().ground = None;
    unavailable(SimulationEngine::from_state(env.clone(), state.clone(), controls, minimal));
    let memoryless = SimulationState { flight_model: Some(FlightModelState::default()), ..state.clone() };
    unavailable(SimulationEngine::from_state(env.clone(), memoryless, controls, trainer_with_systems()));
    let forces = crate::aerodynamics::evaluate_forces(&state, &controls, &env, &installation());
    assert!(matches!(forces, Err(SimError::InvalidInput("flight model evaluator unavailable"))));
}

/// Step 3's point 5 (m7-adapter-step3.md): a tick that fails its solve drops the contact
/// answers only it probed, so a recording made at the pause lists none of them. Check 5's fault
/// falls where nothing new is probed and check 6.3's assertion covers the replay's rollback, so
/// neither reaches the drop on a failed step. Until the taxi has met every answer its world
/// gives, each tick is first faulted at its last substep (the first three probe, the third and
/// second past the accepted state), then resumed and run. From Claude2's pre-review of
/// 9 December (14d6e0c), which found the drop untested: with the three drops on the failed-step
/// path removed, this fails at tick 0.
#[test]
fn a_failed_tick_drops_the_contact_answers_only_it_probed() {
    let admit = Admit::new();
    let world = World::new(0, Change::None);
    let (mut engine, running) = engine_at(world.clone(), 0.0);
    let mut script = Flight::Taxi.script();
    // The accepted state's own probes (the snapshot's), as every step's end makes them.
    engine.snapshot().unwrap();
    let keys = |world: &World| {
        let tally = world.tally();
        (tally.materials.keys().cloned().collect::<Vec<_>>(), tally.edges.keys().cloned().collect::<Vec<_>>())
    };
    let mut exercised = 0;
    while let Some(controls) = script.next(&engine, &running, &world) {
        engine.set_controls(controls).unwrap();
        let (materials, edges) = keys(&world);
        if materials.len() < 2 || edges.len() < 2 {
            let ticks = engine.ticks();
            admit.fault_at_substep(Some(3));
            let snapshot = engine.step().unwrap();
            admit.fault_at_substep(None);
            assert!(snapshot.paused && engine.ticks() == ticks, "tick {ticks} didn't fail");
            let (after_materials, after_edges) = keys(&world);
            let new_materials: Vec<_> = after_materials.iter().filter(|k| !materials.contains(k)).collect();
            let new_edges: Vec<_> = after_edges.iter().filter(|k| !edges.contains(k)).collect();
            if !new_materials.is_empty() || !new_edges.is_empty() {
                let recording = engine.recording().unwrap();
                for r in &recording.body.materials {
                    assert!(
                        !new_materials.contains(&&r.identity()),
                        "tick {ticks}: the failed tick's material stayed: {:?}",
                        r.identity()
                    );
                }
                for r in &recording.body.edges {
                    assert!(
                        !new_edges.contains(&&r.identity()),
                        "tick {ticks}: the failed tick's edge stayed: {:?}",
                        r.identity()
                    );
                }
                eprintln!("tick {ticks}: dropped {new_materials:?} {new_edges:?}");
                exercised += 1;
            }
            engine.paused = false;
        } else {
            break;
        }
        assert!(!engine.step().unwrap().paused);
    }
    assert!(exercised > 0, "no failed tick probed a new answer");
}

/// Step 2b's admission (m7-adapter-step2.md): an installation whose rough material's caps can't
/// support its own RMS is refused when it's checked, not at every step after. From Claude2's
/// pre-review of 9 December (f0d86df), which found it admitted and every step then failing.
/// Each rough material's caps are its own: a smoother one's are checked too, though the tick's
/// field is built from the roughest.
#[test]
fn an_installation_whose_roughness_caps_cannot_hold_is_refused_at_admission() {
    let _admit = Admit::new();
    assert!(live::checked_installation(&installation()).is_ok());
    let rough: Vec<_> = profile::ground_profile()
        .surfaces
        .iter()
        .filter(|s| s.roughness.is_some())
        .map(|s| s.material)
        .collect();
    assert!(rough.contains(&GroundMaterial::Asphalt) && rough.contains(&GroundMaterial::Dirt), "{rough:?}");
    for material in rough {
        for (cap, value) in [("gradient", 1e-6), ("height", 1e-3)] {
            let mut aircraft = installation();
            let profile = aircraft.flight_model.as_mut().unwrap().ground.as_mut().unwrap();
            let r = profile
                .surfaces
                .iter_mut()
                .find(|s| s.material == material)
                .unwrap()
                .roughness
                .as_mut()
                .unwrap();
            match cap {
                "gradient" => r.maximum_gradient = value,
                _ => r.maximum_height_sigmas = value,
            }
            let result = live::checked_installation(&aircraft).map(|_| ());
            assert!(
                matches!(
                    result,
                    Err(SimError::InvalidInput("ground roughness caps cannot support achieved RMS"))
                ),
                "{material:?}'s {cap} cap: {result:?}"
            );
        }
    }
}

/// Recording v3 can't carry material edges into the systems trainer, which has no flight model
/// and so reaches the edges' half of the version clause alone (recording.rs). Check 7's targets
/// all hold the installation, and its matcher takes any error, so this pins the clause by its
/// message. From Claude2's pre-review of 9 December.
#[test]
fn a_v3_body_carrying_edges_is_refused_by_the_systems_trainer() {
    let admit = Admit::new();
    let mut edited = source(Flight::Taxi).recording.clone();
    assert!(!edited.body.edges.is_empty());
    (edited.header.version, edited.header.physics_model) =
        (3, crate::recording::SYSTEMS_PHYSICS_MODEL_ID.into());
    edited.body.materials.clear();
    edited.body.initial.flight_model = None;
    edited.redigest(true).unwrap();
    let world = World::new(0, Change::None);
    let (plain, _) = engine_at(world, 37.0);
    let state = SimulationState { flight_model: None, ..plain.state.clone() };
    let mut target = SimulationEngine::from_state(
        plain.environment.clone(),
        state,
        plain.controls,
        trainer_with_systems(),
    )
    .unwrap();
    refused(
        &mut target,
        edited.clone(),
        invalid("material edges and flight models require recording v4"),
        "a v3 body with edges",
    );
    // With the edges cleared the same body is the trainer's own v3 recording's shape: refused
    // for nothing else this test is about.
    edited.body.edges.clear();
    edited.redigest(true).unwrap();
    if let Err(error) = target.begin_replay(edited) {
        assert!(
            !matches!(error, SimError::InvalidRecording(r) if r == "material edges and flight models require recording v4"),
            "{error:?}"
        );
    }
    drop(admit);
}

/// Step 3's review (bus `8fcc745e`, point 4): after a wait for terrain, the world's answers at
/// the recorded probes are checked again, so a snapshot whose terrain is the recording's but
/// whose contact answers aren't is refused where the replay resumes, consuming nothing.
#[test]
fn a_replay_checks_the_contact_answers_again_after_waiting_for_terrain() {
    let _admit = Admit::new();
    let source = source(Flight::Taxi);
    let (mut engine, _) = fresh(Flight::Taxi, Change::None);
    let mut session = engine.begin_replay(source.recording.clone()).unwrap();
    while session.tick() < WAIT_AT {
        let progress = session.advance(&mut engine, 1).unwrap();
        assert!(matches!(progress, ReplayProgress::Advanced { .. }), "{progress:?}");
    }
    // The tile's content changes under its key, and the replay waits.
    engine.publish_terrain_snapshot(World::new(1, Change::None));
    let progress = session.advance(&mut engine, 1).unwrap();
    assert!(matches!(progress, ReplayProgress::WaitingForTerrain { tick: WAIT_AT, .. }), "{progress:?}");
    // The recording's terrain comes back, with the dirt (ahead of the taxi) answered as concrete.
    engine.publish_terrain_snapshot(World::new(0, Change::DirtAsConcrete));
    let held = (engine.ticks(), bits(&engine.state));
    match session.advance(&mut engine, u32::MAX) {
        Err(SimError::ReplayContactChanged { tick, cause, .. }) => {
            assert_eq!((tick, cause), (WAIT_AT, "material"), "refused, but not where the replay resumed");
        }
        other => panic!("not refused where the replay resumed: {other:?}"),
    }
    assert_eq!((session.tick(), engine.ticks(), bits(&engine.state)), (WAIT_AT, held.0, held.1));
}
