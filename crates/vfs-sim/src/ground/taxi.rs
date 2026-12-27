//! A test-only taxi harness for the M7 ground gates: the trainer with the authored ground profile
//! on an analytic plane, through the 480 Hz contact integrator, its predictor's loads from the
//! aircraft. Not the live adapter: it records no dependencies, has no replay and holds the
//! engine's and control surfaces' state over each 1/120 s tick, advancing them after it.
//!
//! Each substep binds the surface under each wheel within the contact band, resolves its
//! material, builds the contact geometry and mass at the caster's angle, evaluates the struts
//! (`support`), and takes the aerodynamic and propulsive force and moment from the legacy
//! evaluator on a copy of the aircraft whose wheels can't reach the ground, so none of its
//! contact force enters, with the tail's downwash faded in from rest
//! (`evaluate_forces_faded_downwash`). The integrator then solves the tyre, brake, linkage and
//! stop impulses.
use super::{
    assembly::{Assembly, Surface},
    integrate::{
        Diagnostics, Failure, Modes, Policy, Prepared, State, WheelLimit, check, substep, tick_with,
    },
    mass::{DOFS, Mass},
    material,
    predict::{Loads, predict},
    roughness::{Envelope, Field, blend},
    steering::Linkage,
    support::support,
};
use crate::{
    aerodynamics::{evaluate_forces_faded_downwash, evaluate_forces_without_airframe, mass_properties},
    aircraft::{trainer, trainer_with_systems},
    dynamics::{PHYSICS_DT, advance_with_autopilot, derivatives, derivatives_from},
    error::SimError,
    stance::{Wear, version_1},
    strips::flight::{self, FlightError, Harness},
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state, create_state_with_systems},
    validation::checked_controls,
};
use std::sync::Arc;
use vfs_core::{
    flight_model::{
        BrakeMode, ContactMaterialEdge, ContactMaterialSample, FLIGHT_MODEL_SCHEMA_VERSION,
        FlightModelDefinition, FlightModelState, GroundHandlingDefinition, GroundHandlingFrame,
        GroundHandlingState, GroundMaterial, GroundSurfaceDefinition, NoseSteeringState,
        StripAerodynamicsState, WheelGroundState,
    },
    geodesy::{EARTH_RATE, from_ecef, ned_basis, normal_gravity, to_ecef},
    math::{DEG, Vec3, add, cross, dot, rotate, scale, sub, unit, unrotate},
    systems::{SystemsControls, SystemsInitialCondition},
    types::{
        AircraftDefinition, Controls, EnvironmentSnapshot, ForceResult, GearDefinition, SimulationState,
        TerrainSample, TerrainSampler, TerrainSurface, Weather,
    },
};

thread_local! {
    /// The adapter step 2 gates (docs/design/m7-adapter-step2.md): a live taxi's tick runs
    /// through the production branch, `ground::live`, rather than the prototype's.
    static PRODUCTION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// When set, every accepted live tick's public state and memory, the chart left out.
    static TRACE: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
    /// Step 2b's gates: whether production's world answers the rough ground's material edge
    /// (gate 4b runs without), and the environment seed production runs on (None: the taxi's).
    static EDGES: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static PRODUCTION_SEED: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    /// Gate 4c: production's world answers every edge malformed this way (see
    /// [`GatesWorld::malformed`]).
    static MALFORMED_EDGE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// The ground-roll harness's gates (m7-calibration-ground-harness.md): when set, each
    /// strips evaluation's force and moment (body axes, N and N m) and the memory it read.
    static AIR: std::cell::RefCell<Option<Vec<AirRecord>>> = const { std::cell::RefCell::new(None) };
    /// Item 8's planted failure: the strips evaluation this many from now fails.
    static STRIPS_FAULT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// One strips evaluation in a contact substep, as [`AIR`] records it.
#[derive(Clone, Debug)]
pub(super) struct AirRecord {
    pub force: Vec3,
    pub moment: Vec3,
    pub memory: StripAerodynamicsState,
}

/// Where the taxi's aerodynamic and propulsive force and moment come from
/// (m7-calibration-ground-harness.md): the legacy evaluator's, on the copy whose wheels can't
/// reach the ground, or step 4's strips on that same copy. The strips fly only through the
/// adapter prototype's tick, whose [`Live::strips`] holds their memory.
#[derive(Clone)]
pub(super) enum Air {
    Legacy,
    Strips(Arc<Harness>),
}

/// Step 2b's world for the gates through production (docs/design/m7-adapter-step2.md): the
/// harness's analytic plane, with the material its rough ground has at each point answered
/// explicitly (grass as the harness's binding makes it: the canonical sample turned to grass,
/// at the world's grass friction), and, unless `edges` is off, the edge of its grass within
/// 8 m of it. Points are taken on the plane's chart at height zero.
#[derive(Debug)]
pub(super) struct GatesWorld {
    plane: Arc<AnalyticTerrain>,
    grass: Grass,
    edges: bool,
    /// Gate 4c: each edge answer broken one way: 0 a positive distance, 1 beyond 8 m, 2 a NaN
    /// distance, 3 a gradient a millionth too long, 4 an identity that isn't hex.
    malformed: Option<usize>,
    east: Vec3,
    north: Vec3,
}

impl GatesWorld {
    fn chart(&self, lat: f64, lon: f64) -> [f64; 2] {
        let offset = sub(to_ecef(lat, lon, 0.0), self.plane.origin);
        [dot(offset, self.east), dot(offset, self.north)]
    }

    /// The signed distance from the grass's edge, m, positive on the grass; None without one.
    fn distance(&self, lat: f64, lon: f64) -> Option<f64> {
        let Grass::Beyond { point, normal } = self.grass else {
            return None;
        };
        let xy = self.chart(lat, lon);
        Some((xy[0] - point[0]) * normal[0] + (xy[1] - point[1]) * normal[1])
    }

    fn is_grass(&self, lat: f64, lon: f64) -> bool {
        match self.grass {
            Grass::Nowhere => false,
            Grass::Everywhere => true,
            Grass::Beyond { .. } => self.distance(lat, lon).is_some_and(|d| d > 0.0),
        }
    }

    fn identity(material: GroundMaterial) -> String {
        format!("{:064x}", material as u8 + 1)
    }
}

impl TerrainSampler for GatesWorld {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let sample = self.plane.sample(lat, lon);
        if self.is_grass(lat, lon) {
            TerrainSample { surface: TerrainSurface::Grass, friction: GRASS_FRICTION, ..sample }
        } else {
            sample
        }
    }

    fn geoid(&self, lat: f64, lon: f64) -> f64 {
        self.plane.geoid(lat, lon)
    }

    fn ready(&self, lat: f64, lon: f64) -> bool {
        self.plane.ready(lat, lon)
    }

    fn contact_material(&self, lat: f64, lon: f64) -> Option<ContactMaterialSample> {
        let material = if self.is_grass(lat, lon) { GroundMaterial::Grass } else { GroundMaterial::Asphalt };
        Some(ContactMaterialSample { material, inferred: false, content_identity: Self::identity(material) })
    }

    fn contact_material_edge(&self, lat: f64, lon: f64) -> Option<ContactMaterialEdge> {
        let Grass::Beyond { normal, .. } = self.grass else {
            return None;
        };
        let distance = self.distance(lat, lon)?;
        if !self.edges || distance.abs() > 8.0 {
            return None;
        }
        let toward_grass = add(scale(self.east, normal[0]), scale(self.north, normal[1]));
        let (beyond, distance_m, gradient_ecef) = if distance > 0.0 {
            (GroundMaterial::Asphalt, -distance, scale(toward_grass, -1.0))
        } else {
            (GroundMaterial::Grass, distance, toward_grass)
        };
        let mut edge = ContactMaterialEdge {
            beyond,
            distance_m,
            gradient_ecef,
            content_identity: format!("{:064x}", 0xed6e_u32),
        };
        match self.malformed {
            Some(0) => edge.distance_m = 0.5,
            Some(1) => edge.distance_m = -8.5,
            Some(2) => edge.distance_m = f64::NAN,
            Some(3) => edge.gradient_ecef = scale(edge.gradient_ecef, 1.000001),
            Some(4) => edge.content_identity = "g".repeat(64),
            _ => {}
        }
        Some(edge)
    }
}

/// A wheel within this height of its surface (centre over the surface, less its radius) is
/// bound to it: well beyond the struts' travel, so no compressed strut is ever unbound.
const CONTACT_BAND_M: f64 = 0.5;

/// The CG's starting height over the plane under it, m: the wheels just touching, the struts
/// not yet settled.
pub(super) const START_HEIGHT_M: f64 = 1.32;

pub(super) mod profile {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/m7-ground-profile-revised.rs"));
}

/// The world's canonical grass friction (flight-model-m7.md, "Materials and taxi bumps").
const GRASS_FRICTION: f64 = 0.42;

/// The roughness amplitude's blend across a material edge, m (m7-roughness-field.md).
const BLEND_WIDTH_M: f64 = 16.0;

/// Where the ground is grass rather than the plane's asphalt.
#[derive(Clone, Copy, Debug)]
pub(super) enum Grass {
    Nowhere,
    Everywhere,
    /// Beyond a straight edge through `point` (chart metres, east and north), on the side its
    /// unit `normal` points to.
    Beyond {
        point: [f64; 2],
        normal: [f64; 2],
    },
}

/// A test-only rough ground for the bumps gates (m7-bumps-and-materials.md): the authored
/// roughness field on the plane, its chart east and north metres from the plane's origin.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ground {
    field: Field,
    grass: Grass,
    asphalt_rms_m: f64,
    grass_rms_m: f64,
}

/// The rough ground at a point.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bound {
    pub grass: bool,
    pub height_m: f64,
    /// The field's gradient along the chart's east and north.
    pub gradient: [f64; 2],
}

/// What [`Taxi::bind`] finds under the wheels, and whether the gear's plane is degenerate with a
/// wheel inside the contact band (no wheel then has rows).
struct Binding<'a> {
    assembly: Assembly,
    struts: Assembly,
    mass: Mass,
    materials: [Option<material::Properties<'a>>; 3],
    degenerate: bool,
}

impl Ground {
    pub fn new(seed: u64, grass: Grass, profile: &GroundHandlingDefinition) -> Result<Self, SimError> {
        let roughness = |material| {
            profile
                .surfaces
                .iter()
                .find(|s| s.material == material)
                .and_then(|s| s.roughness)
                .ok_or(SimError::InvalidInput("taxi ground roughness"))
        };
        let asphalt = roughness(GroundMaterial::Asphalt)?;
        let grass_definition = roughness(GroundMaterial::Grass)?;
        // The field's waves depend on the seed and band alone; its definition caps the RMS.
        let widest = if matches!(grass, Grass::Nowhere) { asphalt } else { grass_definition };
        Ok(Self {
            field: Field::new(seed, widest)?,
            grass,
            asphalt_rms_m: asphalt.height_rms_m,
            grass_rms_m: grass_definition.height_rms_m,
        })
    }

    /// The ground at chart point `xy_m`.
    pub fn at(&self, xy_m: [f64; 2]) -> Result<Bound, SimError> {
        let (grass, envelope) = match self.grass {
            Grass::Nowhere => (false, Envelope { rms_m: self.asphalt_rms_m, gradient: [0.0; 2] }),
            Grass::Everywhere => (true, Envelope { rms_m: self.grass_rms_m, gradient: [0.0; 2] }),
            Grass::Beyond { point, normal } => {
                let distance = (xy_m[0] - point[0]) * normal[0] + (xy_m[1] - point[1]) * normal[1];
                (
                    distance > 0.0,
                    blend(self.asphalt_rms_m, self.grass_rms_m, distance, normal, BLEND_WIDTH_M)?,
                )
            }
        };
        let sample = self.field.sample(xy_m, envelope)?;
        Ok(Bound { grass, height_m: sample.height_m, gradient: sample.gradient })
    }
}

#[derive(Clone)]
pub(super) struct Taxi {
    pub aircraft: AircraftDefinition,
    /// The same, its wheels too small to reach the ground: the legacy evaluator's aerodynamics
    /// and propulsion without its contact.
    smooth: AircraftDefinition,
    pub profile: GroundHandlingDefinition,
    pub env: EnvironmentSnapshot,
    terrain: Arc<AnalyticTerrain>,
    /// The engine, fuel, control surfaces and clock; its pose follows `state`.
    pub legacy: SimulationState,
    pub state: State,
    /// Contact substeps a tick: four (1/480 s), or eight for the step-halving gate.
    pub substeps: usize,
    /// None: the smooth asphalt plane of the solver gates.
    pub ground: Option<Ground>,
    /// The adapter prototype (docs/design/m7-adapter-prototype.md); None for the harness's own
    /// tick.
    pub live: Option<Live>,
    /// The air; [`Air::Legacy`] unless a ground-roll gate chose the strips.
    pub air: Air,
    /// The text of the last tick's strips failure, which `Failure` can't carry: the tick fails
    /// with `Failure::Model` and the text stays here (item 8).
    strips_failure: std::cell::RefCell<Option<String>>,
    /// The force without gravity that the last [`Taxi::prepare`] put on the airframe, ECEF, N:
    /// the masked aerodynamic and propulsive force and the struts' support. Observed only, for
    /// the sensors' measurement.
    applied: std::cell::Cell<Vec3>,
}

/// What the adapter prototype keeps besides the public state, which is `Taxi::legacy` whole.
#[derive(Clone, Debug)]
pub(super) struct Live {
    /// The ground memory: with the public state, all a tick reads.
    pub memory: GroundHandlingState,
    /// The systems command the taxi was initialized running with, for controls without one;
    /// None on an aircraft without systems (the ground-roll harness, item 2), whose ticks pass
    /// the controls' own (none).
    pub running: Option<SystemsControls>,
    /// The strips' memory with [`Air::Strips`], read as it was at the tick's start through its
    /// substeps and advanced once the tick is accepted; None with the legacy air.
    pub strips: Option<StripAerodynamicsState>,
    /// Test-only: fail the substep with this index, to check that a failed tick changes nothing.
    pub fault_at_substep: Option<usize>,
    /// The last tick's mean force without gravity on the airframe, ECEF, N: what the
    /// integrator applied over its substeps, the tyres' and brakes' impulses included. None
    /// after a tick out of contact mode. Observed only, for the sensors' measurement.
    pub mean_force: Option<Vec3>,
}

impl Taxi {
    /// At rest, level, at 40° N 75° W on a plane through sea level rising `grade` (north, east;
    /// 0.05 is 5%), heading `heading`, with `fuel` kg.
    pub fn new(heading: f64, fuel: f64, grade: [f64; 2]) -> Result<Self, SimError> {
        Self::new_on(version_1, heading, fuel, grade)
    }

    /// [`Taxi::new`] on `wear`'s wheels: the strips' for a taxi that's put on their air.
    pub fn new_on(wear: Wear, heading: f64, fuel: f64, grade: [f64; 2]) -> Result<Self, SimError> {
        let aircraft = wear(trainer());
        let mut smooth = aircraft.clone();
        for gear in &mut smooth.gear {
            gear.radius = 1e-9;
        }
        let terrain = Arc::new(AnalyticTerrain::sloped(40.0 * DEG, -75.0 * DEG, 0.0, grade[0], grade[1]));
        let env = EnvironmentSnapshot {
            terrain: terrain.clone(),
            weather: Weather::default(),
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let condition = InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl: START_HEIGHT_M,
            heading,
            fuel: Some(fuel),
            ..Default::default()
        };
        let mut legacy = create_state(&aircraft, &env, &condition, 0.0)?;
        legacy.velocity = [0.0; 3];
        legacy.wheels = [0.0; 3];
        let state = State {
            position_ecef: legacy.position,
            attitude: legacy.attitude,
            velocity: [0.0; DOFS],
            wheel_angle: [0.0; 3],
            caster_angle: 0.0,
            linkage_angle: 0.0,
            modes: Modes::default(),
        };
        Ok(Self {
            aircraft,
            smooth,
            profile: profile::ground_profile(),
            env,
            terrain,
            legacy,
            state,
            substeps: 4,
            ground: None,
            live: None,
            air: Air::Legacy,
            strips_failure: std::cell::RefCell::new(None),
            applied: std::cell::Cell::new([0.0; 3]),
        })
    }

    /// [`Taxi::new`] on the systems trainer, its systems initialized running, ticking through
    /// the adapter prototype.
    pub fn live(heading: f64, fuel: f64, grade: [f64; 2]) -> Result<Self, SimError> {
        Self::live_on(version_1, heading, fuel, grade)
    }

    /// [`Taxi::live`] on `wear`'s wheels.
    pub fn live_on(wear: Wear, heading: f64, fuel: f64, grade: [f64; 2]) -> Result<Self, SimError> {
        let mut taxi = Self::new_on(wear, heading, fuel, grade)?;
        taxi.aircraft = wear(trainer_with_systems());
        taxi.smooth = taxi.aircraft.clone();
        for gear in &mut taxi.smooth.gear {
            gear.radius = 1e-9;
        }
        let condition = InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl: START_HEIGHT_M,
            heading,
            fuel: Some(fuel),
            ..Default::default()
        };
        let (mut legacy, controls) = create_state_with_systems(
            &taxi.aircraft,
            &taxi.env,
            &condition,
            0.0,
            SystemsInitialCondition::Running,
        )?;
        legacy.velocity = [0.0; 3];
        legacy.wheels = [0.0; 3];
        let running = controls.systems.ok_or(SimError::InvalidInput("taxi systems"))?;
        taxi.legacy = legacy;
        taxi.live = Some(Live {
            memory: GroundHandlingState { wheels: Vec::new(), steering: None, roughness_chart: None },
            running: Some(running),
            strips: None,
            fault_at_substep: None,
            mean_force: None,
        });
        taxi.commit()?;
        Ok(taxi)
    }

    /// For the adapter prototype, `state` written into the public state and ground memory, which
    /// are what its next tick reads: after a test sets up `state` directly. Nothing for the
    /// harness's own tick.
    pub fn commit(&mut self) -> Result<(), SimError> {
        if self.live.is_none() {
            return Ok(());
        }
        let legacy = self.probe(&self.state);
        let memory = self.memory_of(&self.state)?;
        self.legacy = legacy;
        if let Some(live) = &mut self.live {
            live.memory = memory;
        }
        Ok(())
    }

    /// For the adapter prototype, continue from `public` and `memory` alone.
    pub fn resume(&mut self, public: SimulationState, memory: GroundHandlingState) -> Result<(), SimError> {
        self.state = self.rebuild(&public, &memory)?;
        self.legacy = public;
        self.live.as_mut().ok_or(SimError::InvalidInput("taxi live"))?.memory = memory;
        Ok(())
    }

    /// The ground memory `s` holds, in the gear's order.
    fn memory_of(&self, s: &State) -> Result<GroundHandlingState, SimError> {
        let steering = self.profile.steering.as_ref().ok_or(SimError::InvalidInput("taxi steering"))?;
        Ok(GroundHandlingState {
            wheels: self
                .aircraft
                .gear
                .iter()
                .enumerate()
                .map(|(i, g)| WheelGroundState {
                    gear_id: g.id.clone(),
                    tire_sticking: s.modes.tyre[i],
                    brake_holding: s.modes.brake[i],
                })
                .collect(),
            steering: Some(NoseSteeringState {
                gear_id: steering.gear_id.clone(),
                linkage_angle_rad: s.linkage_angle,
                caster_angle_rad: s.caster_angle,
                caster_rate_rad_s: s.velocity[9],
            }),
            roughness_chart: None,
        })
    }

    /// The integrator's state from the public state and the ground memory alone, its wheels'
    /// rotation angles zero (nothing reads them).
    fn rebuild(&self, public: &SimulationState, memory: &GroundHandlingState) -> Result<State, SimError> {
        let steering = self.profile.steering.as_ref().ok_or(SimError::InvalidInput("taxi steering"))?;
        let held = memory.steering.as_ref().ok_or(SimError::InvalidInput("taxi steering memory"))?;
        if memory.wheels.len() != self.aircraft.gear.len()
            || memory.wheels.iter().zip(&self.aircraft.gear).any(|(w, g)| w.gear_id != g.id)
            || held.gear_id != steering.gear_id
        {
            return Err(SimError::InvalidInput("taxi ground memory"));
        }
        let relative = sub(public.omega, unrotate(public.attitude, EARTH_RATE));
        let mut velocity = [0.0; DOFS];
        velocity[..3].copy_from_slice(&public.velocity);
        velocity[3..6].copy_from_slice(&relative);
        velocity[6..9].copy_from_slice(&public.wheels);
        velocity[9] = held.caster_rate_rad_s;
        Ok(State {
            position_ecef: public.position,
            attitude: public.attitude,
            velocity,
            wheel_angle: [0.0; 3],
            caster_angle: held.caster_angle_rad,
            linkage_angle: held.linkage_angle_rad,
            modes: Modes {
                tyre: std::array::from_fn(|i| memory.wheels[i].tire_sticking),
                brake: std::array::from_fn(|i| memory.wheels[i].brake_holding),
            },
        })
    }

    /// Each wheel's brake command, the nose's none: the pedals', and with M3's parking brake set,
    /// at least 1 on the mains, as the legacy evaluator takes it.
    fn brakes(&self, controls: &Controls) -> [f64; 3] {
        let parked = self
            .aircraft
            .systems
            .as_ref()
            .is_some_and(|d| crate::systems::resolve(controls, d).parking_brake);
        let main = |pedal: f64| if parked { pedal.max(1.0) } else { pedal };
        [0.0, main(controls.brake_left), main(controls.brake_right)]
    }

    fn policy(&self) -> Policy {
        Policy {
            tyre_recapture_mps: self.profile.tire_recapture_speed_mps,
            brake_recapture_rad_s: self.profile.brake_recapture_speed_rad_s,
            brake_static_multiplier: self.profile.brake_static_multiplier,
        }
    }

    /// The legacy state at `s`'s pose and motion, its body rate inertial.
    fn probe(&self, s: &State) -> SimulationState {
        let relative = [s.velocity[3], s.velocity[4], s.velocity[5]];
        SimulationState {
            position: s.position_ecef,
            velocity: [s.velocity[0], s.velocity[1], s.velocity[2]],
            attitude: s.attitude,
            omega: add(relative, unrotate(s.attitude, EARTH_RATE)),
            wheels: [s.velocity[6], s.velocity[7], s.velocity[8]],
            ..self.legacy.clone()
        }
    }

    /// The surfaces under the wheels at `s`'s pose, as production's binding takes them
    /// (m7-solver-convergence.md, candidate (f)): the canonical sample under each wheel's centre,
    /// all three first; every tire's rows on the plane through their ground points, each wheel's
    /// centre height above it from the CG's; each strut on its own surface, the plane under it,
    /// or with a rough ground that plane raised by the field (docs/design/m7-bumps-and-materials.md);
    /// and each wheel's material. A wheel is bound only inside the contact band of its strut's
    /// surface. Where the ground points' triangle is degenerate and a wheel is inside the band,
    /// no wheel has rows and the binding says so.
    fn bind(&self, s: &State) -> Result<Binding<'_>, SimError> {
        let gear: &[GearDefinition; 3] =
            self.aircraft.gear.as_slice().try_into().map_err(|_| SimError::InvalidInput("taxi gear"))?;
        let steering = self.profile.steering.as_ref().ok_or(SimError::InvalidInput("taxi steering"))?;
        let body = mass_properties(&self.aircraft, self.legacy.fuel);
        let mut materials = [None; 3];
        let mut strut_surfaces = [None; 3];
        let mut canonical_surfaces = [None; 3];
        // Test-only comparison: candidate (c)'s plane under the CG, as production's binding takes
        // it (off unless the switch sets it).
        let common = super::assembly::one_plane().then(|| {
            let at = from_ecef(s.position_ecef);
            let sample = self.terrain.sample(at.lat, at.lon);
            let up_ecef = unit(sample.normal);
            let plane = to_ecef(at.lat, at.lon, sample.height_ellipsoid);
            (up_ecef, plane, dot(up_ecef, sub(s.position_ecef, plane)))
        });
        // The canonical sample under each wheel's centre, before any wheel's surface is built.
        let sampled =
            Assembly::centres(&body, &self.aircraft.gear, Some(steering), s.caster_angle)?.map(|centre| {
                let centre_ecef = add(s.position_ecef, rotate(s.attitude, centre));
                let at = from_ecef(centre_ecef);
                (centre_ecef, at.lat, at.lon, self.terrain.sample(at.lat, at.lon))
            });
        // (f)'s plane through the three ground points.
        let gear_plane = super::assembly::gear_plane().then(|| {
            let at = from_ecef(s.position_ecef);
            super::assembly::gear_plane_through(
                sampled.each_ref().map(|(_, lat, lon, sample)| to_ecef(*lat, *lon, sample.height_ellipsoid)),
                s.position_ecef,
                scale(ned_basis(at.lat, at.lon)[2], -1.0),
            )
        });
        let degenerate_plane = matches!(gear_plane, Some(None));
        let mut degenerate = false;
        let common = common.or(gear_plane.flatten());
        let (assembly, mass) = Assembly::from_gear(
            s.attitude,
            &body,
            &self.aircraft.gear,
            Some(steering),
            s.caster_angle,
            |g, centre| {
                let index =
                    gear.iter().position(|x| x.id == g.id).ok_or(SimError::InvalidInput("taxi gear"))?;
                let (centre_ecef, lat, lon, sample) = &sampled[index];
                let (centre_ecef, mut sample) = (*centre_ecef, sample.clone());
                let plane_up = unit(sample.normal);
                let plane = to_ecef(*lat, *lon, sample.height_ellipsoid);
                let mut up_ecef = plane_up;
                let mut ground = plane;
                if let Some(rough) = &self.ground {
                    let (east, north) = self.chart_axes();
                    let offset = sub(centre_ecef, self.terrain.origin);
                    let bound = rough.at([dot(offset, east), dot(offset, north)])?;
                    if bound.grass {
                        sample = TerrainSample {
                            surface: TerrainSurface::Grass,
                            friction: GRASS_FRICTION,
                            ..sample
                        };
                    }
                    // The plane's point raised by the field, its normal tilted by the field's
                    // gradient along the chart's axes taken into the plane.
                    let along = unit(sub(east, scale(up_ecef, dot(east, up_ecef))));
                    let across = cross(up_ecef, along);
                    ground = add(ground, scale(up_ecef, bound.height_m));
                    up_ecef = unit(sub(
                        up_ecef,
                        add(scale(along, bound.gradient[0]), scale(across, bound.gradient[1])),
                    ));
                }
                let centre_height_m = dot(up_ecef, sub(centre_ecef, ground));
                if centre_height_m - g.radius > CONTACT_BAND_M {
                    return Ok(None);
                }
                materials[index] = Some(material::resolve(&sample, None, &self.profile)?);
                strut_surfaces[index] = Some(Surface { up_ecef, centre_height_m });
                let canonical =
                    Surface { up_ecef: plane_up, centre_height_m: dot(plane_up, sub(centre_ecef, plane)) };
                canonical_surfaces[index] = Some(canonical);
                if degenerate_plane {
                    degenerate = true;
                    return Ok(None);
                }
                Ok(Some(match common {
                    Some((up_ecef, plane, cg_height_m)) => Surface {
                        up_ecef,
                        centre_height_m: if super::assembly::heights_from_cg() {
                            cg_height_m + dot(up_ecef, rotate(s.attitude, centre))
                        } else {
                            dot(up_ecef, sub(centre_ecef, plane))
                        },
                    },
                    None => canonical,
                }))
            },
        )?;
        let struts = if self.ground.is_none() && !super::assembly::struts_apart() {
            assembly
        } else {
            Assembly::from_gear(
                s.attitude,
                &body,
                &self.aircraft.gear,
                Some(steering),
                s.caster_angle,
                |g, _| Ok(gear.iter().position(|x| x.id == g.id).and_then(|i| strut_surfaces[i])),
            )?
            .0
        };
        if super::assembly::struts_apart() && super::solver::capture::stats_on() {
            let as_is = Assembly::from_gear(
                s.attitude,
                &body,
                &self.aircraft.gear,
                Some(steering),
                s.caster_angle,
                |g, _| Ok(gear.iter().position(|x| x.id == g.id).and_then(|i| canonical_surfaces[i])),
            )?
            .0;
            super::solver::capture::moved(super::assembly::rows_moved(
                s.attitude, &as_is, &assembly, &struts,
            ));
        }
        Ok(Binding { assembly, struts, mass, materials, degenerate })
    }

    /// The aerodynamic and propulsive force and moment at `probe` from the taxi's air: the
    /// legacy's with the tail's downwash faded in from rest, or the strips' with the memory as
    /// it was at the tick's start (m7-calibration-ground-harness.md, section 3).
    fn air_forces(&self, probe: &SimulationState, controls: &Controls) -> Result<ForceResult, SimError> {
        let Air::Strips(harness) = &self.air else {
            return evaluate_forces_faded_downwash(probe, controls, &self.env, &self.smooth);
        };
        let memory = self
            .live
            .as_ref()
            .and_then(|l| l.strips.as_ref())
            .ok_or(SimError::InvalidInput("taxi strips memory"))?;
        let forces = harness.lagged_forces(&self.env, probe, controls, memory).map_err(|e| self.failed(e))?;
        let planted = STRIPS_FAULT.get();
        STRIPS_FAULT.set(planted.map(|k| k.wrapping_sub(1)));
        if planted == Some(0) {
            STRIPS_FAULT.set(None);
            return Err(self.failed(FlightError::Refused("a planted strips failure (item 8)")));
        }
        AIR.with_borrow_mut(|air| {
            if let Some(air) = air {
                air.push(AirRecord { force: forces.force, moment: forces.moment, memory: memory.clone() });
            }
        });
        Ok(forces)
    }

    /// A strips failure as the tick's error: a `SimError` goes out as it is; any other keeps its
    /// text in [`Taxi::strips_failure`] beside the tick's `Failure::Model`.
    fn failed(&self, e: FlightError) -> SimError {
        let text = e.to_string();
        let error = match e {
            FlightError::Sim(e) => e,
            _ => SimError::InvalidInput("the strips' air failed"),
        };
        *self.strips_failure.borrow_mut() = Some(text);
        error
    }

    /// The last strips failure's text, if the last tick failed on the strips.
    pub fn strips_failure(&self) -> Option<String> {
        self.strips_failure.borrow().clone()
    }

    /// A substep's solver input at `s`, the force it applies without gravity or the tires left in
    /// `applied`; None where the gear's plane is degenerate with a wheel in the band (no wheel has
    /// rows, and the substep isn't solved; the force stands, the struts on their own surfaces).
    fn prepare<'a>(
        &'a self,
        s: &State,
        controls: &Controls,
        h: f64,
    ) -> Result<Option<Prepared<'a>>, SimError> {
        let gear: &[GearDefinition; 3] =
            self.aircraft.gear.as_slice().try_into().map_err(|_| SimError::InvalidInput("taxi gear"))?;
        let steering = self.profile.steering.as_ref().ok_or(SimError::InvalidInput("taxi steering"))?;
        let Binding { assembly, struts, mass, materials, degenerate } = self.bind(s)?;
        let rolling = materials.map(|m| m.map_or(0.0, |m| m.rolling_resistance));
        let held = support(s, &struts, &mass, gear, rolling, self.profile.rolling_reference_speed_mps)?;
        let forces = self.air_forces(&self.probe(s), controls)?;
        let at = from_ecef(s.position_ecef);
        let gravity = scale(ned_basis(at.lat, at.lon)[2], normal_gravity(at.lat, at.altitude));
        self.applied.set(add(rotate(s.attitude, forces.force), held.loads.force_ecef));
        if degenerate {
            return Ok(None);
        }
        let loads = Loads {
            force_ecef: self.applied.get(),
            gravity_ecef: gravity,
            moment_body: add(forces.moment, held.loads.moment_body),
            wheel_torque_nm: held.loads.wheel_torque_nm,
            caster_torque_nm: 0.0,
        };
        let nose = assembly.caster().map(|c| c.wheel);
        let predicted_velocity = predict(s, &mass, nose, &loads, EARTH_RATE, h)?;
        let brakes = self.brakes(controls);
        let limits = std::array::from_fn(|i| {
            let (static_mu, kinetic_mu) =
                materials[i].map_or((0.0, 0.0), |m| (m.static_friction, m.kinetic_friction));
            WheelLimit {
                normal_impulse_ns: held.normal_n[i] * h,
                static_mu,
                kinetic_mu,
                brake_impulse_ns: brakes[i].clamp(0.0, 1.0) * gear[i].brake_torque * h / gear[i].radius,
            }
        });
        let prepared = Prepared {
            assembly,
            mass,
            predicted_velocity,
            limits,
            caster: Some((steering.caster_limit_rad, steering.trail_m)),
            linkage: Some(Linkage { definition: steering, pedal: controls.rudder.clamp(-1.0, 1.0) }),
        };
        Ok(Some(prepared))
    }

    /// One 1/120 s tick: its contact substeps ([`Taxi::substeps`]), then the engine, fuel and
    /// surfaces advanced from the legacy derivatives at the new pose. Each substep's
    /// diagnostics come with the limits its impulses were bound by.
    pub fn tick(&mut self, controls: &Controls) -> Result<Vec<(Diagnostics, [WheelLimit; 3])>, Failure> {
        if self.live.is_some() {
            return self.tick_live(controls);
        }
        if !matches!(self.air, Air::Legacy) {
            return Err(SimError::InvalidInput("the strips fly only through the prototype's tick").into());
        }
        match self.substeps {
            4 => self.tick_with::<4>(controls),
            8 => self.tick_with::<8>(controls),
            _ => Err(SimError::InvalidInput("taxi substeps").into()),
        }
    }

    fn tick_with<const N: usize>(
        &mut self,
        controls: &Controls,
    ) -> Result<Vec<(Diagnostics, [WheelLimit; 3])>, Failure> {
        let none =
            WheelLimit { normal_impulse_ns: 0.0, static_mu: 0.0, kinetic_mu: 0.0, brake_impulse_ns: 0.0 };
        let limits = std::cell::Cell::new([[none; 3]; N]);
        let substep = std::cell::Cell::new(0);
        let (next, diagnostics) = tick_with::<N>(&self.state, self.legacy.time, self.policy(), |_, h, s| {
            // The bare harness has no crash rule: a degenerate gear plane is an error here.
            let prepared =
                self.prepare(s, controls, h)?.ok_or(SimError::InvalidInput("ground gear plane"))?;
            let mut all = limits.get();
            all[substep.get()] = prepared.limits;
            limits.set(all);
            substep.set(substep.get() + 1);
            Ok(prepared)
        })?;
        self.state = next;
        let probe = self.probe(&self.state);
        let rates = crate::dynamics::derivatives(&probe, controls, &self.env, &self.smooth)?;
        self.legacy = SimulationState {
            time: self.legacy.time + PHYSICS_DT,
            fuel: (probe.fuel + PHYSICS_DT * rates[13]).max(0.0),
            rpm: (probe.rpm + PHYSICS_DT * rates[14]).max(0.0),
            surfaces: std::array::from_fn(|i| probe.surfaces[i] + PHYSICS_DT * rates[15 + i]),
            ..probe
        };
        let limits = limits.get();
        Ok(diagnostics.iter().zip(limits).map(|(d, l)| (*d, l)).collect())
    }

    /// The adapter prototype's tick (docs/design/m7-adapter-prototype.md): from the public state
    /// and the ground memory alone, the legacy contact-mode decision; out of it the legacy
    /// airborne advance, in it four contact substeps with M3's systems and the engine, fuel and
    /// surfaces advanced over each. A failed tick leaves both as they were.
    fn tick_live(&mut self, controls: &Controls) -> Result<Vec<(Diagnostics, [WheelLimit; 3])>, Failure> {
        let live = self.live.as_ref().ok_or(SimError::InvalidInput("taxi live"))?;
        let controls =
            checked_controls(&Controls { systems: controls.systems.or(live.running), ..*controls })?;
        let accepted = (self.legacy.clone(), live.memory.clone(), self.state, live.strips.clone());
        *self.strips_failure.borrow_mut() = None;
        let result =
            if PRODUCTION.get() { self.advance_production(&controls) } else { self.advance_live(&controls) };
        if result.is_ok() {
            TRACE.with_borrow_mut(|trace| {
                if let Some(trace) = trace {
                    let memory = self
                        .live
                        .as_ref()
                        .map(|l| GroundHandlingState { roughness_chart: None, ..l.memory.clone() });
                    let s = &self.legacy;
                    let words: Vec<u64> =
                        crate::dynamics::pack(s).iter().chain([&s.time]).map(|v| v.to_bits()).collect();
                    let mut line =
                        format!("{words:x?} {:?} {} {} {memory:?}", s.systems, s.contact_mode, s.crashed);
                    // The strips' memory, bit for bit; nothing with the legacy air, whose lines
                    // stay as gate R1 recorded them.
                    if let Some(m) = self.live.as_ref().and_then(|l| l.strips.as_ref()) {
                        let bits: Vec<u64> = m
                            .tail_downwash_mps
                            .iter()
                            .chain(&m.fin_sidewash_mps)
                            .map(|v| v.to_bits())
                            .collect();
                        line.push_str(&format!(" {bits:x?}"));
                        // And the contact tick's mean force, which the sensors read.
                        let mean = self.live.as_ref().and_then(|l| l.mean_force);
                        line.push_str(&format!(" {:x?}", mean.map(|f| f.map(f64::to_bits))));
                    }
                    trace.push(line);
                }
            });
        }
        if result.is_err() {
            (self.legacy, self.state) = (accepted.0, accepted.2);
            if let Some(live) = &mut self.live {
                live.memory = accepted.1;
                live.strips = accepted.3;
            }
        }
        result
    }

    /// What the production branch runs on: the environment, the ground profile, the
    /// installation carrying it, and the public state with the prototype's memory on it.
    fn production(
        &self,
    ) -> Result<(EnvironmentSnapshot, GroundHandlingDefinition, AircraftDefinition, SimulationState), SimError>
    {
        let live = self.live.as_ref().ok_or(SimError::InvalidInput("taxi live"))?;
        // Step 2b: the harness's smooth plane is the profile with its roughness unused, so
        // without a rough ground production runs with every material's roughness removed; with
        // one, on the gates' world answering its grass and edge (m7-adapter-step2.md).
        let mut env = self.env.clone();
        let profile = match self.ground {
            None => GroundHandlingDefinition {
                surfaces: self
                    .profile
                    .surfaces
                    .iter()
                    .map(|s| GroundSurfaceDefinition { roughness: None, ..s.clone() })
                    .collect(),
                ..self.profile.clone()
            },
            Some(ground) => {
                let (east, north) = self.chart_axes();
                env.terrain = Arc::new(GatesWorld {
                    plane: self.terrain.clone(),
                    grass: ground.grass,
                    edges: EDGES.get(),
                    malformed: MALFORMED_EDGE.get(),
                    east,
                    north,
                });
                if let Some(seed) = PRODUCTION_SEED.get() {
                    env.turbulence_seed = seed;
                }
                self.profile.clone()
            }
        };
        // With the strips' air, their definition and memory (m7-strip-step5.md, gate S5).
        let (model_id, strips) = match &self.air {
            Air::Legacy => (super::live::MODEL_ID, None),
            Air::Strips(harness) => (crate::strips::live::GROUND_MODEL_ID, Some(harness.d.clone())),
        };
        let installation = AircraftDefinition {
            flight_model: Some(FlightModelDefinition {
                schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
                model_id: model_id.into(),
                revision: 1,
                ground: Some(profile.clone()),
                wind: None,
                strips,
                provenance: Default::default(),
            }),
            ..self.aircraft.clone()
        };
        let public = SimulationState {
            flight_model: Some(FlightModelState {
                ground: Some(live.memory.clone()),
                wind: None,
                strips: live.strips.clone(),
            }),
            ..self.legacy.clone()
        };
        Ok((env, profile, installation, public))
    }

    /// The production branch's tick, through `ground::live` on the installation, from the
    /// public state and memory alone, as the prototype's.
    fn advance_production(
        &mut self,
        controls: &Controls,
    ) -> Result<Vec<(Diagnostics, [WheelLimit; 3])>, Failure> {
        let live = self.live.as_ref().ok_or(SimError::InvalidInput("taxi live"))?;
        let (env, profile, installation, public) = self.production()?;
        let admit = super::live::Admit::new();
        admit.fault_at_substep(live.fault_at_substep);
        let on_strips = matches!(self.air, Air::Strips(_));
        let strips_admit = on_strips.then(crate::strips::live::Admit::new);
        let result = super::live::advance_measured(
            &public,
            controls,
            &env,
            &installation,
            &profile,
            PHYSICS_DT,
            false,
        );
        drop((admit, strips_admit));
        let (next, substeps, mean) = result?;
        let model = next.flight_model.clone().ok_or(SimError::InvalidInput("taxi memory"))?;
        let memory = model.ground.ok_or(SimError::InvalidInput("taxi memory"))?;
        self.resume(SimulationState { flight_model: None, ..next }, memory)?;
        if let Some(live) = &mut self.live {
            live.strips = model.strips;
            live.mean_force = mean.filter(|_| on_strips);
        }
        Ok(substeps)
    }

    fn advance_live(&mut self, controls: &Controls) -> Result<Vec<(Diagnostics, [WheelLimit; 3])>, Failure> {
        let live = self.live.as_ref().ok_or(SimError::InvalidInput("taxi live"))?;
        let (fault, mut memory) = (live.fault_at_substep, live.memory.clone());
        let strips = match (&self.air, &live.strips) {
            (Air::Legacy, None) => None,
            (Air::Strips(harness), Some(m)) => Some((harness.clone(), m.clone())),
            _ => return Err(SimError::InvalidInput("taxi air and strips memory").into()),
        };
        let public = self.legacy.clone();
        if public.crashed {
            return Ok(Vec::new());
        }
        crate::systems::checked_pair(&public, controls, &self.aircraft)?;
        if let Some((harness, m)) = &strips {
            harness.checked(&self.env, m).map_err(|e| self.failed(e))?;
        }
        // dynamics::advance_with_autopilot's decision, unchanged, in the one place step 4's
        // tick decides it too (m7-calibration-ground-harness.md, item 1).
        let contact_mode = flight::contact_mode(&self.env, &public);
        if !contact_mode {
            // Out of contact mode, the legacy's airborne advance or step 4's tick, which reads
            // the strips' memory as this tick started and advances it once it's accepted.
            let (next, strips) = match strips {
                None => (
                    advance_with_autopilot(&public, controls, &self.env, &self.aircraft, PHYSICS_DT, false)?,
                    None,
                ),
                Some((harness, m)) => {
                    let flight = flight::Flight { state: public, memory: m };
                    let next = harness
                        .tick(&self.env, &flight, controls, &mut harness.scratch(), PHYSICS_DT)
                        .map_err(|e| self.failed(e))?;
                    (next.state, Some(next.memory))
                }
            };
            for wheel in &mut memory.wheels {
                (wheel.tire_sticking, wheel.brake_holding) = (false, false);
            }
            self.resume(next, memory)?;
            if let Some(live) = &mut self.live {
                live.mean_force = None;
                live.strips = strips;
            }
            return Ok(Vec::new());
        }
        self.legacy = SimulationState { contact_mode: true, ..public };
        self.state = self.rebuild(&self.legacy, &memory)?;
        let policy = self.policy();
        check(&self.state, policy)?;
        // The step-halving gate (R4) halves it: four substeps a tick, or eight (item 5).
        let n = match self.substeps {
            n @ (4 | 8) => n,
            _ => return Err(SimError::InvalidInput("taxi substeps").into()),
        };
        let h = PHYSICS_DT / n as f64;
        let mut substeps = Vec::with_capacity(n);
        let mut force = [0.0; 3];
        for i in 0..n {
            let before = self.legacy.clone();
            crate::systems::prepare(&mut self.legacy, controls, &self.aircraft, h, false);
            if fault == Some(i) {
                return Err(SimError::InvalidInput("taxi injected fault").into());
            }
            // A degenerate gear plane with a wheel in the band ends the flight as crashed, the
            // substeps already flown standing, as production's tick does.
            let Some(prepared) = self.prepare(&self.state, controls, h)? else {
                self.legacy = SimulationState { crashed: true, ..before };
                break;
            };
            let (limits, assembly, applied) = (prepared.limits, prepared.assembly, self.applied.get());
            let (next, diagnostics) = substep(&self.state, policy, h, prepared)?;
            self.state = next;
            let impulse = assembly.generalized_impulse(diagnostics.impulses)?;
            force = add(force, add(applied, scale([impulse[0], impulse[1], impulse[2]], 1.0 / h)));
            // The engine, fuel and surfaces over the substep, from the legacy rates at the new
            // pose; then M3's systems, as after each of the legacy evaluator's substeps.
            let base = self.legacy.clone();
            let mut out = self.probe(&self.state);
            // With the strips, their harness's rates: the fuel flow, the engine's speed and the
            // surfaces' actuators read only the propeller, the engine and the controls, which
            // its split holds, with the propeller's factors, as `Harness::derivatives`'s do.
            let rates = match &strips {
                None => derivatives(&out, controls, &self.env, &self.smooth)?,
                Some((harness, _)) => derivatives_from(
                    &out,
                    controls,
                    &self.smooth,
                    &harness.split(&self.env, &out, controls).map_err(|e| self.failed(e))?,
                )?,
            };
            out.time = base.time + h;
            out.fuel = base.fuel + h * rates[13];
            out.rpm = base.rpm + h * rates[14];
            out.surfaces = std::array::from_fn(|k| base.surfaces[k] + h * rates[15 + k]);
            crate::systems::allocate(&base, &mut out, controls, &self.aircraft)?;
            out.fuel = out.fuel.max(0.0);
            out.rpm = out.rpm.max(0.0);
            crate::systems::finish(&base, &mut out, controls, &self.env, &self.aircraft, h, false)?;
            self.legacy = out;
            substeps.push((diagnostics, limits));
            let here = from_ecef(self.legacy.position);
            if here.altitude - self.env.terrain.sample(here.lat, here.lon).height_ellipsoid < 0.4 {
                self.legacy.crashed = true;
                break;
            }
        }
        let memory = self.memory_of(&self.state)?;
        // The tick is accepted: the strips' targets at its end, then their memory advanced from
        // the tick's start, as step 4's tick does after its stages (item 4's rule).
        let strips = match strips {
            None => None,
            Some((harness, m)) => Some(
                harness
                    .advanced(&self.env, &self.legacy, controls, &m, PHYSICS_DT)
                    .map_err(|e| self.failed(e))?,
            ),
        };
        if let Some(live) = &mut self.live {
            live.memory = memory;
            live.strips = strips;
            live.mean_force = (!substeps.is_empty()).then(|| scale(force, 1.0 / substeps.len() as f64));
        }
        Ok(substeps)
    }

    /// The rough ground's chart axes, east and north at the plane's origin, ECEF.
    pub fn chart_axes(&self) -> (Vec3, Vec3) {
        let [north, east, _] = ned_basis(self.terrain.latitude, self.terrain.longitude);
        (east, north)
    }

    /// The CG's chart position, m east and north of the plane's origin.
    pub fn chart(&self) -> [f64; 2] {
        let (east, north) = self.chart_axes();
        let offset = sub(self.state.position_ecef, self.terrain.origin);
        [dot(offset, east), dot(offset, north)]
    }

    /// How deep each strut's contact is at the taxi's state, on the surface its ticks bind the
    /// struts to: production's when they run through production (step 2b, where none is bound
    /// out of contact mode), the harness's otherwise.
    pub fn strut_depths(&self) -> Result<[Option<f64>; 3], SimError> {
        if PRODUCTION.get() && self.live.is_some() {
            if !self.legacy.contact_mode {
                return Ok([None; 3]);
            }
            let (env, profile, installation, public) = self.production()?;
            return super::live::strut_depths(&public, &env, &installation, &profile);
        }
        let struts = self.bind(&self.state)?.struts;
        Ok(std::array::from_fn(|i| struts.contacts[i].map(|c| c.depth_m)))
    }

    /// The CG's speed over the ground, m/s.
    pub fn ground_speed(&self) -> f64 {
        vfs_core::math::hypot(&[self.state.velocity[0], self.state.velocity[1], self.state.velocity[2]])
    }

    /// The force without gravity on the airframe at the accepted state under `controls`, ECEF,
    /// N: the masked aerodynamic and propulsive force and the struts' support, without the
    /// tyres' reactions. Observed only, for the sensors' measurement.
    pub fn smooth_force(&self, controls: &Controls) -> Result<Vec3, SimError> {
        self.prepare(&self.state, controls, PHYSICS_DT / 4.0)?;
        Ok(self.applied.get())
    }

    /// The plane's unit normal, ECEF.
    pub fn up(&self) -> Vec3 {
        unit(self.terrain.sample(self.terrain.latitude, self.terrain.longitude).normal)
    }

    /// Each wheel's frame observation at the accepted state, for the tick just run with
    /// `controls` (docs/design/m7-frame-observations.md). Derived only: nothing here advances
    /// physics.
    pub fn observe(&self, controls: &Controls) -> Result<GroundHandlingFrame, SimError> {
        let s = &self.state;
        let gear: &[GearDefinition; 3] =
            self.aircraft.gear.as_slice().try_into().map_err(|_| SimError::InvalidInput("taxi gear"))?;
        let Binding { assembly, struts, mass, materials, .. } = self.bind(s)?;
        let rolling = materials.map(|m| m.map_or(0.0, |m| m.rolling_resistance));
        let held = support(s, &struts, &mass, gear, rolling, self.profile.rolling_reference_speed_mps)?;
        let found = materials.map(|m| m.map(|m| (m.material, m.inferred)));
        super::live::observed(s, &assembly, held.normal_n, found, gear, &self.profile, self.brakes(controls))
    }
}

/// The ground-roll harness's gates (m7-calibration-ground-harness.md).
mod air;
pub(crate) use air::static_run_up_rpm;

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::ground::pilot::{FULL, IDLE, Pilot, Pose, RUN_UP, TAXI, pose};
    use std::f64::consts::PI;
    use vfs_core::{
        math::{cross, hypot},
        types::neutral_controls,
    };

    /// 5 kt, m/s.
    const FIVE_KT: f64 = 5.0 * 1852.0 / 3600.0;

    thread_local! {
        /// Whether this test's gates build their taxis on the adapter prototype. Each test runs
        /// on its own thread.
        static LIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        /// The wheels that this test's gates build their taxis on.
        static WHEELS: std::cell::Cell<Wear> = const { std::cell::Cell::new(version_1) };
    }

    /// The taxi a gate starts from: the harness's own, or the adapter prototype's while
    /// [`through_the_prototype`] runs.
    fn gate_taxi(heading: f64, fuel: f64, grade: [f64; 2]) -> Taxi {
        let wheels = WHEELS.get();
        let on = if LIVE.get() { Taxi::live_on } else { Taxi::new_on };
        on(wheels, heading, fuel, grade).unwrap()
    }

    /// Runs `gates`, their assertions unchanged, on the adapter prototype's taxi
    /// (docs/design/m7-adapter-prototype.md, check 4).
    fn through_the_prototype(gates: &[fn()]) {
        LIVE.set(true);
        for gate in gates {
            gate();
        }
        LIVE.set(false);
    }

    /// A steady turn, measured over its last 20 s.
    #[derive(Debug)]
    struct Turn {
        /// The radius of the circle best fitting the CG's path over the ground, m, and the path's
        /// RMS distance off it.
        radius: f64,
        off_circle: f64,
        /// The CG's mean speed over the ground, m/s.
        speed: f64,
        /// Whether it turned right, clockwise seen from above.
        right: bool,
        /// The nosewheel's angle and the linkage's at the end, degrees, right-positive.
        caster_deg: f64,
        linkage_deg: f64,
        /// Ticks in which the caster's stop took an impulse.
        stop_ticks: usize,
        /// The largest residual, m/s.
        residual: f64,
        /// Ticks in which a tyre slid, and in which the inside brake slipped.
        skids: usize,
        brake_slips: usize,
    }

    /// The radius of the circle through planar `points` by Kåsa's algebraic fit, and the points'
    /// RMS distance off it.
    fn circle(points: &[[f64; 2]]) -> (f64, f64) {
        let n = points.len() as f64;
        let mean = points.iter().fold([0.0; 2], |m, p| [m[0] + p[0] / n, m[1] + p[1] / n]);
        let [mut uu, mut uv, mut vv, mut ru, mut rv] = [0.0; 5];
        for p in points {
            let (u, v) = (p[0] - mean[0], p[1] - mean[1]);
            uu += u * u;
            uv += u * v;
            vv += v * v;
            ru += 0.5 * u * (u * u + v * v);
            rv += 0.5 * v * (u * u + v * v);
        }
        let det = uu * vv - uv * uv;
        let centre = [(ru * vv - rv * uv) / det, (uu * rv - uv * ru) / det];
        let radius = (centre[0] * centre[0] + centre[1] * centre[1] + (uu + vv) / n).sqrt();
        let centre = [centre[0] + mean[0], centre[1] + mean[1]];
        let off = points.iter().map(|p| (hypot(&[p[0] - centre[0], p[1] - centre[1]]) - radius).powi(2));
        (radius, (off.sum::<f64>() / n).sqrt())
    }

    /// On the level with full fuel, from rest, a proportional-integral hold on the throttle
    /// keeping the CG at 5 kt: 20 s straight, then full `pedal` (right-positive) with `brake` on
    /// the inside main, 30 s to settle and 20 s measured.
    fn turn(pedal: f64, brake: f64) -> Turn {
        let mut taxi = gate_taxi(0.0, 144.0, [0.0; 2]);
        let mut controls = neutral_controls();
        let up = taxi.up();
        let [north, east, _] = ned_basis(40.0 * DEG, -75.0 * DEG);
        let inside = if pedal > 0.0 { 2 } else { 1 };
        let mut integral = 0.0;
        let mut points = Vec::new();
        let mut previous = None;
        let (mut turning, mut speeds) = (0.0, 0.0);
        let mut turn = Turn {
            radius: 0.0,
            off_circle: 0.0,
            speed: 0.0,
            right: false,
            caster_deg: 0.0,
            linkage_deg: 0.0,
            stop_ticks: 0,
            residual: 0.0,
            skids: 0,
            brake_slips: 0,
        };
        for tick in 0..70 * 120 {
            if tick == 20 * 120 {
                controls.rudder = pedal;
                (controls.brake_left, controls.brake_right) =
                    if inside == 1 { (brake, 0.0) } else { (0.0, brake) };
            }
            let error = FIVE_KT - taxi.ground_speed();
            let throttle = TAXI + 0.4 * error + 0.1 * integral;
            controls.throttle = throttle.clamp(IDLE, FULL);
            if controls.throttle == throttle {
                integral += error * PHYSICS_DT;
            }
            let substeps = taxi.tick(&controls).unwrap();
            if tick < 50 * 120 {
                continue;
            }
            let s = &taxi.state;
            points.push([dot(s.position_ecef, east), dot(s.position_ecef, north)]);
            turn.residual = substeps.iter().fold(turn.residual, |r, (d, _)| r.max(d.residual_mps));
            turn.stop_ticks += substeps.iter().any(|(d, _)| d.impulses[9] != 0.0) as usize;
            turn.skids += s.modes.tyre.contains(&false) as usize;
            turn.brake_slips += (brake > 0.0 && !s.modes.brake[inside]) as usize;
            let velocity = [s.velocity[0], s.velocity[1], s.velocity[2]];
            if let Some(previous) = previous {
                turning += dot(cross(previous, velocity), up);
            }
            previous = Some(velocity);
            speeds += taxi.ground_speed();
        }
        (turn.radius, turn.off_circle) = circle(&points);
        turn.speed = speeds / points.len() as f64;
        turn.right = turning < 0.0;
        turn.caster_deg = taxi.state.caster_angle / DEG;
        turn.linkage_deg = taxi.state.linkage_angle / DEG;
        turn
    }

    /// flight-model-m7.md's 5 kt steering gate on smooth asphalt (the analytic plane has no
    /// roughness): full pedal each way turns the CG on 7 to 12 m without brakes and 2 to 5 m with
    /// the inside brake full on, the brake taking at least a quarter off the radius; each turn
    /// goes the pedal's way and every substep solves inside the residual gate.
    #[test]
    fn full_pedal_at_five_knots_turns_inside_its_windows() {
        for pedal in [1.0, -1.0] {
            let free = turn(pedal, 0.0);
            let braked = turn(pedal, 1.0);
            for (brake, t) in [(0.0, &free), (1.0, &braked)] {
                eprintln!("pedal {pedal:+} inside brake {brake}: {t:?}");
                assert_eq!(t.right, pedal > 0.0, "{t:?}");
                assert!(t.caster_deg * pedal > 0.0 && t.linkage_deg * pedal > 0.0, "{t:?}");
                assert!((t.speed - FIVE_KT).abs() < 0.01 * FIVE_KT && t.off_circle < 0.01, "{t:?}");
                assert!(t.residual <= 1e-6, "{t:?}");
            }
            assert!((7.0..=12.0).contains(&free.radius), "{free:?}");
            assert!((2.0..=5.0).contains(&braked.radius), "{braked:?}");
            assert!(
                braked.radius <= 0.75 * free.radius,
                "{} m braked, {} m free",
                braked.radius,
                free.radius
            );
        }
    }

    /// The radius over a sweep of inside brake commands, each way, for the report
    /// (m7-taxi-steering.md); about a minute. `cargo test -p vfs-sim --lib
    /// five_knot_turns_over_the_inside_brake -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn five_knot_turns_over_the_inside_brake() {
        for pedal in [1.0, -1.0] {
            let mut last = f64::INFINITY;
            for brake in [0.0, 0.1, 0.2, 0.3, 0.5, 0.75, 1.0] {
                let t = turn(pedal, brake);
                eprintln!(
                    "pedal {pedal:+} brake {brake:.2}: radius {:.3} m (off {:.1e} m), {:.4} m/s, caster {:.2} deg, \
                     linkage {:.2} deg, stop {} ticks, residual {:.1e} m/s, skids {}, brake slipping {} of 2 400 ticks",
                    t.radius,
                    t.off_circle,
                    t.speed,
                    t.caster_deg,
                    t.linkage_deg,
                    t.stop_ticks,
                    t.residual,
                    t.skids,
                    t.brake_slips
                );
                assert!(t.radius < last);
                last = t.radius;
            }
        }
    }

    /// The nosewheel kicked and left to settle with neutral pedals.
    struct Kicked {
        /// The kick's angle off where the caster had settled, degrees, and each tick's after it.
        start: f64,
        angles: Vec<f64>,
        /// The caster's largest angle either way, degrees.
        widest: f64,
        /// Ticks in which its stop took an impulse; the largest residual, m/s; the CG's fastest
        /// speed over the ground after the kick, m/s.
        stop_ticks: usize,
        residual: f64,
        fastest: f64,
    }

    impl Kicked {
        /// The largest angle off where it had settled from `from` s after the kick to `to` s.
        fn envelope(&self, from: f64, to: f64) -> f64 {
            let ticks = &self.angles[(from * 120.0) as usize..(to * 120.0) as usize];
            ticks.iter().fold(0.0, |m, a| a.abs().max(m))
        }
    }

    /// On the level with full fuel, straight at `knots` with neutral pedals and a PI hold on the
    /// throttle (at 0, parked on full brakes at idle); after 30 s the caster set `angle` degrees
    /// off where it had settled, within its stops, turning at `rate` rad/s, and 10 s more.
    fn kick(knots: f64, angle: f64, rate: f64) -> Kicked {
        let mut taxi = gate_taxi(0.0, 144.0, [0.0; 2]);
        let mut controls = neutral_controls();
        let target = knots * 1852.0 / 3600.0;
        if knots == 0.0 {
            (controls.brake_left, controls.brake_right) = (1.0, 1.0);
        }
        let limit = taxi.profile.steering.as_ref().unwrap().caster_limit_rad;
        let mut integral = 0.0;
        let mut settled = 0.0;
        let mut kicked = Kicked {
            start: 0.0,
            angles: Vec::new(),
            widest: 0.0,
            stop_ticks: 0,
            residual: 0.0,
            fastest: 0.0,
        };
        for tick in 0..40 * 120 {
            let throttle = TAXI + 0.4 * (target - taxi.ground_speed()) + 0.1 * integral;
            controls.throttle = if knots == 0.0 { IDLE } else { throttle.clamp(IDLE, FULL) };
            if controls.throttle == throttle {
                integral += (target - taxi.ground_speed()) * PHYSICS_DT;
            }
            if tick == 30 * 120 {
                settled = taxi.state.caster_angle;
                taxi.state.caster_angle = (settled + angle * DEG).clamp(-limit, limit);
                taxi.state.velocity[9] = rate;
                taxi.commit().unwrap();
                kicked.start = (taxi.state.caster_angle - settled) / DEG;
            }
            let substeps = taxi.tick(&controls).unwrap();
            if tick < 30 * 120 {
                continue;
            }
            let s = &taxi.state;
            kicked.angles.push((s.caster_angle - settled) / DEG);
            kicked.widest = kicked.widest.max(s.caster_angle.abs() / DEG);
            kicked.stop_ticks += substeps.iter().any(|(d, _)| d.impulses[9] != 0.0) as usize;
            kicked.residual = substeps.iter().fold(kicked.residual, |r, (d, _)| r.max(d.residual_mps));
            kicked.fastest = kicked.fastest.max(taxi.ground_speed());
        }
        kicked
    }

    /// flight-model-m7.md's shimmy gate, rolling: at 5, 15 and 30 kt a five degree kick either
    /// way with neutral pedals decays to 10% of itself within 5 s, and to 1% over the last 2.5 s
    /// of the 10 s after it (no sustained or growing oscillation), every substep inside the
    /// residual gate.
    #[test]
    fn a_kicked_nosewheel_settles_without_shimmy() {
        for knots in [5.0, 15.0, 30.0] {
            for angle in [5.0, -5.0] {
                let k = kick(knots, angle, 0.0);
                let windows: Vec<String> = (0..20)
                    .map(|w| format!("{:.3}", k.envelope(w as f64 * 0.5, (w + 1) as f64 * 0.5)))
                    .collect();
                eprintln!(
                    "{knots} kt, kicked {:+.1} deg: residual {:.1e} m/s; envelope each 0.5 s {}",
                    k.start,
                    k.residual,
                    windows.join(" ")
                );
                assert!((k.start - angle).abs() < 1e-9);
                assert!(k.envelope(5.0, 10.0) <= 0.1 * angle.abs(), "{knots} kt {angle}");
                assert!(k.envelope(7.5, 10.0) <= 0.01 * angle.abs(), "{knots} kt {angle}");
                assert!(k.residual <= 1e-6);
            }
        }
    }

    /// The same gate's stops and rest: at 5, 15 and 30 kt the caster kicked from 25 degrees
    /// towards each stop at 40 rad/s meets it, never passes it, and comes back to within 10%
    /// of the kick inside 5 s. Parked, a kick either way of 5 degrees, and of nothing at 3
    /// rad/s, stays bounded: the angle never grows past the kick as applied (a stationary tyre
    /// may hold it off centre) and the aircraft doesn't move.
    #[test]
    fn a_nosewheel_kicked_into_its_stops_or_parked_stays_bounded() {
        let limit = 30.0 + 1e-9;
        for knots in [5.0, 15.0, 30.0] {
            for side in [1.0, -1.0] {
                let k = kick(knots, 25.0 * side, 40.0 * side);
                eprintln!(
                    "{knots} kt, kicked {:+.1} deg at {:+} rad/s: stop {} ticks, widest {:.3} deg, envelope 5-10 s {:.4} deg, residual {:.1e} m/s",
                    k.start,
                    40.0 * side,
                    k.stop_ticks,
                    k.widest,
                    k.envelope(5.0, 10.0),
                    k.residual
                );
                assert!(k.stop_ticks > 0 && k.widest <= limit, "{knots} kt {side}");
                assert!(k.envelope(5.0, 10.0) <= 0.1 * k.start.abs(), "{knots} kt {side}");
                assert!(k.residual <= 1e-6);
            }
        }
        for (angle, rate) in [(5.0, 0.0), (-5.0, 0.0), (0.0, 3.0), (0.0, -3.0)] {
            let k = kick(0.0, angle, rate);
            let bound = k.envelope(0.0, 1.0);
            eprintln!(
                "parked, kicked {:+.1} deg at {rate:+} rad/s: within {bound:.3} deg, {:.3} deg at the end, fastest {:.1e} m/s, residual {:.1e} m/s",
                k.start,
                k.angles.last().unwrap(),
                k.fastest,
                k.residual
            );
            // Restated before candidate (f)'s gated run (m7-solver-convergence.md, "The parked
            // kick's check, for review"; the review, bus 43a9b027): against the kick as applied,
            // `k.start`, which is the nominal angle only to within a unit in its last place.
            assert!(k.envelope(1.0, 10.0) <= bound && bound <= k.start.abs().max(1.0), "{angle} {rate}");
            assert!(k.fastest <= 0.001 && k.residual <= 1e-6, "{angle} {rate}");
        }
    }

    /// Not a gate: the solver-convergence trial's look at the shimmy gate's parked kicks
    /// (m7-solver-convergence.md), in each mode of the test-only switch (as-is is the binding
    /// before (f), the gear plane (f) as bound), every angle in full.
    #[test]
    #[ignore = "trial; by hand"]
    fn trial_parked_kicks() {
        use crate::ground::assembly::trial::{MODE, Mode};
        // The harness's binding, then the adapter prototype's (production's `live::bind`), as
        // `the_shimmy_gates_pass_through_the_prototype` flies it.
        for (path, live) in [("harness", false), ("prototype", true)] {
            LIVE.set(live);
            for mode in [
                Mode::AsIs,
                Mode::Both,
                Mode::PlaneOnly,
                Mode::SignedOnly,
                Mode::EcefHeights,
                Mode::GearPlane,
            ] {
                MODE.with(|m| m.set(Some(mode)));
                for (angle, rate) in [(5.0, 0.0), (-5.0, 0.0), (0.0, 3.0), (0.0, -3.0)] {
                    let k = kick(0.0, angle, rate);
                    let bound = k.envelope(0.0, 1.0);
                    eprintln!(
                        "{path}, {mode:?}, parked, kicked {angle:+} deg at {rate:+} rad/s: start {:?}, first second {bound:?}, after {:?}, end {:?}, fastest {:e} m/s, residual {:e} m/s",
                        k.start,
                        k.envelope(1.0, 10.0),
                        k.angles.last().unwrap(),
                        k.fastest,
                        k.residual
                    );
                }
            }
        }
        LIVE.set(false);
    }

    /// Not a gate: under the switch's mode (`VFS_TRIAL_COMMON_PLANE`), the two parts of step 2's
    /// gate 3 that a failed parked kick stops before they run: the stops' and parked kicks,
    /// flown without the shimmy gate's assertions, and the energy gate, each through the
    /// prototype and production, which must be identical.
    #[test]
    #[ignore = "trial; by hand"]
    fn trial_kicks_and_energy_through_production() {
        fn kicks() {
            for knots in [5.0, 15.0, 30.0] {
                for side in [1.0, -1.0] {
                    kick(knots, 25.0 * side, 40.0 * side);
                }
            }
            for (angle, rate) in [(5.0, 0.0), (-5.0, 0.0), (0.0, 3.0), (0.0, -3.0)] {
                kick(0.0, angle, rate);
            }
        }
        the_same_through_production(&[
            ("shimmy into the stops, unasserted", kicks),
            ("energy", with_the_engine_off_the_contact_never_adds_energy),
        ]);
    }

    /// Straight on the level with full fuel at `knots` (0: settled at rest), the throttle's PI
    /// hold having brought it there over 25 s at `substeps` a tick (on the bumps gates' rough
    /// ground with `grass`, if any), then the engine cut: throttle closed and the shaft stopped.
    fn coasting(knots: f64, substeps: usize, grass: Option<Grass>) -> Taxi {
        let mut taxi = gate_taxi(0.0, 144.0, [0.0; 2]);
        taxi.substeps = substeps;
        taxi.ground = grass.map(|grass| rough(&taxi, grass));
        let mut controls = neutral_controls();
        let target = knots * 1852.0 / 3600.0;
        let mut integral = 0.0;
        for _ in 0..25 * 120 {
            let throttle = TAXI + 0.4 * (target - taxi.ground_speed()) + 0.1 * integral;
            controls.throttle = if knots == 0.0 { 0.0 } else { throttle.clamp(IDLE, FULL) };
            if controls.throttle == throttle {
                integral += (target - taxi.ground_speed()) * PHYSICS_DT;
            }
            taxi.tick(&controls).unwrap();
        }
        taxi.legacy.rpm = 0.0;
        // The adapter prototype's systems engine could relight; its mixture goes to cut-off.
        if let Some(running) = taxi.live.as_mut().and_then(|l| l.running.as_mut()) {
            running.engine.mixture = 0.0;
        }
        taxi
    }

    /// What [`work`] measured.
    struct Work {
        /// The largest share any substep's contact and brake work took of what the gate allows
        /// it, 1e-6 of the aircraft's kinetic energy or 1e-6 J (its translational energy here,
        /// a lower bound), and the work in all, J.
        share: f64,
        total: f64,
        /// Ticks ending with a tyre sliding, and with a main's brake holding its wheel.
        slides: usize,
        holds: usize,
    }

    /// `seconds` with `controls` and the throttle closed.
    fn work(taxi: &mut Taxi, controls: &Controls, seconds: f64) -> Work {
        let controls = Controls { throttle: 0.0, ..*controls };
        let mut work = Work { share: 0.0, total: 0.0, slides: 0, holds: 0 };
        for _ in 0..(seconds * 120.0) as usize {
            let mass = mass_properties(&taxi.aircraft, taxi.legacy.fuel).mass;
            let allowed = 1e-6 * (0.5 * mass * taxi.ground_speed().powi(2)).max(1.0);
            for (d, _) in taxi.tick(&controls).unwrap() {
                work.share = work.share.max(d.work_j / allowed);
                work.total += d.work_j;
            }
            work.slides += taxi.state.modes.tyre.contains(&false) as usize;
            work.holds += taxi.state.modes.brake[1..].contains(&true) as usize;
        }
        work
    }

    /// flight-model-m7.md: with the engine off, contact and brake work is never positive past
    /// 1e-6 of the step's energy (or 1e-6 J): touchdown, free rolling, full and differential
    /// brakes, and steering, at 0, 5, 15 and 30 kt. The trainer's brakes can't lock a rolling
    /// wheel on asphalt, so locked-wheel braking is a touchdown on full brakes, the wheels
    /// stopped and the tyres skidding until they spin up. The solver refuses such a substep, so
    /// each case must also run every substep through.
    #[test]
    fn with_the_engine_off_the_contact_never_adds_energy() {
        let brakes = Controls { brake_left: 1.0, brake_right: 1.0, ..neutral_controls() };
        let cases = [
            ("rolling free", neutral_controls()),
            ("full brakes", brakes),
            ("left brake", Controls { brake_left: 1.0, ..neutral_controls() }),
            ("full right pedal", Controls { rudder: 1.0, ..neutral_controls() }),
            ("right pedal and brake", Controls { rudder: 1.0, brake_right: 1.0, ..neutral_controls() }),
        ];
        let report = |knots: f64, name: &str, w: &Work, taxi: &Taxi| {
            eprintln!(
                "{knots} kt, {name}: work at most {:.2e} of its allowance, {:.1} J in all; a tyre sliding {} and a brake holding {} of 600 ticks; {:.2} m/s after 5 s",
                w.share,
                w.total,
                w.slides,
                w.holds,
                taxi.ground_speed()
            );
            assert!(w.share <= 1.0 && w.total <= 0.0, "{knots} kt {name}");
        };
        for knots in [0.0, 5.0, 15.0, 30.0] {
            let start = coasting(knots, 4, None);
            for (name, controls) in &cases {
                let mut taxi = start.clone();
                let w = work(&mut taxi, controls, 5.0);
                report(knots, name, &w, &taxi);
            }
            // Touchdown: 5 cm up, sinking at 0.5 m/s, the wheels stopped.
            for (name, controls) in [("touchdown", neutral_controls()), ("touchdown on full brakes", brakes)]
            {
                let mut taxi = start.clone();
                let up = taxi.up();
                taxi.state.position_ecef = add(taxi.state.position_ecef, scale(up, 0.05));
                for (i, sink) in scale(up, -0.5).iter().enumerate() {
                    taxi.state.velocity[i] += sink;
                }
                taxi.state.velocity[6..9].fill(0.0);
                taxi.commit().unwrap();
                let w = work(&mut taxi, &controls, 5.0);
                report(knots, name, &w, &taxi);
            }
        }
    }

    /// Full brakes throughout, from rest: 5 s at idle, the throttle run up to `throttle` over 5 s
    /// and that transient left 5 s to settle. Returns the aircraft and the controls.
    fn run_up(heading: f64, fuel: f64, grade: [f64; 2], throttle: f64) -> (Taxi, Controls) {
        let mut taxi = gate_taxi(heading, fuel, grade);
        let mut controls = neutral_controls();
        controls.brake_left = 1.0;
        controls.brake_right = 1.0;
        for tick in 0..15 * 120 {
            let ramp = ((tick as f64 / 120.0 - 5.0) / 5.0).clamp(0.0, 1.0);
            controls.throttle = IDLE + (throttle - IDLE) * ramp;
            taxi.tick(&controls).unwrap();
        }
        (taxi, controls)
    }

    /// The largest share of its declared limit any impulse took in a tick: each tyre's against
    /// its static disc, each brake's against its static capacity.
    fn share(substeps: &[(Diagnostics, [WheelLimit; 3])], multiplier: f64) -> f64 {
        let mut worst = 0.0f64;
        for (d, limits) in substeps {
            for (i, l) in limits.iter().enumerate() {
                let tyre = hypot(&d.impulses[3 * i..3 * i + 2]);
                let brake = d.impulses[3 * i + 2].abs();
                for (impulse, limit) in
                    [(tyre, l.normal_impulse_ns * l.static_mu), (brake, l.brake_impulse_ns * multiplier)]
                {
                    worst = worst.max(if limit > 0.0 {
                        impulse / limit
                    } else if impulse == 0.0 {
                        0.0
                    } else {
                        f64::INFINITY
                    });
                }
            }
        }
        worst
    }

    /// After `run_up`, 60 s more on the brakes. Every substep must solve inside the residual gate
    /// with the mains' tyres and brakes stuck and each impulse inside its limit; the CG may
    /// drift no more than 0.02 m across the plane nor move faster than 0.001 m/s.
    fn holds(heading: f64, fuel: f64, grade: [f64; 2], throttle: f64) {
        let (mut taxi, controls) = run_up(heading, fuel, grade, throttle);
        let up = taxi.up();
        let start = taxi.state.position_ecef;
        let (mut fastest, mut residual, mut worst) = (0.0f64, 0.0f64, 0.0f64);
        for _ in 0..60 * 120 {
            let substeps = taxi.tick(&controls).unwrap();
            let modes = taxi.state.modes;
            assert!(modes.tyre[1] && modes.tyre[2] && modes.brake[1] && modes.brake[2], "{modes:?}");
            residual = substeps.iter().fold(residual, |r, (d, _)| r.max(d.residual_mps));
            worst = worst.max(share(&substeps, taxi.profile.brake_static_multiplier));
            fastest = fastest.max(taxi.ground_speed());
        }
        let moved = sub(taxi.state.position_ecef, start);
        let drift = hypot(&sub(moved, scale(up, dot(moved, up))));
        eprintln!(
            "heading {heading} fuel {fuel} grade {grade:?} throttle {throttle}: {:.0} rpm, drift {drift:.2e} m, \
             fastest {fastest:.2e} m/s, residual {residual:.1e} m/s, impulses within {:.3} of their limits",
            taxi.legacy.rpm, worst
        );
        assert!(drift <= 0.02, "drift {drift} m");
        assert!(fastest <= 0.001, "speed {fastest} m/s");
        assert!(residual <= 1e-6);
        assert!(worst <= 1.0 + 1e-12, "an impulse took {worst} of its limit");
    }

    #[test]
    fn a_braked_trainer_holds_still_at_idle_and_with_no_fuel() {
        holds(0.0, 144.0, [0.0; 2], IDLE);
        // No fuel: the engine winds down and stops.
        holds(2.5, 0.0, [0.0; 2], IDLE);
    }

    #[test]
    fn a_braked_trainer_holds_still_at_run_up_and_full_power() {
        holds(1.2, 72.0, [0.0; 2], RUN_UP);
        holds(4.0, 144.0, [0.0; 2], FULL);
    }

    #[test]
    fn a_braked_trainer_holds_still_on_grades() {
        // Facing up 2% at full power; down 5% at run-up; across 5% and 2% at run-up and idle.
        holds(0.0, 144.0, [0.02, 0.0], FULL);
        holds(PI, 72.0, [0.05, 0.0], RUN_UP);
        holds(0.0, 144.0, [0.0, 0.05], RUN_UP);
        holds(0.5 * PI, 0.0, [0.02, 0.0], IDLE);
    }

    #[test]
    fn full_power_down_a_five_percent_grade_overpowers_the_brakes() {
        // Thrust and the grade together ask about 2 250 N of brakes that hold 2 147 N at most
        // (230 N m each, 1.4 times static, on 0.3 m wheels): the aircraft must roll forwards,
        // its brakes slipping inside their kinetic limit and its tyres rolling, not skidding.
        let (mut taxi, controls) = run_up(PI, 144.0, [0.05, 0.0], FULL);
        let up = taxi.up();
        let forward_body = rotate(taxi.state.attitude, [1.0, 0.0, 0.0]);
        let forward = unit(sub(forward_body, scale(up, dot(forward_body, up))));
        let start = taxi.state.position_ecef;
        for _ in 0..5 * 120 {
            let substeps = taxi.tick(&controls).unwrap();
            let modes = taxi.state.modes;
            assert!(!modes.brake[1] && !modes.brake[2] && modes.tyre[1] && modes.tyre[2], "{modes:?}");
            assert!(share(&substeps, 1.0) <= 1.0 + 1e-12);
        }
        let moved = sub(taxi.state.position_ecef, start);
        let ahead = dot(moved, forward);
        let across = hypot(&sub(sub(moved, scale(forward, ahead)), scale(up, dot(moved, up))));
        eprintln!("rolled {ahead:.2} m ahead, {across:.3} m across, at {:.2} m/s", taxi.ground_speed());
        assert!(ahead > 1.0 && across < 0.05 * ahead, "{ahead} m ahead, {across} m across");
    }

    /// What a run of the step-halving gate measured.
    #[derive(Debug)]
    struct Run {
        /// The CG's path over the ground, m, and the time, s, to the end of the tick in which
        /// its ground speed crossed the run's threshold.
        distance: f64,
        time: f64,
        /// The same at the crossing itself, the last tick taken as linear in speed.
        crossing_distance: f64,
        crossing_time: f64,
        /// How far the CG ended off the line it started along, m.
        across: f64,
        /// Whether any wheel left the ground; the largest residual, m/s.
        airborne: bool,
        residual: f64,
    }

    /// Ticks `taxi` with `controls` until its ground speed crosses `threshold` m/s, falling
    /// below it if it starts above, else reaching it; measured from where it is.
    fn run(taxi: &mut Taxi, controls: &Controls, threshold: f64) -> Run {
        let up = taxi.up();
        let forward_body = rotate(taxi.state.attitude, [1.0, 0.0, 0.0]);
        let forward = unit(sub(forward_body, scale(up, dot(forward_body, up))));
        let falling = taxi.ground_speed() >= threshold;
        let done =
            |t: &Taxi| if falling { t.ground_speed() < threshold } else { t.ground_speed() >= threshold };
        let start = taxi.state.position_ecef;
        let mut last = start;
        let mut r = Run {
            distance: 0.0,
            time: 0.0,
            crossing_distance: 0.0,
            crossing_time: 0.0,
            across: 0.0,
            airborne: false,
            residual: 0.0,
        };
        let (mut chord, mut before) = (0.0, taxi.ground_speed());
        while !done(taxi) {
            assert!(r.time < 120.0, "{r:?}");
            before = taxi.ground_speed();
            for (d, limits) in taxi.tick(controls).unwrap() {
                r.residual = r.residual.max(d.residual_mps);
                r.airborne |= limits.iter().any(|l| l.normal_impulse_ns == 0.0);
            }
            chord = hypot(&sub(taxi.state.position_ecef, last));
            r.distance += chord;
            last = taxi.state.position_ecef;
            r.time += PHYSICS_DT;
        }
        let past = (taxi.ground_speed() - threshold) / (taxi.ground_speed() - before);
        r.crossing_time = r.time - past * PHYSICS_DT;
        r.crossing_distance = r.distance - past * chord;
        let moved = sub(last, start);
        let ahead = dot(moved, forward);
        r.across = hypot(&sub(sub(moved, scale(forward, ahead)), scale(up, dot(moved, up))));
        r
    }

    /// m7-substep-halving.md's stopping run: straight at 30 kt, the engine cut and both
    /// brakes full until the CG's ground speed first falls below 0.05 m/s.
    fn stopping(substeps: usize) -> Run {
        let mut taxi = coasting(30.0, substeps, None);
        let controls = Controls { brake_left: 1.0, brake_right: 1.0, throttle: 0.0, ..neutral_controls() };
        run(&mut taxi, &controls, 0.05)
    }

    /// Its ground roll: braked from rest, 5 s at idle and 5 s at full throttle, then the brakes
    /// released until the ground speed first reaches 51 kt.
    fn ground_roll(substeps: usize) -> Run {
        let mut taxi = Taxi::new(0.0, 144.0, [0.0; 2]).unwrap();
        taxi.substeps = substeps;
        let mut controls =
            Controls { brake_left: 1.0, brake_right: 1.0, throttle: IDLE, ..neutral_controls() };
        for tick in 0..10 * 120 {
            controls.throttle = if tick < 5 * 120 { IDLE } else { FULL };
            taxi.tick(&controls).unwrap();
        }
        (controls.brake_left, controls.brake_right) = (0.0, 0.0);
        run(&mut taxi, &controls, 51.0 * 1852.0 / 3600.0)
    }

    /// flight-model-m7.md: halving the contact step from 1/480 to 1/960 s changes the stopping
    /// distance and the ground-roll time by no more than 2%, every substep inside the residual
    /// gate. The runs were defined before either was run (m7-substep-halving.md).
    #[test]
    fn halving_the_contact_step_changes_stopping_and_the_ground_roll_by_under_two_percent() {
        let [stop4, stop8, roll4, roll8] = [stopping(4), stopping(8), ground_roll(4), ground_roll(8)];
        for (name, r) in [("stop, 4", &stop4), ("stop, 8", &stop8), ("roll, 4", &roll4), ("roll, 8", &roll8)]
        {
            eprintln!(
                "{name} substeps: {:.6} m in {:.4} s (crossing at {:.6} m, {:.6} s), {:.3} m across, a wheel off the ground {}, residual {:.1e} m/s",
                r.distance, r.time, r.crossing_distance, r.crossing_time, r.across, r.airborne, r.residual
            );
        }
        let change = |fine: f64, coarse: f64| fine / coarse - 1.0;
        eprintln!(
            "halved: stopping distance {:+.2e}, time {:+.2e}; ground roll time {:+.2e}, distance {:+.2e}; at the crossings {:+.2e}, {:+.2e}; {:+.2e}, {:+.2e}",
            change(stop8.distance, stop4.distance),
            change(stop8.time, stop4.time),
            change(roll8.time, roll4.time),
            change(roll8.distance, roll4.distance),
            change(stop8.crossing_distance, stop4.crossing_distance),
            change(stop8.crossing_time, stop4.crossing_time),
            change(roll8.crossing_time, roll4.crossing_time),
            change(roll8.crossing_distance, roll4.crossing_distance)
        );
        assert!(change(stop8.distance, stop4.distance).abs() <= 0.02);
        assert!(change(roll8.time, roll4.time).abs() <= 0.02);
        assert!([&stop4, &stop8, &roll4, &roll8].iter().all(|r| r.residual <= 1e-6));
    }

    /// The bumps gates' roughness seed (m7-bumps-and-materials.md).
    const SEED: u64 = 0x4d375f62756d7073;

    fn rough(taxi: &Taxi, grass: Grass) -> Ground {
        Ground::new(SEED, grass, &taxi.profile).unwrap()
    }

    /// One tick of a rough run.
    #[derive(Clone, Copy, Debug)]
    struct Ride {
        /// The CG's chart position and ground speed, m/s, at the tick's end.
        chart: [f64; 2],
        speed: f64,
        /// The CG's vertical acceleration over the tick, m/s².
        accel: f64,
        /// Each strut's least and most load over the substeps, N.
        loads: [[f64; 2]; 3],
        /// A wheel without load in a substep; a strut past its travel at the tick's end; a
        /// tyre sliding at the tick's end.
        unloaded: bool,
        past_travel: bool,
        sliding: bool,
        residual: f64,
        throttle: f64,
        /// Each tyre's static friction coefficient in the last substep.
        mu: [f64; 3],
    }

    /// Straight at `knots` with neutral pedals under the steering gate's throttle hold, from
    /// wherever `taxi` is, for `seconds`; every substep must solve.
    fn drive(taxi: &mut Taxi, knots: f64, seconds: f64) -> Vec<Ride> {
        let target = knots * 1852.0 / 3600.0;
        let mut controls = neutral_controls();
        let up = taxi.up();
        let h = 1.0 / (120.0 * taxi.substeps as f64);
        let vertical = |t: &Taxi| dot([t.state.velocity[0], t.state.velocity[1], t.state.velocity[2]], up);
        let mut before = vertical(taxi);
        let mut integral = 0.0;
        let mut rides = Vec::new();
        for _ in 0..(seconds * 120.0) as usize {
            let throttle = TAXI + 0.4 * (target - taxi.ground_speed()) + 0.1 * integral;
            controls.throttle = throttle.clamp(IDLE, FULL);
            if controls.throttle == throttle {
                integral += (target - taxi.ground_speed()) * PHYSICS_DT;
            }
            let substeps = taxi.tick(&controls).unwrap();
            let now = vertical(taxi);
            let mut loads = [[f64::INFINITY, 0.0]; 3];
            for (_, limits) in &substeps {
                for (load, limit) in loads.iter_mut().zip(limits) {
                    let n = limit.normal_impulse_ns / h;
                    *load = [load[0].min(n), load[1].max(n)];
                }
            }
            let depths = taxi.strut_depths().unwrap();
            let past_travel = (0..3).any(|i| depths[i].is_some_and(|d| d > taxi.aircraft.gear[i].max_travel));
            rides.push(Ride {
                chart: taxi.chart(),
                speed: taxi.ground_speed(),
                accel: (now - before) / PHYSICS_DT,
                loads,
                unloaded: loads.iter().any(|l| l[0] == 0.0),
                past_travel,
                sliding: taxi.state.modes.tyre.contains(&false),
                residual: substeps.iter().fold(0.0f64, |r, (d, _)| r.max(d.residual_mps)),
                throttle: controls.throttle,
                mu: substeps.last().unwrap().1.map(|l| l.static_mu),
            });
            before = now;
        }
        rides
    }

    /// Over `rides`: the vertical acceleration's RMS, the mean speed and throttle, ticks with
    /// a wheel unloaded and with a tyre sliding, each strut's load range, whether a strut
    /// passed its travel, and the largest residual.
    struct Summary {
        accel_rms: f64,
        speed: f64,
        throttle: f64,
        unloaded: usize,
        sliding: usize,
        loads: [[f64; 2]; 3],
        past_travel: bool,
        residual: f64,
    }

    impl Summary {
        fn line(&self) -> String {
            format!(
                "vertical {:.3} m/s² RMS at {:.3} m/s, throttle {:.3}; loads {:.0?} N; {} ticks unloaded, {} sliding; past travel {}; residual {:.1e} m/s",
                self.accel_rms,
                self.speed,
                self.throttle,
                self.loads,
                self.unloaded,
                self.sliding,
                self.past_travel,
                self.residual
            )
        }
    }

    fn summary(rides: &[Ride]) -> Summary {
        let n = rides.len() as f64;
        let mut loads = [[f64::INFINITY, 0.0]; 3];
        for r in rides {
            for (load, l) in loads.iter_mut().zip(r.loads) {
                *load = [load[0].min(l[0]), load[1].max(l[1])];
            }
        }
        Summary {
            accel_rms: (rides.iter().map(|r| r.accel * r.accel).sum::<f64>() / n).sqrt(),
            speed: rides.iter().map(|r| r.speed).sum::<f64>() / n,
            throttle: rides.iter().map(|r| r.throttle).sum::<f64>() / n,
            unloaded: rides.iter().filter(|r| r.unloaded).count(),
            sliding: rides.iter().filter(|r| r.sliding).count(),
            loads,
            past_travel: rides.iter().any(|r| r.past_travel),
            residual: rides.iter().fold(0.0f64, |m, r| m.max(r.residual)),
        }
    }

    /// m7-bumps-and-materials.md, suspension response: straight at 5, 15 and 30 kt on rough
    /// asphalt and rough grass, 20 s measured after 10 s: every substep solved within the
    /// residual gate, no strut past its travel, no wheel unloaded on asphalt, and the CG's
    /// vertical acceleration greater on grass than on asphalt at each speed.
    #[test]
    fn bumps_shake_grass_harder_than_asphalt_and_asphalt_keeps_every_wheel_loaded() {
        for knots in [5.0, 15.0, 30.0] {
            let mut rms = [0.0; 2];
            for (k, grass) in [Grass::Nowhere, Grass::Everywhere].into_iter().enumerate() {
                let mut taxi = gate_taxi(0.0, 144.0, [0.0; 2]);
                taxi.ground = Some(rough(&taxi, grass));
                let rides = drive(&mut taxi, knots, 30.0);
                let s = summary(&rides[10 * 120..]);
                eprintln!("{knots} kt on {}: {}", if k == 0 { "asphalt" } else { "grass" }, s.line());
                assert!(s.residual <= 1e-6 && !s.past_travel, "{knots} kt {grass:?}");
                if k == 0 {
                    assert_eq!(s.unloaded, 0, "{knots} kt on asphalt");
                }
                rms[k] = s.accel_rms;
            }
            assert!(rms[1] > rms[0], "{knots} kt: {rms:?}");
        }
    }

    /// The energy gate's bound on rough grass, from 5, 15 and 30 kt with the engine cut: 5 s
    /// rolling free and 5 s on full brakes.
    #[test]
    fn on_rough_grass_with_the_engine_off_the_contact_never_adds_energy() {
        let brakes = Controls { brake_left: 1.0, brake_right: 1.0, ..neutral_controls() };
        for knots in [5.0, 15.0, 30.0] {
            let start = coasting(knots, 4, Some(Grass::Everywhere));
            for (name, controls) in [("rolling free", neutral_controls()), ("full brakes", brakes)] {
                let mut taxi = start.clone();
                let w = work(&mut taxi, &controls, 5.0);
                eprintln!(
                    "rough grass, {knots} kt, {name}: work at most {:.2e} of its allowance, {:.1} J in all; a tyre sliding {} and a brake holding {} of 600 ticks; {:.2} m/s after 5 s",
                    w.share,
                    w.total,
                    w.slides,
                    w.holds,
                    taxi.ground_speed()
                );
                assert!(w.share <= 1.0 && w.total <= 0.0, "{knots} kt {name}");
            }
        }
    }

    /// The edges of the crossing gates: through (0, 250) m, crossed by a path due north at 90
    /// or 30 degrees to the edge.
    fn edge(crossing_deg: f64) -> Grass {
        let off = (90.0 - crossing_deg) * DEG;
        Grass::Beyond { point: [0.0, 250.0], normal: [off.sin(), off.cos()] }
    }

    /// Boundary continuity, the surface: every centimetre over 40 m of a line due north
    /// through the edge, at 90 and 30 degrees to it, the height steps by no more than the 0.04
    /// grade over the spacing, the field's grade stays within 0.04 (the normal's tilt within
    /// atan 0.04), and the material changes once.
    #[test]
    fn the_rough_surface_is_continuous_across_a_material_edge() {
        let taxi = Taxi::new(0.0, 144.0, [0.0; 2]).unwrap();
        for crossing in [90.0, 30.0] {
            let ground = rough(&taxi, edge(crossing));
            let bound: Vec<Bound> =
                (0..=4000).map(|i| ground.at([0.0, 230.0 + 0.01 * i as f64]).unwrap()).collect();
            let step = bound.windows(2).fold(0.0f64, |m, w| m.max((w[1].height_m - w[0].height_m).abs()));
            let grade = bound.iter().fold(0.0f64, |m, b| m.max(hypot(&b.gradient)));
            let changes = bound.windows(2).filter(|w| w[0].grass != w[1].grass).count();
            eprintln!(
                "crossing at {crossing} deg: largest height step {step:.3e} m over 1 cm, largest grade {grade:.4}, {changes} material change"
            );
            assert!(step <= 0.04 * 0.01 + 1e-12 && grade <= 0.04 && changes == 1, "{crossing}");
            assert!(!bound[0].grass && bound[4000].grass);
        }
    }

    /// Boundary continuity, the aircraft: straight at 15 kt on rough asphalt across the edge
    /// onto rough grass, at 90 and 30 degrees to it, until the CG is 40 m past it: every
    /// substep solved, no tyre sliding, no wheel unloaded. The run starts from rest 250 m short
    /// of the edge and is judged from 20 s, at speed, before any wheel crosses (the user's
    /// decision, 7 December 2026); the start, where the harness sets the aircraft down with its
    /// nosewheel clear, is reported and must still solve.
    #[test]
    fn crossing_onto_rough_grass_at_fifteen_knots_keeps_hold_of_every_wheel() {
        for crossing in [90.0, 30.0] {
            let mut taxi = gate_taxi(0.0, 144.0, [0.0; 2]);
            let grass = edge(crossing);
            taxi.ground = Some(rough(&taxi, grass));
            let Grass::Beyond { point, normal } = grass else { unreachable!() };
            let distance = |xy: [f64; 2]| (xy[0] - point[0]) * normal[0] + (xy[1] - point[1]) * normal[1];
            let rides = drive(&mut taxi, 15.0, 50.0);
            assert!(distance(rides.last().unwrap().chart) > 40.0);
            let settled = &rides[20 * 120..];
            let window = |from: f64, to: f64| -> Vec<Ride> {
                settled.iter().copied().filter(|r| (from..to).contains(&distance(r.chart))).collect()
            };
            let crossings: Vec<f64> = (0..3)
                .map(|i| {
                    let tick = rides.iter().position(|r| r.mu[i] == GRASS_FRICTION).unwrap();
                    tick as f64 / 120.0
                })
                .collect();
            let (before, across, after) = (window(-30.0, -8.0), window(-8.0, 8.0), window(8.0, 40.0));
            let (start, judged) = (summary(&rides[..20 * 120]), summary(settled));
            eprintln!(
                "crossing at {crossing} deg: each wheel onto grass at {crossings:.3?} s; drift east {:.2} m; \
                 before {}; across {}; after {}; from 20 s: {} ticks sliding, {} unloaded, residual {:.1e} m/s; \
                 the first 20 s: {} ticks sliding, {} unloaded, residual {:.1e} m/s",
                rides.last().unwrap().chart[0],
                summary(&before).line(),
                summary(&across).line(),
                summary(&after).line(),
                judged.sliding,
                judged.unloaded,
                judged.residual,
                start.sliding,
                start.unloaded,
                start.residual
            );
            assert!(crossings.iter().all(|&t| t > 20.0), "{crossing}");
            assert!(judged.sliding == 0 && judged.unloaded == 0 && judged.residual <= 1e-6, "{crossing}");
            assert!(start.residual <= 1e-6, "{crossing}");
        }
    }

    /// Parked on rough grass: the static hold's gates at idle on full brakes, 5 s to settle
    /// then 60 s held.
    #[test]
    fn parked_on_rough_grass_a_braked_trainer_holds_still() {
        let mut taxi = gate_taxi(0.0, 144.0, [0.0; 2]);
        taxi.ground = Some(rough(&taxi, Grass::Everywhere));
        let controls = Controls { brake_left: 1.0, brake_right: 1.0, throttle: IDLE, ..neutral_controls() };
        for _ in 0..5 * 120 {
            taxi.tick(&controls).unwrap();
        }
        let up = taxi.up();
        let start = taxi.state.position_ecef;
        let (mut fastest, mut residual, mut worst) = (0.0f64, 0.0f64, 0.0f64);
        for _ in 0..60 * 120 {
            let substeps = taxi.tick(&controls).unwrap();
            residual = substeps.iter().fold(residual, |r, (d, _)| r.max(d.residual_mps));
            worst = worst.max(share(&substeps, taxi.profile.brake_static_multiplier));
            fastest = fastest.max(taxi.ground_speed());
        }
        let moved = sub(taxi.state.position_ecef, start);
        let drift = hypot(&sub(moved, scale(up, dot(moved, up))));
        eprintln!(
            "parked on rough grass: drift {drift:.2e} m, fastest {fastest:.2e} m/s, residual {residual:.1e} m/s, impulses within {worst:.3} of their limits"
        );
        assert!(drift <= 0.02 && fastest <= 0.001 && residual <= 1e-6 && worst <= 1.0 + 1e-12);
    }

    /// The heading of the airframe's nose over the chart, radians clockwise from north.
    fn heading(taxi: &Taxi) -> f64 {
        let (east, north) = taxi.chart_axes();
        let nose = rotate(taxi.state.attitude, [1.0, 0.0, 0.0]);
        dot(nose, east).atan2(dot(nose, north))
    }

    /// Runs `ticks` with `controls`, every substep solving, and returns each tick's frame.
    fn observed(taxi: &mut Taxi, controls: &Controls, ticks: usize) -> Vec<GroundHandlingFrame> {
        (0..ticks)
            .map(|_| {
                taxi.tick(controls).unwrap();
                taxi.observe(controls).unwrap()
            })
            .collect()
    }

    /// m7-frame-observations.md, checks 1, 2, 3 and 6: parked, rolling, braking from 15 kt,
    /// and lifted clear.
    #[test]
    fn frames_report_contact_load_slip_and_brakes() {
        // 1. Parked on full brakes at idle.
        let brakes = Controls { brake_left: 1.0, brake_right: 1.0, throttle: IDLE, ..neutral_controls() };
        let mut taxi = Taxi::new(0.0, 144.0, [0.0; 2]).unwrap();
        let frame = observed(&mut taxi, &brakes, 5 * 120).pop().unwrap();
        let weight = mass_properties(&taxi.aircraft, taxi.legacy.fuel).mass * 9.80665;
        let load: f64 = frame.wheels.iter().map(|w| w.normal_load_n).sum();
        eprintln!(
            "parked: loads {:.0?} N against a weight of {weight:.0} N; {frame:?}",
            frame.wheels.iter().map(|w| w.normal_load_n).collect::<Vec<_>>()
        );
        assert!((load / weight - 1.0).abs() <= 0.05);
        for (i, w) in frame.wheels.iter().enumerate() {
            assert!(w.contact && w.material == Some(GroundMaterial::Asphalt) && w.material_inferred, "{w:?}");
            assert!(
                w.longitudinal_slip_ratio.abs() <= 1e-3 && w.lateral_slip_speed_mps.abs() <= 1e-3,
                "{w:?}"
            );
            assert!(w.steering_angle_rad.abs() <= 0.01, "{w:?}");
            let braked = if i == 0 { BrakeMode::Released } else { BrakeMode::Holding };
            assert_eq!(w.brake_mode, braked, "{w:?}");
        }
        // 2. Straight at 15 kt, then 3. the engine cut and full brakes.
        let mut taxi = coasting(15.0, 4, None);
        let rolling = taxi.observe(&neutral_controls()).unwrap();
        eprintln!("rolling at 15 kt: {rolling:?}");
        for w in &rolling.wheels {
            assert!(w.contact && w.brake_mode == BrakeMode::Released, "{w:?}");
            assert!(w.longitudinal_slip_ratio.abs() <= 1e-3, "{w:?}");
        }
        let full = Controls { brake_left: 1.0, brake_right: 1.0, ..neutral_controls() };
        let (mut sliding, mut worst) = (0, 0.0f64);
        for _ in 0..15 * 120 {
            taxi.tick(&full).unwrap();
            let frame = taxi.observe(&full).unwrap();
            if taxi.ground_speed() > 1.0 {
                for w in &frame.wheels[1..] {
                    assert_eq!(w.brake_mode, BrakeMode::Sliding, "{w:?}");
                    worst = worst.max(w.longitudinal_slip_ratio.abs());
                }
                sliding += 1;
            }
        }
        let stopped = taxi.observe(&full).unwrap();
        eprintln!(
            "braking from 15 kt: {sliding} ticks above 1 m/s, the mains' brakes sliding and their slip ratio at most {worst:.1e}; stopped at {:.4} m/s: {:?}",
            taxi.ground_speed(),
            stopped.wheels.iter().map(|w| w.brake_mode).collect::<Vec<_>>()
        );
        assert!(sliding > 0 && worst <= 1e-3);
        assert!(stopped.wheels[1..].iter().all(|w| w.brake_mode == BrakeMode::Holding));
        // 6. Lifted 1 m.
        let mut taxi = Taxi::new(0.0, 144.0, [0.0; 2]).unwrap();
        let up = taxi.up();
        taxi.state.position_ecef = add(taxi.state.position_ecef, scale(up, 1.0));
        let clear = taxi.observe(&neutral_controls()).unwrap();
        for w in &clear.wheels {
            assert!(!w.contact && w.material.is_none() && w.normal_load_n == 0.0, "{w:?}");
            assert!(w.longitudinal_slip_ratio == 0.0 && w.lateral_slip_speed_mps == 0.0, "{w:?}");
        }
    }

    /// m7-frame-observations.md, checks 4 and 5: a touchdown's skid as the wheels spin up,
    /// and full right pedal at 5 kt.
    #[test]
    fn frames_report_a_touchdown_skid_and_the_nosewheel_steering() {
        let mut taxi = coasting(15.0, 4, None);
        let up = taxi.up();
        taxi.state.position_ecef = add(taxi.state.position_ecef, scale(up, 0.05));
        for (i, sink) in scale(up, -0.5).iter().enumerate() {
            taxi.state.velocity[i] += sink;
        }
        taxi.state.velocity[6..9].fill(0.0);
        let controls = Controls { throttle: 0.0, ..neutral_controls() };
        let frames = observed(&mut taxi, &controls, 2 * 120);
        let first = frames.iter().position(|f| f.wheels.iter().any(|w| w.contact)).unwrap();
        for f in &frames[..first] {
            assert!(f.wheels.iter().all(|w| !w.contact && w.normal_load_n == 0.0));
        }
        let mut touching = [None; 3];
        for (t, f) in frames.iter().enumerate() {
            for (i, w) in f.wheels.iter().enumerate() {
                if w.contact && touching[i].is_none() {
                    touching[i] = Some((t, w.longitudinal_slip_ratio));
                }
            }
        }
        let settled =
            frames.iter().rposition(|f| f.wheels.iter().any(|w| w.longitudinal_slip_ratio.abs() > 1e-3));
        eprintln!(
            "touchdown at 15 kt: first contact at tick {first}; each wheel's first tick and slip ratio {touching:.3?}; the last tick with a slip ratio past 1e-3 {settled:?}"
        );
        for main in &touching[1..] {
            assert!(main.unwrap().1 < -0.5);
        }
        assert!(settled.is_none_or(|t| t < first + 120));
        // Full right pedal at 5 kt, as the steering gate holds it: 20 s straight, then the
        // pedal, the throttle holding 5 kt throughout.
        let mut taxi = Taxi::new(0.0, 144.0, [0.0; 2]).unwrap();
        let mut controls = neutral_controls();
        let mut integral = 0.0;
        let (mut turned, mut frame) = (0.0, None);
        for tick in 0..30 * 120 {
            if tick == 20 * 120 {
                controls.rudder = 1.0;
            }
            let before = heading(&taxi);
            let error = FIVE_KT - taxi.ground_speed();
            let throttle = TAXI + 0.4 * error + 0.1 * integral;
            controls.throttle = throttle.clamp(IDLE, FULL);
            if controls.throttle == throttle {
                integral += error * PHYSICS_DT;
            }
            taxi.tick(&controls).unwrap();
            frame = Some(taxi.observe(&controls).unwrap());
            if tick >= 20 * 120 {
                // The change over the tick, wrapped into (-pi, pi].
                let change = heading(&taxi) - before;
                turned += change - 2.0 * PI * (change / (2.0 * PI)).round();
            }
        }
        let frame = frame.unwrap();
        eprintln!(
            "full right pedal at 5 kt: nosewheel steering {:.4} rad, heading changed {turned:.3} rad in 10 s",
            frame.wheels[0].steering_angle_rad
        );
        assert!(frame.wheels[0].steering_angle_rad > 0.0 && turned > 0.0);
        assert!(frame.wheels[1..].iter().all(|w| w.steering_angle_rad == 0.0));
    }

    /// Every bit of a public state the legacy evaluator advances: the 25 packed words, the
    /// clock, the systems and flight-model state, and the contact and crash flags.
    fn bits(s: &SimulationState) -> String {
        let words: Vec<u64> = crate::dynamics::pack(s).iter().chain([&s.time]).map(|v| v.to_bits()).collect();
        format!("{words:x?} {:?} {:?} {} {}", s.systems, s.flight_model, s.contact_mode, s.crashed)
    }

    fn memory(taxi: &Taxi) -> String {
        format!("{:?}", taxi.live.as_ref().unwrap().memory)
    }

    /// docs/design/m7-adapter-prototype.md, check 1: trimmed at 1 000 m and 50 m/s, 60 s of
    /// elevator, aileron, rudder and throttle inputs. Every tick is the legacy airborne
    /// advance's, bit for bit, and the ground memory stays as it was.
    #[test]
    fn the_prototype_flies_the_legacy_airborne_path_bit_for_bit() {
        let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let initial = InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl: 1000.0,
            airspeed: 50.0,
            fuel: Some(144.0),
            ..Default::default()
        };
        let trim = crate::trim::trim_aircraft(&taxi.aircraft, &taxi.env, &initial).unwrap();
        let held = taxi.live.as_ref().unwrap().memory.clone();
        taxi.resume(trim.state.clone(), held).unwrap();
        let held = memory(&taxi);
        let (mut lowest, mut highest) = (f64::INFINITY, 0.0f64);
        for tick in 0..60 * 120 {
            let t = tick as f64 / 120.0;
            let c = trim.controls;
            let controls = checked_controls(&Controls {
                elevator: c.elevator + 0.05 * (0.5 * t).sin(),
                aileron: c.aileron + 0.1 * (0.7 * t).sin(),
                rudder: c.rudder + 0.1 * (0.3 * t).sin(),
                throttle: (c.throttle + 0.1 * (0.2 * t).sin()).clamp(0.0, 1.0),
                ..c
            })
            .unwrap();
            let expected =
                advance_with_autopilot(&taxi.legacy, &controls, &taxi.env, &taxi.aircraft, PHYSICS_DT, false)
                    .unwrap();
            assert!(taxi.tick(&controls).unwrap().is_empty(), "tick {tick} entered contact mode");
            assert_eq!(bits(&taxi.legacy), bits(&expected), "tick {tick}");
            assert_eq!(memory(&taxi), held, "tick {tick}");
            let altitude = from_ecef(taxi.legacy.position).altitude;
            (lowest, highest) = (lowest.min(altitude), highest.max(altitude));
        }
        eprintln!("airborne 60 s between {lowest:.1} and {highest:.1} m, every tick the legacy advance's");
    }

    /// Check 2's run: 5 s parked on full brakes at idle, then the brakes off and the steering
    /// gate's 5 kt hold, full right pedal from 20 s. The controls for `tick`.
    fn scripted(taxi: &Taxi, tick: usize, integral: &mut f64) -> Controls {
        let mut controls = neutral_controls();
        if tick < 5 * 120 {
            controls.throttle = IDLE;
            (controls.brake_left, controls.brake_right) = (1.0, 1.0);
            return controls;
        }
        let error = FIVE_KT - taxi.ground_speed();
        let throttle = TAXI + 0.4 * error + 0.1 * *integral;
        controls.throttle = throttle.clamp(IDLE, FULL);
        if controls.throttle == throttle {
            *integral += error * PHYSICS_DT;
        }
        if tick >= 20 * 120 {
            controls.rudder = 1.0;
        }
        controls
    }

    /// Check 2: a taxi made at 10 s from only the first's public state and ground memory (and
    /// the hold's integral) matches it bit for bit at every tick to 30 s.
    #[test]
    fn the_prototype_resumes_from_the_public_state_and_memory_alone() {
        let mut first = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let mut second: Option<Taxi> = None;
        let (mut integral, mut copied) = (0.0, 0.0);
        let mut residual = 0.0f64;
        for tick in 0..30 * 120 {
            if tick == 10 * 120 {
                let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
                taxi.resume(first.legacy.clone(), first.live.as_ref().unwrap().memory.clone()).unwrap();
                second = Some(taxi);
                copied = integral;
            }
            let controls = scripted(&first, tick, &mut integral);
            let substeps = first.tick(&controls).unwrap();
            residual = substeps.iter().fold(residual, |r, (d, _)| r.max(d.residual_mps));
            if let Some(taxi) = &mut second {
                let controls = scripted(taxi, tick, &mut copied);
                taxi.tick(&controls).unwrap();
                assert_eq!(bits(&taxi.legacy), bits(&first.legacy), "tick {tick}");
                assert_eq!(memory(taxi), memory(&first), "tick {tick}");
            }
        }
        eprintln!(
            "resumed at 10 s: identical to 30 s; {:.2} m/s at the end, caster {:.3} rad, {:.0} rpm, residual {residual:.1e} m/s",
            first.ground_speed(),
            first.state.caster_angle,
            first.legacy.rpm
        );
        assert!(residual <= 1e-6);
    }

    /// Check 3: a fault injected at the third substep of the tick at 10 s fails it and leaves
    /// the public state and memory as they were; the next tick then matches a twin's that never
    /// tried it.
    #[test]
    fn a_failed_prototype_tick_changes_nothing() {
        let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let mut integral = 0.0;
        for tick in 0..10 * 120 {
            let controls = scripted(&taxi, tick, &mut integral);
            taxi.tick(&controls).unwrap();
        }
        let mut twin = taxi.clone();
        let controls = scripted(&taxi, 10 * 120, &mut integral);
        let before = (bits(&taxi.legacy), memory(&taxi));
        taxi.live.as_mut().unwrap().fault_at_substep = Some(2);
        assert!(taxi.tick(&controls).is_err());
        assert_eq!((bits(&taxi.legacy), memory(&taxi)), before);
        taxi.live.as_mut().unwrap().fault_at_substep = None;
        taxi.tick(&controls).unwrap();
        twin.tick(&controls).unwrap();
        assert_eq!(bits(&taxi.legacy), bits(&twin.legacy));
        assert_eq!(memory(&taxi), memory(&twin));
    }

    /// Check 4: the harness's gates through the prototype, their assertions unchanged.
    #[test]
    fn the_static_hold_gates_pass_through_the_prototype() {
        through_the_prototype(&[
            a_braked_trainer_holds_still_at_idle_and_with_no_fuel,
            a_braked_trainer_holds_still_at_run_up_and_full_power,
            a_braked_trainer_holds_still_on_grades,
        ]);
    }

    #[test]
    fn the_steering_gate_passes_through_the_prototype() {
        through_the_prototype(&[full_pedal_at_five_knots_turns_inside_its_windows]);
    }

    #[test]
    fn the_shimmy_gates_pass_through_the_prototype() {
        through_the_prototype(&[
            a_kicked_nosewheel_settles_without_shimmy,
            a_nosewheel_kicked_into_its_stops_or_parked_stays_bounded,
        ]);
    }

    #[test]
    fn the_energy_gate_passes_through_the_prototype() {
        through_the_prototype(&[with_the_engine_off_the_contact_never_adds_energy]);
    }

    /// Check 5: on the crossing gate's rough ground, the edge at 30 degrees, under its 15 kt
    /// hold for 50 s, a taxi made from only the first's public state and memory (and the hold's
    /// integral) 1 s before the first wheel reaches grass matches it bit for bit through every
    /// wheel's crossing to the end.
    #[test]
    fn the_prototype_resumes_across_a_material_edge_on_bumps() {
        let start = || {
            let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
            taxi.ground = Some(rough(&taxi, edge(30.0)));
            taxi
        };
        // `drive`'s hold, a tick at a time.
        let hold = |taxi: &Taxi, integral: &mut f64| {
            let target = 15.0 * 1852.0 / 3600.0;
            let throttle = TAXI + 0.4 * (target - taxi.ground_speed()) + 0.1 * *integral;
            let mut controls = neutral_controls();
            controls.throttle = throttle.clamp(IDLE, FULL);
            if controls.throttle == throttle {
                *integral += (target - taxi.ground_speed()) * PHYSICS_DT;
            }
            controls
        };
        let mut first = start();
        let mut integral = 0.0;
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut crossings = [None; 3];
        let mut residual = 0.0f64;
        for tick in 0..50 * 120 {
            before.push((first.legacy.clone(), first.live.as_ref().unwrap().memory.clone(), integral));
            let controls = hold(&first, &mut integral);
            let substeps = first.tick(&controls).unwrap();
            residual = substeps.iter().fold(residual, |r, (d, _)| r.max(d.residual_mps));
            for (i, crossed) in crossings.iter_mut().enumerate() {
                if crossed.is_none() && substeps.last().unwrap().1[i].static_mu == GRASS_FRICTION {
                    *crossed = Some(tick);
                }
            }
            after.push((bits(&first.legacy), memory(&first)));
        }
        let crossings = crossings.map(Option::unwrap);
        let resume = crossings.iter().min().unwrap() - 120;
        let (public, held, mut integral) = before[resume].clone();
        let mut second = start();
        second.resume(public, held).unwrap();
        for (tick, expected) in after.iter().enumerate().skip(resume) {
            let controls = hold(&second, &mut integral);
            second.tick(&controls).unwrap();
            assert_eq!(&(bits(&second.legacy), memory(&second)), expected, "tick {tick}");
        }
        eprintln!(
            "resumed at {:.3} s; the wheels onto grass at {:?} s; identical to 50 s; residual {residual:.1e} m/s",
            resume as f64 / 120.0,
            crossings.map(|t| t as f64 / 120.0)
        );
        assert!(residual <= 1e-6);
    }

    /// Check 6: the bumps gates through the prototype, their assertions unchanged.
    #[test]
    fn the_bumps_gates_pass_through_the_prototype() {
        through_the_prototype(&[
            bumps_shake_grass_harder_than_asphalt_and_asphalt_keeps_every_wheel_loaded,
            on_rough_grass_with_the_engine_off_the_contact_never_adds_energy,
            crossing_onto_rough_grass_at_fifteen_knots_keeps_hold_of_every_wheel,
            parked_on_rough_grass_a_braked_trainer_holds_still,
        ]);
    }

    /// What a flight under a script showed: each tick's pose after it, and whether the aircraft
    /// crashed. Through the prototype also each tick's contact mode, whether the memory's mode
    /// bits were all clear after it, the largest residual, m/s, and whether a strut passed its
    /// travel at any tick's end.
    #[derive(Debug, Default)]
    struct Flight {
        poses: Vec<Pose>,
        crashed: bool,
        contact: Vec<bool>,
        clear: Vec<bool>,
        residual: f64,
        past_travel: bool,
        /// Each tick's slip ball and load factor after it: through the prototype the smooth
        /// and the mean candidates, for the legacy model its own reading in both.
        readings: Vec<[Reading; 2]>,
    }

    impl Flight {
        /// The first tick's index whose pose meets `test`.
        fn first(&self, test: impl Fn(&Pose) -> bool) -> Option<usize> {
            self.poses.iter().position(test)
        }

        /// The ground covered between two ticks, m.
        fn between(&self, from: usize, to: usize) -> f64 {
            hypot(&sub(self.poses[to].position, self.poses[from].position))
        }

        /// The take-off's lift-off (the CG 0.3 m above `start`), the 50 ft point and the
        /// ground roll from the brakes' release, as the report prints them.
        fn take_off(&self, start: f64) -> String {
            let lift = self.first(|p| p.height - start > 0.3);
            let top = self.first(|p| p.height - start >= 15.24);
            match (lift, top) {
                (Some(lift), Some(top)) => format!(
                    "lift-off at {:.2} s and {:.1} m/s after a {:.0} m roll; 50 ft at {:.2} s; pitch {:.1} deg, heading {:+.2} deg there",
                    (lift + 1) as f64 / 120.0,
                    self.poses[lift].speed,
                    self.between(10 * 120 - 1, lift),
                    (top + 1) as f64 / 120.0,
                    self.poses[top].pitch / DEG,
                    self.poses[top].heading / DEG,
                ),
                _ => {
                    format!("no 50 ft in {:.1} s; crashed {}", self.poses.len() as f64 / 120.0, self.crashed)
                }
            }
        }

        /// The landing's touchdown at `touchdown` s (the pilot's), its speed, the largest sink
        /// from a tick before it to 0.5 s after, and the stop.
        fn landing(&self, touchdown: Option<f64>) -> String {
            let Some(down) = touchdown else {
                return format!(
                    "no touchdown in {:.1} s; crashed {}",
                    self.poses.len() as f64 / 120.0,
                    self.crashed
                );
            };
            // The pose at `down` s is the one after the tick before it.
            let at = ((down * 120.0).round() as usize).saturating_sub(1).min(self.poses.len() - 1);
            let window = &self.poses[at.saturating_sub(1)..(at + 60).min(self.poses.len())];
            let sink = window.iter().fold(0.0f64, |m, p| m.max(-p.climb));
            let last = self.poses.len() - 1;
            format!(
                "touchdown at {down:.2} s, {:.1} m/s, sink up to {:.2} m/s, pitch {:.1} deg; {:.2} m/s after {:.2} s and a {:.0} m roll, heading {:+.2} deg; crashed {}",
                self.poses[at].speed,
                sink,
                self.poses[at].pitch / DEG,
                self.poses[last].speed,
                self.poses.len() as f64 / 120.0,
                self.between(at, last),
                self.poses[last].heading / DEG,
                self.crashed
            )
        }
    }

    /// The legacy model flying `script` from `s` for at most `seconds`, until `done`.
    fn legacy_flight(
        taxi: &Taxi,
        mut s: SimulationState,
        seconds: f64,
        mut script: impl FnMut(&Pose, f64) -> Controls,
        done: impl Fn(&Pose, f64) -> bool,
    ) -> Flight {
        let running = taxi.live.as_ref().unwrap().running;
        let mut flight = Flight::default();
        for tick in 0..(seconds * 120.0).round() as usize {
            let t = tick as f64 / 120.0;
            let p = pose(&s, &taxi.env);
            if done(&p, t) || s.crashed {
                break;
            }
            let controls = checked_controls(&Controls { systems: running, ..script(&p, t) }).unwrap();
            s = advance_with_autopilot(&s, &controls, &taxi.env, &taxi.aircraft, PHYSICS_DT, false).unwrap();
            let forces =
                crate::aerodynamics::evaluate_forces(&s, &controls, &taxi.env, &taxi.aircraft).unwrap();
            flight.readings.push([reading(forces.force, forces.mass, &s); 2]);
            flight.crashed |= s.crashed;
            flight.contact.push(s.contact_mode);
            flight.poses.push(pose(&s, &taxi.env));
        }
        flight
    }

    /// The prototype flying `script` from its public state for at most `seconds`, until
    /// `done`. Every tick must succeed.
    fn prototype_flight(
        taxi: &mut Taxi,
        seconds: f64,
        mut script: impl FnMut(&Pose, f64) -> Controls,
        done: impl Fn(&Pose, f64) -> bool,
    ) -> Flight {
        let mut flight = Flight::default();
        for tick in 0..(seconds * 120.0).round() as usize {
            let t = tick as f64 / 120.0;
            let p = pose(&taxi.legacy, &taxi.env);
            if done(&p, t) || taxi.legacy.crashed {
                break;
            }
            let controls = script(&p, t);
            let substeps = taxi.tick(&controls).unwrap_or_else(|e| panic!("the tick at {t} s failed: {e:?}"));
            let live = taxi.live.as_ref().unwrap();
            let controls = checked_controls(&Controls { systems: live.running, ..controls }).unwrap();
            let smooth = taxi.smooth_force(&controls).unwrap();
            let mean = live.mean_force.unwrap_or(smooth);
            let mass = mass_properties(&taxi.aircraft, taxi.legacy.fuel).mass;
            let body = |f| unrotate(taxi.legacy.attitude, f);
            flight.readings.push([smooth, mean].map(|f| reading(body(f), mass, &taxi.legacy)));
            flight.residual = substeps.iter().fold(flight.residual, |r, (d, _)| r.max(d.residual_mps));
            let struts = taxi.bind(&taxi.state).unwrap().struts;
            flight.past_travel |= (0..3)
                .any(|i| struts.contacts[i].is_some_and(|c| c.depth_m > taxi.aircraft.gear[i].max_travel));
            let memory = &taxi.live.as_ref().unwrap().memory;
            flight.clear.push(memory.wheels.iter().all(|w| !w.tire_sticking && !w.brake_holding));
            flight.crashed |= taxi.legacy.crashed;
            flight.contact.push(taxi.legacy.contact_mode);
            flight.poses.push(pose(&taxi.legacy, &taxi.env));
        }
        flight
    }

    /// Check 7 (docs/design/m7-adapter-prototype.md): the take-off through the prototype, with
    /// the legacy model's flight of the same script beside it.
    #[test]
    fn the_prototype_takes_off() {
        let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let start = pose(&taxi.legacy, &taxi.env).height;
        let climbed = |p: &Pose, _: f64| p.height - start >= 15.24;
        let mut pilot = Pilot::default();
        let legacy = legacy_flight(&taxi, taxi.legacy.clone(), 70.0, |p, t| pilot.take_off(p, t), climbed);
        let mut pilot = Pilot::default();
        let flight = prototype_flight(&mut taxi, 70.0, |p, t| pilot.take_off(p, t), climbed);
        let ends = flight.contact.windows(2).position(|w| w[0] && !w[1]).map(|i| i + 1);
        eprintln!("legacy:    {}", legacy.take_off(start));
        eprintln!(
            "prototype: {}; contact mode ends at {:.2} s; residual {:.1e} m/s",
            flight.take_off(start),
            ends.map_or(f64::NAN, |i| (i + 1) as f64 / 120.0),
            flight.residual
        );
        assert!(flight.residual <= 1e-6, "{}", flight.residual);
        assert!(!flight.crashed);
        assert!(flight.first(|p| p.height - start >= 15.24).is_some(), "no 50 ft within 70 s");
        let ends = ends.expect("contact mode never ended");
        assert!(flight.clear[ends..].iter().all(|&c| c), "a mode bit set after contact mode ended");
    }

    /// The landing's start: the prototype's taxi resumed from the trim at 55 kt with the CG
    /// 30 m above the plane, its memory the taxi's at rest (no mode bits, the caster and linkage
    /// centred), and that trimmed public state for the legacy model.
    fn landing() -> (Taxi, SimulationState) {
        let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let initial = InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl: 30.0,
            airspeed: 55.0 * 1852.0 / 3600.0,
            fuel: Some(144.0),
            ..Default::default()
        };
        let trim = crate::trim::trim_aircraft(&taxi.aircraft, &taxi.env, &initial).unwrap();
        let memory = taxi.live.as_ref().unwrap().memory.clone();
        taxi.resume(trim.state.clone(), memory).unwrap();
        (taxi, trim.state)
    }

    /// Check 8: the landing through the prototype, with the legacy model's flight of the same
    /// script beside it.
    #[test]
    fn the_prototype_lands() {
        let (mut taxi, start) = landing();
        let at_rest = |p: &Pose, t: f64| t > 5.0 && p.speed < 0.3;
        let mut pilot = Pilot::default();
        let legacy = legacy_flight(&taxi, start, 120.0, |p, t| pilot.land(p, t), at_rest);
        let legacy_touchdown = pilot.touchdown;
        let mut pilot = Pilot::default();
        let flight = prototype_flight(&mut taxi, 120.0, |p, t| pilot.land(p, t), at_rest);
        let begins = flight.contact.iter().position(|&c| c);
        eprintln!("legacy:    {}", legacy.landing(legacy_touchdown));
        eprintln!(
            "prototype: {}; contact mode from {:.2} s; residual {:.1e} m/s; past travel {}",
            flight.landing(pilot.touchdown),
            begins.map_or(f64::NAN, |i| (i + 1) as f64 / 120.0),
            flight.residual,
            flight.past_travel
        );
        assert!(flight.residual <= 1e-6, "{}", flight.residual);
        assert!(!flight.crashed);
        assert!(!flight.past_travel);
        let begins = begins.expect("contact mode never began");
        assert!(!flight.contact[..begins].iter().any(|&c| c) && flight.contact[begins..].iter().all(|&c| c));
        assert!(flight.poses.last().is_some_and(|p| p.speed < 0.3), "not at rest within 120 s");
    }

    /// What the slip ball, degrees, and the load factor read from a body-axis force without
    /// gravity on the airframe, N, as `sensors::read_sensors` derives them.
    #[derive(Clone, Copy, Debug, Default)]
    struct Reading {
        slip_deg: f64,
        load_factor: f64,
    }

    fn reading(force: Vec3, mass: f64, s: &SimulationState) -> Reading {
        let at = from_ecef(s.position);
        Reading {
            slip_deg: force[1].atan2((-force[2]).max(1.0)) / DEG,
            load_factor: -force[2] / mass / normal_gravity(at.lat, at.altitude),
        }
    }

    /// The steering gate's throttle hold at `knots`, from wherever the aircraft is.
    fn hold(knots: f64) -> impl FnMut(&Pose, f64) -> Controls {
        let (target, mut integral) = (knots * 1852.0 / 3600.0, 0.0);
        move |p, _| {
            let error = target - p.speed;
            let throttle = TAXI + 0.4 * error + 0.1 * integral;
            let mut controls = neutral_controls();
            controls.throttle = throttle.clamp(IDLE, FULL);
            if controls.throttle == throttle {
                integral += error * PHYSICS_DT;
            }
            controls
        }
    }

    /// A script for the sensors' measurement, which flies each twice.
    type Script = Box<dyn FnMut(&Pose, f64) -> Controls>;

    /// Idle on full brakes.
    fn parked() -> Controls {
        Controls { throttle: IDLE, brake_left: 1.0, brake_right: 1.0, ..neutral_controls() }
    }

    /// The question 1 measurement's summaries of `readings[k]`, candidate `k`: the mean slip
    /// and load factor; and the largest and RMS tick-to-tick change of each.
    fn sensed(readings: &[[Reading; 2]], k: usize) -> String {
        let n = readings.len() as f64;
        let slip = readings.iter().map(|r| r[k].slip_deg).sum::<f64>() / n;
        let load = readings.iter().map(|r| r[k].load_factor).sum::<f64>() / n;
        let steps = |f: fn(&Reading) -> f64| {
            let d: Vec<f64> = readings.windows(2).map(|w| f(&w[1][k]) - f(&w[0][k])).collect();
            let largest = d.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            (largest, (d.iter().map(|v| v * v).sum::<f64>() / d.len().max(1) as f64).sqrt())
        };
        let (slip_step, slip_rms) = steps(|r| r.slip_deg);
        let (load_step, load_rms) = steps(|r| r.load_factor);
        format!(
            "slip {slip:+.2} deg, load factor {load:.3}; a tick's change at most {slip_step:.2} deg \
             (RMS {slip_rms:.3}) and {load_step:.3} (RMS {load_rms:.4})"
        )
    }

    /// Question 1, measured (docs/design/m7-adapter-prototype.md): the slip ball and load
    /// factor from the smooth and mean candidates on the prototype, beside the legacy model's
    /// reading of the same script. Nothing is gated; every tick must solve.
    #[test]
    fn the_sensors_contact_force_measured() {
        let print = |name: &str, legacy: Option<&[[Reading; 2]]>, prototype: &[[Reading; 2]]| {
            eprintln!("{name}:");
            if let Some(legacy) = legacy {
                eprintln!("  legacy: {}", sensed(legacy, 0));
            }
            eprintln!("  smooth: {}", sensed(prototype, 0));
            eprintln!("  mean:   {}", sensed(prototype, 1));
        };
        let both = |seconds: f64, script: &dyn Fn() -> Script| {
            let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
            let legacy = legacy_flight(&taxi, taxi.legacy.clone(), seconds, script(), |_, _| false);
            let prototype = prototype_flight(&mut taxi, seconds, script(), |_, _| false);
            (legacy, prototype)
        };
        // 1. Parked: the last 2 s of 5.
        let (legacy, prototype) = both(5.0, &|| Box::new(|_, _| parked()));
        print("parked, the last 2 s", Some(&legacy.readings[360..]), &prototype.readings[360..]);
        // 2. Turning: the resume check's script, its last 5 s of 30.
        let turning = || -> Script {
            let mut hold = hold(5.0);
            Box::new(move |p, t| {
                if t < 5.0 {
                    return parked();
                }
                Controls { rudder: if t >= 20.0 { 1.0 } else { 0.0 }, ..hold(p, t) }
            })
        };
        let (legacy, prototype) = both(30.0, &turning);
        print(
            "turning at 5 kt on full right pedal, the last 5 s",
            Some(&legacy.readings[3000..]),
            &prototype.readings[3000..],
        );
        for (name, flight) in [("legacy", &legacy), ("prototype", &prototype)] {
            let lateral = flight.poses[3000..].iter().map(|p| p.speed * p.yaw_rate).sum::<f64>() / 600.0;
            eprintln!(
                "  {name}'s kinematic lateral acceleration {lateral:.3} m/s², a ball of {:+.2} deg",
                lateral.atan2(9.80) / DEG
            );
        }
        // 3. Braking: 25 s at 15 kt, then 15 s on full brakes at idle.
        let braking = || -> Script {
            let mut hold = hold(15.0);
            Box::new(move |p, t| if t < 25.0 { hold(p, t) } else { parked() })
        };
        let (legacy, prototype) = both(40.0, &braking);
        print("braking from 15 kt, 15 s", Some(&legacy.readings[3000..]), &prototype.readings[3000..]);
        for (name, flight) in [("legacy", &legacy), ("prototype", &prototype)] {
            let stop = flight.poses[3000..]
                .iter()
                .position(|p| p.speed < 0.05)
                .map_or(f64::NAN, |i| (3001 + i) as f64 / 120.0 - 25.0);
            let [smooth, mean] = flight.readings.last().unwrap();
            eprintln!(
                "  {name}: below 0.05 m/s after {stop:.2} s; at the end slip {:+.2} and {:+.2} deg, load factor {:.3} and {:.3}",
                smooth.slip_deg, mean.slip_deg, smooth.load_factor, mean.load_factor
            );
        }
        // 4. Rough grass at 15 kt: the last 10 s of 25, the prototype only.
        let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        taxi.ground = Some(rough(&taxi, Grass::Everywhere));
        let prototype = prototype_flight(&mut taxi, 25.0, hold(15.0), |_, _| false);
        print("rough grass at 15 kt, the last 10 s", None, &prototype.readings[1800..]);
        for k in 0..2 {
            let n = prototype.readings[1800..].len() as f64;
            let mean = prototype.readings[1800..].iter().map(|r| r[k].load_factor).sum::<f64>() / n;
            let rms =
                (prototype.readings[1800..].iter().map(|r| (r[k].load_factor - mean).powi(2)).sum::<f64>()
                    / n)
                    .sqrt();
            eprintln!("  {}: load factor RMS about its mean {rms:.4}", ["smooth", "mean"][k]);
        }
        // 5. Touchdown: check 8's landing, the 2 s after contact mode begins.
        let (mut taxi, start) = landing();
        let mut pilot = Pilot::default();
        let legacy = legacy_flight(&taxi, start, 30.0, |p, t| pilot.land(p, t), |_, _| false);
        let mut pilot = Pilot::default();
        let prototype = prototype_flight(&mut taxi, 30.0, |p, t| pilot.land(p, t), |_, _| false);
        eprintln!("touchdown, the 2 s after contact mode begins:");
        for (name, flight, ks) in [("legacy", &legacy, &[0][..]), ("prototype", &prototype, &[0, 1][..])] {
            let begins = flight.contact.iter().position(|&c| c).unwrap();
            let window = &flight.readings[begins..(begins + 240).min(flight.readings.len())];
            for &k in ks {
                let load = window.iter().fold(0.0f64, |m, r| m.max(r[k].load_factor));
                let slip = window.iter().fold(0.0f64, |m, r| m.max(r[k].slip_deg.abs()));
                let label = if name == "legacy" { "legacy" } else { ["smooth", "mean"][k] };
                eprintln!(
                    "  {label}: from {:.2} s, load factor up to {load:.3}, slip up to {slip:.2} deg",
                    (begins + 1) as f64 / 120.0
                );
            }
        }
    }

    /// docs/design/m7-hard-landings.md: fourteen touchdowns from check 8's start (ten, and its
    /// revision's four), through the prototype and the legacy model. A measurement; nothing is
    /// gated, and a failed tick ends a case's prototype flight and is reported.
    #[test]
    fn hard_landings_measured() {
        use vfs_core::{
            geodesy::ned_quaternion,
            math::{q_euler, qmul},
        };
        /// A case's attitude: the trim's turned by roll, pitch and yaw about the body's axes
        /// (cases 1 to 10), or set outright with the wings level, the pitch above the horizon and
        /// the heading off the trim's (cases 11 to 13).
        #[derive(Clone, Copy)]
        enum Attitude {
            Turned([f64; 3]),
            Set { pitch: f64, crab: f64 },
        }
        let level = Attitude::Turned([0.0; 3]);
        let nose_first = |crab: f64| Attitude::Set { pitch: -6.0 * DEG, crab: crab * DEG };
        // Each case: its name, the sink (m/s), the attitude, and both brake inputs.
        let cases: [(&str, f64, Attitude, f64); 14] = [
            ("1 m/s", 1.0, level, 0.0),
            ("2 m/s", 2.0, level, 0.0),
            ("3 m/s", 3.0, level, 0.0),
            ("4 m/s", 4.0, level, 0.0),
            ("5 m/s", 5.0, level, 0.0),
            ("6 m/s", 6.0, level, 0.0),
            ("8 m/s", 8.0, level, 0.0),
            ("3 m/s, nose 4 deg up", 3.0, Attitude::Turned([0.0, 4.0 * DEG, 0.0]), 0.0),
            ("3 m/s, right wing 5 deg down", 3.0, Attitude::Turned([5.0 * DEG, 0.0, 0.0]), 0.0),
            ("3 m/s, heading 10 deg right of track", 3.0, Attitude::Turned([0.0, 0.0, 10.0 * DEG]), 0.0),
            ("3 m/s, nose 6 deg below the horizon", 3.0, nose_first(0.0), 0.0),
            ("3 m/s, nose first, heading 10 deg right", 3.0, nose_first(10.0), 0.0),
            ("3 m/s, nose first, heading 40 deg right", 3.0, nose_first(40.0), 0.0),
            ("3 m/s, full brakes held", 3.0, level, 1.0),
        ];
        // The lowest wheel's clearance above the plane, m: negative while a tyre is pressed in.
        let lowest = |taxi: &Taxi| {
            let (height, up) = (pose(&taxi.legacy, &taxi.env).height, taxi.up());
            taxi.aircraft
                .gear
                .iter()
                .map(|g| height + dot(rotate(taxi.legacy.attitude, g.position), up) - g.radius)
                .fold(f64::INFINITY, f64::min)
        };
        for (name, sink, attitude, brakes) in cases {
            let (mut taxi, _) = landing();
            let up = taxi.up();
            let trim = pose(&taxi.legacy, &taxi.env);
            taxi.state.attitude = match attitude {
                Attitude::Turned([roll, pitch, yaw]) => qmul(taxi.state.attitude, q_euler(roll, pitch, yaw)),
                Attitude::Set { pitch, crab } => {
                    let at = from_ecef(taxi.state.position_ecef);
                    qmul(ned_quaternion(at.lat, at.lon).unwrap(), q_euler(0.0, pitch, trim.heading + crab))
                }
            };
            taxi.commit().unwrap();
            if let Attitude::Set { .. } = attitude {
                let built = pose(&taxi.legacy, &taxi.env);
                eprintln!(
                    "{name}: as built, heading {:+.3} deg off the trim's, pitch {:+.3} deg, roll {:+.3} deg",
                    (built.heading - trim.heading) / DEG,
                    built.pitch / DEG,
                    built.roll / DEG
                );
            }
            let controls = Controls { brake_left: brakes, brake_right: brakes, ..neutral_controls() };
            let drop = lowest(&taxi) - 0.02;
            taxi.state.position_ecef = add(taxi.state.position_ecef, scale(up, -drop));
            for (i, v) in scale(up, -sink).iter().enumerate() {
                taxi.state.velocity[i] += v;
            }
            taxi.state.velocity[6..9].fill(0.0);
            taxi.state.modes.tyre = [false; 3];
            taxi.state.modes.brake = [false; 3];
            taxi.commit().unwrap();
            let struts = taxi.bind(&taxi.state).unwrap().struts;
            assert!(
                (0..3).all(|i| struts.contacts[i].is_none_or(|c| c.depth_m <= 0.0)),
                "{name}: a wheel starts in"
            );
            let start = taxi.legacy.clone();
            let legacy = legacy_flight(&taxi, start, 4.0, |_, _| controls, |_, _| false);
            let legacy_g = legacy.readings.iter().fold(0.0f64, |m, r| m.max(r[0].load_factor));
            let (mut contact, mut contact_sink, mut failed) = (None, f64::NAN, None);
            let (mut residual, mut travel, mut peak_g, mut bounce) =
                (0.0f64, [0.0f64; 3], 0.0f64, f64::NEG_INFINITY);
            // When each wheel first had depth, s; the caster's angle either way, rad; the ticks
            // in which its stop took an impulse.
            let (mut first, mut caster, mut stop_ticks) = ([None::<f64>; 3], [0.0f64; 2], 0usize);
            let mut climb = pose(&taxi.legacy, &taxi.env).climb;
            for tick in 0..480 {
                let t = (tick + 1) as f64 / 120.0;
                if taxi.legacy.crashed {
                    break;
                }
                match taxi.tick(&controls) {
                    Ok(substeps) => {
                        residual = substeps.iter().fold(residual, |r, (d, _)| r.max(d.residual_mps));
                        stop_ticks += substeps.iter().any(|(d, _)| d.impulses[9] != 0.0) as usize;
                    }
                    Err(e) => {
                        failed = Some(format!("at {t:.3} s: {e:?}"));
                        break;
                    }
                }
                let live = taxi.live.as_ref().unwrap();
                let checked = checked_controls(&Controls { systems: live.running, ..controls }).unwrap();
                let smooth = taxi.smooth_force(&checked).unwrap();
                let mean = live.mean_force.unwrap_or(smooth);
                let mass = mass_properties(&taxi.aircraft, taxi.legacy.fuel).mass;
                peak_g =
                    peak_g.max(reading(unrotate(taxi.legacy.attitude, mean), mass, &taxi.legacy).load_factor);
                let struts = taxi.bind(&taxi.state).unwrap().struts;
                let depth = |i: usize| struts.contacts[i].map_or(f64::NEG_INFINITY, |c| c.depth_m);
                for (i, g) in taxi.aircraft.gear.iter().enumerate() {
                    travel[i] = travel[i].max(depth(i) / g.max_travel);
                    if first[i].is_none() && depth(i) > 0.0 {
                        first[i] = Some(t);
                    }
                }
                caster = [caster[0].min(taxi.state.caster_angle), caster[1].max(taxi.state.caster_angle)];
                if contact.is_none() && (0..3).any(|i| depth(i) > 0.0) {
                    (contact, contact_sink) = (Some(t), -climb);
                }
                if contact.is_some() {
                    bounce = bounce.max(lowest(&taxi));
                }
                climb = pose(&taxi.legacy, &taxi.env).climb;
            }
            let at = |t: Option<f64>| t.map_or("never".to_owned(), |t| format!("{t:.3}"));
            eprintln!(
                "{name}: contact at {} s sinking {contact_sink:.2} m/s; {}; residual {residual:.1e} m/s; crashed {}; travel {:.2} {:.2} {:.2} of max; load factor up to {peak_g:.2}; lowest wheel after contact up to {bounce:+.3} m. Legacy: crashed {}, load factor up to {legacy_g:.2}. First depth, s: nose {}, left {}, right {}; caster {:+.2} to {:+.2} deg, its stop in {stop_ticks} ticks",
                at(contact),
                failed.map_or("every tick solved".into(), |f| format!("FAILED {f}")),
                taxi.legacy.crashed,
                travel[0],
                travel[1],
                travel[2],
                legacy.crashed,
                at(first[0]),
                at(first[1]),
                at(first[2]),
                caster[0] / DEG,
                caster[1] / DEG,
            );
        }
    }

    /// A preliminary cost of the harness's ground tick on this machine, not the design's
    /// measurement (a release flight on the M4 through the live adapter). Release only, on a
    /// quiet machine: `cargo test --release -p vfs-sim ground_tick_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing; run by hand in release on a quiet machine"]
    fn ground_tick_cost() {
        use std::time::Instant;
        let percentiles = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
            format!(
                "p50 {:.1} us, p95 {:.1} us, p99 {:.1} us, max {:.1} us",
                at(0.5),
                at(0.95),
                at(0.99),
                at(1.0)
            )
        };
        // The harness's tick, then the adapter prototype's, which runs M3's systems and the
        // engine every substep (docs/design/m7-adapter-prototype.md).
        for (who, name, grass) in [
            ("harness", "smooth asphalt", None),
            ("harness", "rough grass", Some(Grass::Everywhere)),
            ("prototype", "smooth asphalt", None),
            ("prototype", "rough grass", Some(Grass::Everywhere)),
        ] {
            LIVE.set(who == "prototype");
            let mut taxi = coasting(15.0, 4, grass);
            LIVE.set(false);
            // Coasting from 15 kt with the engine cut: the contact's work is the same.
            let mut controls = Controls { throttle: 0.0, ..neutral_controls() };
            if let Some(live) = &taxi.live {
                controls = checked_controls(&Controls { systems: live.running, ..controls }).unwrap();
            }
            let h = 1.0 / 480.0;
            let (mut ticks, mut prepares, mut rates) = (Vec::new(), Vec::new(), Vec::new());
            for _ in 0..10 * 120 {
                let s = taxi.state;
                let start = Instant::now();
                for _ in 0..4 {
                    std::hint::black_box(taxi.prepare(&s, &controls, h).unwrap());
                }
                prepares.push(start.elapsed().as_secs_f64() * 1e6);
                // The legacy engine, fuel and surface rates at the state, four times: once a
                // substep in the prototype, once a tick in the harness.
                let probe = taxi.probe(&s);
                let start = Instant::now();
                for _ in 0..4 {
                    std::hint::black_box(derivatives(&probe, &controls, &taxi.env, &taxi.smooth).unwrap());
                }
                rates.push(start.elapsed().as_secs_f64() * 1e6);
                let start = Instant::now();
                std::hint::black_box(taxi.tick(&controls).unwrap());
                ticks.push(start.elapsed().as_secs_f64() * 1e6);
            }
            eprintln!(
                "{who}, {name}, 15 kt: tick {}; its four prepares {}; four engine rates {}",
                percentiles(ticks),
                percentiles(prepares),
                percentiles(rates)
            );
            // The baseline: the legacy model's own contact-mode tick on the systems trainer,
            // coasting from the prototype's state (its contact is the legacy model's own).
            if who == "prototype" && grass.is_none() {
                let mut s = SimulationState { contact_mode: true, ..taxi.legacy.clone() };
                let mut legacy = Vec::new();
                for _ in 0..10 * 120 {
                    let start = Instant::now();
                    s = std::hint::black_box(
                        advance_with_autopilot(&s, &controls, &taxi.env, &taxi.aircraft, PHYSICS_DT, false)
                            .unwrap(),
                    );
                    legacy.push(start.elapsed().as_secs_f64() * 1e6);
                }
                assert!(s.contact_mode && !s.crashed);
                eprintln!("legacy, smooth asphalt, coasting: tick {}", percentiles(legacy));
            }
        }
    }

    /// The take-off roll, decomposed (docs/design/m7-adapter-prototype.md): check 7's take-off on
    /// the legacy model and through the prototype, from the brakes' release to lift-off, in 5 m/s
    /// bands of ground speed along the runway. A measurement: nothing is gated.
    #[test]
    fn the_take_off_roll_decomposed() {
        /// One tick of the roll: the public state before it, its controls, the state after.
        type Tick = (SimulationState, Controls, SimulationState);
        let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let start = pose(&taxi.legacy, &taxi.env).height;
        let running = taxi.live.as_ref().unwrap().running;
        let lifted = |s: &SimulationState, env: &EnvironmentSnapshot| pose(s, env).height - start > 0.3;
        let mut legacy: Vec<Tick> = Vec::new();
        let (mut s, mut pilot) = (taxi.legacy.clone(), Pilot::default());
        for tick in 0..70 * 120 {
            let t = tick as f64 / 120.0;
            if lifted(&s, &taxi.env) {
                break;
            }
            let controls =
                checked_controls(&Controls { systems: running, ..pilot.take_off(&pose(&s, &taxi.env), t) })
                    .unwrap();
            let next =
                advance_with_autopilot(&s, &controls, &taxi.env, &taxi.aircraft, PHYSICS_DT, false).unwrap();
            legacy.push((s, controls, next.clone()));
            s = next;
        }
        let mut prototype: Vec<Tick> = Vec::new();
        let mut pilot = Pilot::default();
        for tick in 0..70 * 120 {
            let t = tick as f64 / 120.0;
            if lifted(&taxi.legacy, &taxi.env) {
                break;
            }
            let before = taxi.legacy.clone();
            let controls = pilot.take_off(&pose(&before, &taxi.env), t);
            taxi.tick(&controls).unwrap_or_else(|e| panic!("the tick at {t} s failed: {e:?}"));
            let checked = checked_controls(&Controls { systems: running, ..controls }).unwrap();
            prototype.push((before, checked, taxi.legacy.clone()));
        }
        /// Per band: ticks, distance (m), the aerodynamic-and-propulsive and the ground's force
        /// along the runway (N, summed), pitch (rad, summed) and propeller speed (rpm, summed).
        /// Added after the first run: the support the ground must give, the weight less the
        /// aerodynamic-and-propulsive force's upward share (N, summed).
        #[derive(Clone, Copy, Default)]
        struct Band {
            ticks: usize,
            distance: f64,
            air: f64,
            ground: f64,
            pitch: f64,
            rpm: f64,
            support: f64,
        }
        let rotate_at = 51.0 * 1852.0 / 3600.0;
        let decompose = |ticks: &[Tick]| -> ([Band; 8], Band) {
            let mut bands = [Band::default(); 8];
            let mut rotation = Band::default();
            for (before, controls, after) in &ticks[10 * 120..] {
                let at = from_ecef(before.position);
                let [north, _, down] = ned_basis(at.lat, at.lon);
                let speed = dot(before.velocity, north);
                let acceleration = (dot(after.velocity, north) - speed) / PHYSICS_DT;
                let mass = mass_properties(&taxi.aircraft, before.fuel).mass;
                let air =
                    crate::aerodynamics::evaluate_forces(before, controls, &taxi.env, &taxi.smooth).unwrap();
                let air = rotate(before.attitude, air.force);
                let support = mass * normal_gravity(at.lat, at.altitude) + dot(air, down);
                let air = dot(air, north);
                let tick = Band {
                    ticks: 1,
                    distance: dot(sub(after.position, before.position), north),
                    air,
                    ground: mass * acceleration - air,
                    pitch: pose(before, &taxi.env).pitch,
                    rpm: before.rpm,
                    support,
                };
                let add = |b: &mut Band| {
                    b.ticks += tick.ticks;
                    b.distance += tick.distance;
                    b.air += tick.air;
                    b.ground += tick.ground;
                    b.pitch += tick.pitch;
                    b.rpm += tick.rpm;
                    b.support += tick.support;
                };
                add(&mut bands[((speed / 5.0).floor().max(0.0) as usize).min(7)]);
                if hypot(&before.velocity) >= rotate_at {
                    add(&mut rotation);
                }
            }
            (bands, rotation)
        };
        let show = |b: &Band| {
            let n = b.ticks.max(1) as f64;
            format!(
                "{:5.2} s {:6.1} m, air {:+6.0} N, ground {:+6.0} N ({:.4} of {:5.0} N), pitch {:+5.2} deg, {:4.0} rpm",
                b.ticks as f64 / 120.0,
                b.distance,
                b.air / n,
                b.ground / n,
                -b.ground / b.support,
                b.support / n,
                b.pitch / n / DEG,
                b.rpm / n
            )
        };
        let (old, old_rotation) = decompose(&legacy);
        let (new, new_rotation) = decompose(&prototype);
        for (i, (a, b)) in old.iter().zip(&new).enumerate() {
            eprintln!("{:2}-{:2} m/s  legacy {}  |  prototype {}", 5 * i, 5 * i + 5, show(a), show(b));
        }
        eprintln!("rotation    legacy {}  |  prototype {}", show(&old_rotation), show(&new_rotation));
        let total = |bands: &[Band; 8]| bands.iter().map(|b| b.distance).sum::<f64>();
        eprintln!(
            "the roll: legacy {:.1} m in {:.2} s, prototype {:.1} m in {:.2} s",
            total(&old),
            (legacy.len() - 10 * 120) as f64 / 120.0,
            total(&new),
            (prototype.len() - 10 * 120) as f64 / 120.0
        );
    }

    /// docs/design/m7-adapter-step2.md, gates 2, 3, 5 and 6: each gate run through the
    /// prototype and then through the production branch (`ground::live`), every accepted live
    /// tick's public state and memory traced (the chart left out, which only production holds),
    /// and the two traces identical. Each gate's own assertions pass on both routes.
    pub(super) fn the_same_through_production(gates: &[(&str, fn())]) {
        for (name, gate) in gates {
            let run = |production: bool| {
                LIVE.set(true);
                PRODUCTION.set(production);
                TRACE.set(Some(Vec::new()));
                gate();
                LIVE.set(false);
                PRODUCTION.set(false);
                TRACE.take().unwrap()
            };
            let prototype = run(false);
            let production = run(true);
            let first = prototype.iter().zip(&production).position(|(a, b)| a != b);
            assert!(
                first.is_none() && prototype.len() == production.len(),
                "{name}: {} and {} live ticks, first difference at {first:?}",
                prototype.len(),
                production.len()
            );
            eprintln!(
                "{name}: {} live ticks, identical through production, trace {}",
                prototype.len(),
                digest(&production)
            );
        }
    }

    /// A trace's SHA-256, one line per live tick: step 4's gate 4 (m7-adapter-step4.md) compares
    /// a run's traces with the last run's, not only production's with the prototype's.
    fn digest(trace: &[String]) -> String {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for line in trace {
            hash.update(line.as_bytes());
            hash.update(b"\n");
        }
        format!("{:x}", hash.finalize())
    }

    /// `run` with its live ticks traced: how many, and the trace's [`digest`].
    fn traced(run: impl FnOnce()) -> (usize, String) {
        TRACE.set(Some(Vec::new()));
        run();
        let trace = TRACE.take().unwrap();
        (trace.len(), digest(&trace))
    }

    /// The installation production carries (model `ground::live::MODEL_ID` with the taxi's
    /// profile), and the taxi's public state with its prototype's memory on it.
    fn installed(taxi: &Taxi) -> (AircraftDefinition, SimulationState) {
        let live = taxi.live.as_ref().unwrap();
        let installation = AircraftDefinition {
            flight_model: Some(FlightModelDefinition {
                schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
                model_id: super::super::live::MODEL_ID.into(),
                revision: 1,
                ground: Some(taxi.profile.clone()),
                wind: None,
                strips: None,
                provenance: Default::default(),
            }),
            ..taxi.aircraft.clone()
        };
        let public = SimulationState {
            flight_model: Some(FlightModelState {
                ground: Some(live.memory.clone()),
                wind: None,
                strips: None,
            }),
            ..taxi.legacy.clone()
        };
        (installation, public)
    }

    /// Gate R1 of the ground-roll harness (m7-calibration-ground-harness.md): with the legacy
    /// air, the prototype's take-off and landing (checks 7 and 8) trace every live tick's public
    /// state and memory as they did before the air provider existed. The tick counts and
    /// digests were recorded on `71fd9767`, before any change to the taxi.
    #[test]
    fn r1_the_legacy_air_flies_checks_7_and_8_as_recorded() {
        let take_off = traced(the_prototype_takes_off);
        let landing = traced(the_prototype_lands);
        eprintln!("check 7: {take_off:?}\ncheck 8: {landing:?}");
        // The pilot scripts read std's `asin` and `atan2`, so the digests hold where they were
        // recorded, as `tick_identity`'s gate 4 has it. Elsewhere the flights' own checks stand.
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            eprintln!("R1: the digests were recorded on x86_64 Linux; not compared here");
            return;
        }
        assert_eq!(take_off, (R1_TAKE_OFF.0, R1_TAKE_OFF.1.to_owned()));
        assert_eq!(landing, (R1_LANDING.0, R1_LANDING.1.to_owned()));
    }

    /// Checks 7's and 8's live ticks and their trace's SHA-256, as recorded on `71fd9767`.
    const R1_TAKE_OFF: (usize, &str) =
        (5505, "db1dcf68e288602a7cb1b794792250a71899830386db44a206c9dfee59393152");
    const R1_LANDING: (usize, &str) =
        (4096, "7dc464816828756f94f809fa1eb719003b19a7c1c8ad2758db518c3655ed1b86");

    /// Step 2's gate 2: airborne, never in contact mode, the systems trainer's legacy advance.
    #[test]
    fn production_flies_the_legacy_airborne_path_bit_for_bit() {
        the_same_through_production(&[("check 1", the_prototype_flies_the_legacy_airborne_path_bit_for_bit)]);
    }

    /// Step 2's gate 3, the static hold gates.
    #[test]
    fn production_passes_the_static_hold_gates_as_the_prototype() {
        the_same_through_production(&[
            ("idle and no fuel", a_braked_trainer_holds_still_at_idle_and_with_no_fuel),
            ("run-up and full power", a_braked_trainer_holds_still_at_run_up_and_full_power),
            ("grades", a_braked_trainer_holds_still_on_grades),
        ]);
    }

    /// Step 2's gate 3, steering, shimmy and energy.
    #[test]
    fn production_passes_the_steering_shimmy_and_energy_gates_as_the_prototype() {
        the_same_through_production(&[
            ("steering", full_pedal_at_five_knots_turns_inside_its_windows),
            ("shimmy", a_kicked_nosewheel_settles_without_shimmy),
            ("shimmy into the stops", a_nosewheel_kicked_into_its_stops_or_parked_stays_bounded),
            ("energy", with_the_engine_off_the_contact_never_adds_energy),
        ]);
    }

    /// `gates`, their assertions unchanged, on version 2's wheels through production's tick
    /// (docs/design/m7-stance-plan.md, ST3). They're about the contact, so the legacy air does.
    fn on_version_2_s_wheels(gates: &[fn()]) {
        WHEELS.set(crate::strips::wheels::version_2);
        LIVE.set(true);
        PRODUCTION.set(true);
        for gate in gates {
            gate();
        }
        PRODUCTION.set(false);
        LIVE.set(false);
        WHEELS.set(version_1);
    }

    #[test]
    fn version_2_passes_the_static_hold_gates() {
        on_version_2_s_wheels(&[
            a_braked_trainer_holds_still_at_idle_and_with_no_fuel,
            a_braked_trainer_holds_still_at_run_up_and_full_power,
            a_braked_trainer_holds_still_on_grades,
        ]);
    }

    #[test]
    fn version_2_passes_the_steering_shimmy_and_energy_gates() {
        on_version_2_s_wheels(&[
            full_pedal_at_five_knots_turns_inside_its_windows,
            a_kicked_nosewheel_settles_without_shimmy,
            a_nosewheel_kicked_into_its_stops_or_parked_stays_bounded,
            with_the_engine_off_the_contact_never_adds_energy,
        ]);
    }

    /// Step 2's gate 3, the take-off and the landing (the prototype's checks 7 and 8).
    #[test]
    fn production_takes_off_and_lands_as_the_prototype() {
        the_same_through_production(&[
            ("take-off", the_prototype_takes_off),
            ("landing", the_prototype_lands),
        ]);
    }

    /// Step 2's gates 5 and 6: the resume and the failed tick (the prototype's checks 2 and 3).
    #[test]
    fn production_resumes_and_fails_atomically_as_the_prototype() {
        the_same_through_production(&[
            ("resume", the_prototype_resumes_from_the_public_state_and_memory_alone),
            ("failed tick", a_failed_prototype_tick_changes_nothing),
        ]);
    }

    /// Step 2's gate 7: the chart. Parked at 40 N 75 W, the first contact tick holds the node
    /// nearest the CG. A memory holding the next node north, 0.1 degrees away, so the CG is past
    /// the midline between them, keeps it through a tick. A node off the lattice is refused and
    /// the tick changes nothing. Lifted 100 m, out of contact mode, the chart is dropped.
    #[test]
    fn production_chooses_the_chart_on_entry_holds_it_and_drops_it() {
        PRODUCTION.set(true);
        let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let mut parked = neutral_controls();
        (parked.throttle, parked.brake_left, parked.brake_right) = (IDLE, 1.0, 1.0);
        let at = from_ecef(taxi.legacy.position);
        taxi.tick(&parked).unwrap();
        let chart = |taxi: &Taxi| taxi.live.as_ref().unwrap().memory.roughness_chart;
        let nearest = super::super::roughness::Chart::nearest(at.lat, at.lon).unwrap().node;
        assert_eq!(chart(&taxi), Some(nearest));
        let north = super::super::roughness::Chart::nearest(at.lat + 0.1 * DEG, at.lon).unwrap().node;
        let mut memory = taxi.live.as_ref().unwrap().memory.clone();
        memory.roughness_chart = Some(north);
        taxi.resume(taxi.legacy.clone(), memory.clone()).unwrap();
        taxi.tick(&parked).unwrap();
        assert_eq!(chart(&taxi), Some(north), "held past the midline");
        memory.roughness_chart = Some([north[0] + 1e-9, north[1]]);
        taxi.resume(taxi.legacy.clone(), memory).unwrap();
        let before = (bits(&taxi.legacy), self::memory(&taxi));
        assert!(matches!(taxi.tick(&parked), Err(Failure::Model(SimError::InvalidInput("ground chart")))));
        assert_eq!((bits(&taxi.legacy), self::memory(&taxi)), before);
        let mut lifted = taxi.legacy.clone();
        lifted.position = add(lifted.position, scale(taxi.up(), 100.0));
        lifted.contact_mode = false;
        let mut memory = taxi.live.as_ref().unwrap().memory.clone();
        memory.roughness_chart = Some(north);
        taxi.resume(lifted, memory).unwrap();
        taxi.tick(&parked).unwrap();
        assert_eq!(chart(&taxi), None, "dropped out of contact mode");
        PRODUCTION.set(false);
    }

    /// Step 2's gate 8, the autopilot flag: from the same parked state, a contact tick with the
    /// autopilot engaged leaves the systems memory different from one without, as M3's
    /// electrical demand counts the autopilot's load (72 W engaged, 18 W on standby).
    ///
    /// The gate asks for a case where the autopilot draws power that the memory records. The
    /// first version of this test ran with the alternator on and the battery full, where the
    /// alternator carries the extra 54 W and no part of the memory changes, so it failed with
    /// the two memories equal. Here the alternator's master is off, so the battery carries the
    /// bus and its charge records the load.
    #[test]
    fn production_forwards_the_autopilot_flag_in_contact_mode() {
        let taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let live = taxi.live.as_ref().unwrap();
        let mut parked = neutral_controls();
        (parked.throttle, parked.brake_left, parked.brake_right) = (IDLE, 1.0, 1.0);
        let mut on_battery = live.running.unwrap();
        on_battery.electrical.master_alternator = false;
        assert!(on_battery.electrical.master_battery && on_battery.electrical.avionics_master);
        let controls = checked_controls(&Controls { systems: Some(on_battery), ..parked }).unwrap();
        let (installation, public) = installed(&taxi);
        let tick = |autopilot| {
            super::super::live::advance_observed(
                &public,
                &controls,
                &taxi.env,
                &installation,
                &taxi.profile,
                PHYSICS_DT,
                autopilot,
            )
            .unwrap()
        };
        let (off, on) = (tick(false), tick(true));
        assert_eq!(off.1.len(), 4, "a contact tick");
        let charge = |s: &SimulationState| s.systems.as_ref().unwrap().electrical.battery_charge_c;
        eprintln!(
            "battery charge after the tick: {:.6} C on standby, {:.6} C engaged",
            charge(&off.0),
            charge(&on.0)
        );
        assert_ne!(format!("{:?}", off.0.systems), format!("{:?}", on.0.systems));
    }

    /// Step 4's gate 5, the factory's parked start (m7-adapter-step4.md). The factory's aircraft
    /// from `create_state_with_systems`, at rest on the harness's smooth level asphalt at 40 N
    /// 75 W, runs through the engine as the static hold gate's level idle case
    /// (m7-static-hold.md). Full brakes from rest; 5 s at idle, 5 s more (the run-up's ramp,
    /// which stays at idle), and 5 s to settle; then 60 s held. Through the hold every substep
    /// solves inside the frozen 1e-6 m/s with the mains' tyres and brakes stuck and every impulse
    /// inside its declared limit, and the CG drifts no more than 0.02 m across the plane and
    /// moves no faster than 0.001 m/s. The engine's tick doesn't expose its substeps, so each
    /// tick is also taken through `live::advance_observed` from the engine's state and controls.
    /// That must give the engine's next state bit for bit, and the residuals and impulses are
    /// read from it.
    #[test]
    fn the_factorys_parked_start_holds_still_through_the_engine() {
        let aircraft = crate::aircraft::trainer_m7_ground();
        let profile = aircraft.flight_model.as_ref().and_then(|f| f.ground.clone()).unwrap();
        let terrain = Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0));
        let env = EnvironmentSnapshot {
            terrain: terrain.clone(),
            weather: Weather::default(),
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let condition = InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl: START_HEIGHT_M,
            heading: 0.0,
            fuel: Some(144.0),
            ..Default::default()
        };
        let (state, running) =
            create_state_with_systems(&aircraft, &env, &condition, 0.0, SystemsInitialCondition::Running)
                .unwrap();
        assert_eq!(state.velocity, [0.0; 3], "not at rest");
        let mut engine =
            crate::engine::SimulationEngine::from_state(env.clone(), state, running, aircraft.clone())
                .unwrap();
        engine.paused = false;
        let tick = |engine: &mut crate::engine::SimulationEngine, controls: Controls| {
            engine.set_controls(controls).unwrap();
            let checked = checked_controls(&controls).unwrap();
            let (expected, substeps) = super::super::live::advance_observed(
                &engine.state,
                &checked,
                &env,
                &aircraft,
                &profile,
                PHYSICS_DT,
                false,
            )
            .unwrap();
            let snapshot = engine.step().unwrap();
            assert!(!snapshot.paused, "paused: {:?}", engine.pause_reason);
            assert_eq!(bits(&engine.state), bits(&expected), "tick {}", engine.ticks());
            substeps
        };
        let mut controls = running;
        (controls.throttle, controls.brake_left, controls.brake_right) = (IDLE, 1.0, 1.0);
        for _ in 0..15 * 120 {
            tick(&mut engine, controls);
        }
        let up = unit(terrain.sample(40.0 * DEG, -75.0 * DEG).normal);
        let start = engine.state.position;
        let (mut fastest, mut residual, mut worst) = (0.0f64, 0.0f64, 0.0f64);
        for _ in 0..60 * 120 {
            let substeps = tick(&mut engine, controls);
            let memory = engine.state.flight_model.as_ref().and_then(|f| f.ground.as_ref()).unwrap();
            let stuck = |i: usize| memory.wheels[i].tire_sticking && memory.wheels[i].brake_holding;
            assert!(engine.state.contact_mode && stuck(1) && stuck(2), "{memory:?}");
            residual = substeps.iter().fold(residual, |r, (d, _)| r.max(d.residual_mps));
            worst = worst.max(share(&substeps, profile.brake_static_multiplier));
            fastest = fastest.max(vfs_core::math::hypot(&engine.state.velocity));
        }
        let moved = sub(engine.state.position, start);
        let drift = vfs_core::math::hypot(&sub(moved, scale(up, dot(moved, up))));
        eprintln!(
            "the factory's parked start, level, idle, full fuel, through the engine: {} ticks, {:.0} rpm, drift \
             {drift:.2e} m, fastest {fastest:.2e} m/s, residual {residual:.1e} m/s, impulses within {worst:.3} of \
             their limits",
            engine.ticks(),
            engine.state.rpm
        );
        assert!(drift <= 0.02, "drift {drift} m");
        assert!(fastest <= 0.001, "speed {fastest} m/s");
        assert!(residual <= 1e-6);
        assert!(worst <= 1.0 + 1e-12, "an impulse took {worst} of its limit");
    }

    /// The prototype's parked taxi turned 85 degrees right wing down about the body's x axis, at
    /// rest, and moved along the plane's normal until its lowest wheel's centre is `clearance`
    /// above the plane plus its radius, each wheel's height measured as the binding measures its
    /// strut's on the canonical surface; in contact mode, so a tick takes the contact path
    /// wherever the CG is. With the state, the lowest wheel's id and the CG's height above the
    /// plane, m (m7-solver-convergence.md, gate 11).
    fn banked(clearance: f64) -> (Taxi, SimulationState, String, f64) {
        use vfs_core::math::{q_euler, qmul};
        let taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let parked = &taxi.legacy;
        let attitude = qmul(parked.attitude, q_euler(85.0 * DEG, 0.0, 0.0));
        let height = |x: Vec3| {
            let at = from_ecef(x);
            let sample = taxi.terrain.sample(at.lat, at.lon);
            dot(unit(sample.normal), sub(x, to_ecef(at.lat, at.lon, sample.height_ellipsoid)))
        };
        let body = mass_properties(&taxi.aircraft, parked.fuel);
        let centres = Assembly::centres(
            &body,
            &taxi.aircraft.gear,
            taxi.profile.steering.as_ref(),
            taxi.state.caster_angle,
        )
        .unwrap();
        let clear = |position: Vec3| {
            centres
                .map(|c| height(add(position, rotate(attitude, c))))
                .iter()
                .zip(&taxi.aircraft.gear)
                .map(|(h, g)| (h - g.radius, g.id.clone()))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap()
        };
        let (low, _) = clear(parked.position);
        let position = add(parked.position, scale(taxi.up(), clearance - low));
        let (low, id) = clear(position);
        assert!((low - clearance).abs() < 1e-6, "{low} for {clearance}");
        let posed = SimulationState {
            position,
            velocity: [0.0; 3],
            attitude,
            omega: unrotate(attitude, EARTH_RATE),
            wheels: [0.0; 3],
            contact_mode: true,
            ..parked.clone()
        };
        let cg_height = height(position);
        (taxi, posed, id, cg_height)
    }

    /// m7-solver-convergence.md, gate 11: the trainer at 85 degrees of bank, its low main's
    /// wheel inside the contact band and the CG over 0.4 m above the plane, where the gear's plane
    /// is degenerate. Through the prototype the tick ends with the state crashed where it started,
    /// no substep flown; through production's engine the same, and the engine paused with
    /// `PauseReason::Crashed`, not `GroundSolveFailed` or an error. Raised clear of the band at
    /// the same attitude it flies the tick on through both, its four substeps solved.
    #[test]
    fn a_degenerate_gear_plane_ends_the_flight_as_crashed() {
        for clearance in [0.1, 0.6] {
            let degenerate = clearance <= CONTACT_BAND_M;
            let (mut taxi, posed, id, cg_height) = banked(clearance);
            let live = taxi.live.as_ref().unwrap();
            let (memory, running) = (live.memory.clone(), live.running);
            let controls = checked_controls(&Controls { systems: running, ..neutral_controls() }).unwrap();
            taxi.resume(posed.clone(), memory).unwrap();
            let binding = taxi.bind(&taxi.state).unwrap();
            let twice_area = {
                let body = mass_properties(&taxi.aircraft, taxi.legacy.fuel);
                let points = Assembly::centres(
                    &body,
                    &taxi.aircraft.gear,
                    taxi.profile.steering.as_ref(),
                    taxi.state.caster_angle,
                )
                .unwrap()
                .map(|c| {
                    let x = from_ecef(add(taxi.state.position_ecef, rotate(taxi.state.attitude, c)));
                    to_ecef(x.lat, x.lon, taxi.terrain.sample(x.lat, x.lon).height_ellipsoid)
                });
                hypot(&cross(sub(points[1], points[0]), sub(points[2], points[0])))
            };
            eprintln!(
                "{clearance} m clear: lowest wheel {id}, the CG {cg_height:.3} m above the plane, the ground points' twice-area {twice_area:.4} m^2, degenerate {}",
                binding.degenerate
            );
            assert_eq!(id, "right-main");
            assert!(cg_height > 0.4 && twice_area < super::super::assembly::DEGENERATE_TWICE_AREA_M2);
            assert_eq!(binding.degenerate, degenerate);
            if degenerate {
                assert!(binding.assembly.contacts.iter().all(Option::is_none));
            }
            let at_rest = bits(&posed);
            let substeps = taxi.tick(&controls).unwrap();
            if degenerate {
                assert!(substeps.is_empty() && taxi.legacy.crashed);
                assert_eq!(bits(&SimulationState { crashed: false, ..taxi.legacy.clone() }), at_rest);
                assert!(taxi.tick(&controls).unwrap().is_empty(), "a crashed flight flies on");
            } else {
                assert!(substeps.len() == 4 && !taxi.legacy.crashed && taxi.legacy.contact_mode);
                assert_ne!(bits(&taxi.legacy), at_rest);
            }

            let (mut fresh, ..) = banked(clearance);
            let memory = fresh.live.as_ref().unwrap().memory.clone();
            fresh.resume(posed.clone(), memory).unwrap();
            let (installation, public) = installed(&fresh);
            let mut engine = crate::engine::SimulationEngine::from_state(
                fresh.env.clone(),
                public,
                controls,
                installation,
            )
            .unwrap();
            engine.paused = false;
            let snapshot = engine.step().unwrap();
            let reason = format!("{:?}", engine.pause_reason);
            eprintln!(
                "  through production: paused {}, crashed {}, reason {reason}, {} tick",
                snapshot.paused,
                engine.state.crashed,
                engine.ticks()
            );
            let without = |s: &SimulationState| {
                bits(&SimulationState { flight_model: None, crashed: false, ..s.clone() })
            };
            if degenerate {
                assert!(snapshot.paused && engine.state.crashed);
                assert!(matches!(engine.pause_reason, Some(crate::engine::PauseReason::Crashed)), "{reason}");
                assert_eq!(without(&engine.state), without(&posed));
            } else {
                assert!(!snapshot.paused && !engine.state.crashed && engine.pause_reason.is_none());
                assert_ne!(without(&engine.state), without(&posed));
            }
        }
    }

    /// m7-solver-convergence.md, gate 12: one production bind reads the terrain three times, at
    /// the wheels' centres' latitudes and longitudes in the gear's order, with every wheel inside
    /// the contact band (the parked taxi) and with none (the same raised 1 m), through a sampler
    /// that counts what it is asked.
    #[test]
    fn a_bind_samples_the_terrain_under_each_wheel_once() {
        #[derive(Debug)]
        struct Counting {
            terrain: Arc<AnalyticTerrain>,
            probes: std::sync::Mutex<Vec<(f64, f64)>>,
        }
        impl TerrainSampler for Counting {
            fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
                self.probes.lock().unwrap().push((lat, lon));
                self.terrain.sample(lat, lon)
            }
            fn geoid(&self, lat: f64, lon: f64) -> f64 {
                self.terrain.geoid(lat, lon)
            }
            fn ready(&self, lat: f64, lon: f64) -> bool {
                self.terrain.ready(lat, lon)
            }
            fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
                self.terrain.replay_identity(lat, lon)
            }
        }
        let taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let (installation, parked) = installed(&taxi);
        let parked = SimulationState { contact_mode: true, ..parked };
        let raised = SimulationState { position: add(parked.position, taxi.up()), ..parked.clone() };
        let body = mass_properties(&taxi.aircraft, parked.fuel);
        let centres = Assembly::centres(
            &body,
            &taxi.aircraft.gear,
            taxi.profile.steering.as_ref(),
            taxi.state.caster_angle,
        )
        .unwrap();
        for (s, every) in [(&parked, true), (&raised, false)] {
            let counting = Arc::new(Counting { terrain: taxi.terrain.clone(), probes: Default::default() });
            let env = EnvironmentSnapshot { terrain: counting.clone(), ..taxi.env.clone() };
            let bound = super::super::live::bound(s, &env, &installation, &taxi.profile).unwrap();
            let probes = counting.probes.lock().unwrap().clone();
            let expected = centres.map(|c| {
                let at = from_ecef(add(s.position, rotate(s.attitude, c)));
                (at.lat, at.lon)
            });
            eprintln!("struts bound {bound:?}: {} terrain samples", probes.len());
            assert_eq!(bound, [every; 3]);
            let bits =
                |p: &[(f64, f64)]| p.iter().map(|(a, b)| (a.to_bits(), b.to_bits())).collect::<Vec<_>>();
            assert_eq!(bits(&probes), bits(&expected));
        }
    }

    /// Step 2's gate 1, the part this module can check, as step 4 restates it
    /// (m7-adapter-step4.md, "Tests whose meaning changes"): through the public dispatcher the
    /// installation's state takes the branch, with no guard held, and the installation with one
    /// field changed (its revision) is refused, before the branch runs and after.
    #[test]
    fn the_dispatcher_takes_the_branch_only_when_admitted() {
        let taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let live = taxi.live.as_ref().unwrap();
        let controls = checked_controls(&Controls { systems: live.running, ..neutral_controls() }).unwrap();
        let (installation, public) = installed(&taxi);
        let mut revised = installation.clone();
        revised.flight_model.as_mut().unwrap().revision = 2;
        let refused = advance_with_autopilot(&public, &controls, &taxi.env, &revised, PHYSICS_DT, false);
        assert!(matches!(refused, Err(SimError::InvalidInput("flight model evaluator unavailable"))));
        let through =
            advance_with_autopilot(&public, &controls, &taxi.env, &installation, PHYSICS_DT, false).unwrap();
        let direct = super::super::live::advance_observed(
            &public,
            &controls,
            &taxi.env,
            &installation,
            &taxi.profile,
            PHYSICS_DT,
            false,
        )
        .unwrap()
        .0;
        assert_eq!(bits(&through), bits(&direct));
        let again = advance_with_autopilot(&public, &controls, &taxi.env, &revised, PHYSICS_DT, false);
        assert!(matches!(again, Err(SimError::InvalidInput("flight model evaluator unavailable"))));
    }

    /// Step 2's preliminary timing (m7-adapter-step2.md), ignored and not gating: production's
    /// tick (`ground::live`, its views of the aircraft built every tick) beside the prototype's,
    /// each from the same state coasting from 15 kt on smooth asphalt with the engine cut.
    /// Release only, on a quiet machine:
    /// `cargo test --release -p vfs-sim production_tick_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing; run by hand in release on a quiet machine"]
    fn production_tick_cost() {
        use std::time::Instant;
        let percentiles = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
            format!(
                "p50 {:.1} us, p95 {:.1} us, p99 {:.1} us, max {:.1} us",
                at(0.5),
                at(0.95),
                at(0.99),
                at(1.0)
            )
        };
        LIVE.set(true);
        let taxi = coasting(15.0, 4, None);
        LIVE.set(false);
        let live = taxi.live.as_ref().unwrap();
        let controls =
            checked_controls(&Controls { throttle: 0.0, systems: live.running, ..neutral_controls() })
                .unwrap();
        let mut prototype = taxi.clone();
        let mut ticks = Vec::new();
        for _ in 0..10 * 120 {
            let start = Instant::now();
            std::hint::black_box(prototype.tick(&controls).unwrap());
            ticks.push(start.elapsed().as_secs_f64() * 1e6);
        }
        eprintln!("prototype, smooth asphalt, 15 kt: tick {}", percentiles(ticks));
        let (installation, mut public) = installed(&taxi);
        let mut ticks = Vec::new();
        for _ in 0..10 * 120 {
            let start = Instant::now();
            public = std::hint::black_box(
                super::super::live::advance(
                    &public,
                    &controls,
                    &taxi.env,
                    &installation,
                    &taxi.profile,
                    PHYSICS_DT,
                    false,
                )
                .unwrap(),
            );
            ticks.push(start.elapsed().as_secs_f64() * 1e6);
        }
        assert!(public.contact_mode && !public.crashed);
        eprintln!("production, smooth asphalt, 15 kt: tick {}", percentiles(ticks));
    }

    /// Step 2b's gate 4a (m7-adapter-step2.md): `gate` run on the harness's own taxi, for its
    /// values (check 5, which builds the prototype's taxi itself, on the prototype), then through
    /// production at the environment's seed 0, where production's field is the harness's, and at
    /// the harness's 172, a second realization: its frozen windows on every route.
    fn through_production_at_both_seeds(name: &str, gate: fn()) {
        eprintln!("{name}, the harness's values:");
        gate();
        LIVE.set(true);
        PRODUCTION.set(true);
        for seed in [0, 172] {
            eprintln!("{name}, through production at seed {seed}:");
            PRODUCTION_SEED.set(Some(seed));
            let (ticks, trace) = traced(gate);
            eprintln!("{name}, through production at seed {seed}: {ticks} live ticks, trace {trace}");
        }
        PRODUCTION_SEED.set(None);
        PRODUCTION.set(false);
        LIVE.set(false);
    }

    /// Gate 4a: check 5, the resume across the edge on bumps, through production.
    #[test]
    fn production_resumes_across_a_material_edge_on_bumps() {
        through_production_at_both_seeds("check 5", the_prototype_resumes_across_a_material_edge_on_bumps);
    }

    /// Gate 4a: check 6's suspension response through production.
    #[test]
    fn production_shakes_grass_harder_than_asphalt_and_keeps_every_wheel_loaded_on_asphalt() {
        through_production_at_both_seeds(
            "suspension response",
            bumps_shake_grass_harder_than_asphalt_and_asphalt_keeps_every_wheel_loaded,
        );
    }

    /// Gate 4a: check 6's rough-grass energy gate through production.
    #[test]
    fn production_on_rough_grass_with_the_engine_off_never_adds_energy() {
        through_production_at_both_seeds(
            "rough-grass energy",
            on_rough_grass_with_the_engine_off_the_contact_never_adds_energy,
        );
    }

    /// Gate 4a: check 6's 15 kt crossings at 90 and 30 degrees through production.
    #[test]
    fn production_crosses_onto_rough_grass_at_fifteen_knots_keeping_hold_of_every_wheel() {
        through_production_at_both_seeds(
            "15 kt crossings",
            crossing_onto_rough_grass_at_fifteen_knots_keeps_hold_of_every_wheel,
        );
    }

    /// Gate 4a: check 6's parked hold on rough grass through production.
    #[test]
    fn production_holds_a_braked_trainer_still_on_rough_grass() {
        through_production_at_both_seeds(
            "parked on rough grass",
            parked_on_rough_grass_a_braked_trainer_holds_still,
        );
    }

    /// Gate 4b (Antigravity's check): the 15 kt crossings at 90 and 30 degrees through
    /// production with the world answering no edge, so each wheel's amplitude steps where its
    /// material changes: every substep solves (`drive` refuses a failed tick) with its residual
    /// within 1e-6 m/s. Beside the blended run's, at both seeds and not gated: the ticks from
    /// 20 s with a tyre sliding or a wheel unloaded, and the strut loads and the CG's vertical
    /// acceleration while it is within 8 m of the edge.
    #[test]
    fn production_solves_every_substep_across_an_unblended_edge() {
        LIVE.set(true);
        PRODUCTION.set(true);
        for seed in [0, 172] {
            PRODUCTION_SEED.set(Some(seed));
            for crossing in [90.0, 30.0] {
                for edges in [true, false] {
                    EDGES.set(edges);
                    let mut taxi = gate_taxi(0.0, 144.0, [0.0; 2]);
                    let grass = edge(crossing);
                    taxi.ground = Some(rough(&taxi, grass));
                    let Grass::Beyond { point, normal } = grass else { unreachable!() };
                    let distance =
                        |xy: [f64; 2]| (xy[0] - point[0]) * normal[0] + (xy[1] - point[1]) * normal[1];
                    let mut rides = Vec::new();
                    let (ticks, trace) = traced(|| rides = drive(&mut taxi, 15.0, 50.0));
                    let judged = summary(&rides[20 * 120..]);
                    let across: Vec<Ride> =
                        rides.iter().copied().filter(|r| (-8.0..8.0).contains(&distance(r.chart))).collect();
                    let whole = summary(&rides);
                    eprintln!(
                        "seed {seed}, crossing at {crossing} deg, {}: from 20 s {} ticks sliding, {} unloaded; \
                         across {}; every substep's residual within {:.1e} m/s; {ticks} live ticks, trace {trace}",
                        if edges { "blended" } else { "unblended" },
                        judged.sliding,
                        judged.unloaded,
                        summary(&across).line(),
                        whole.residual
                    );
                    if !edges {
                        assert!(whole.residual <= 1e-6, "seed {seed}, {crossing} deg");
                    }
                }
            }
        }
        EDGES.set(true);
        PRODUCTION_SEED.set(None);
        PRODUCTION.set(false);
        LIVE.set(false);
    }

    /// Gate 4c, the query's checks, on the crossing gate's world with the edge at 30 degrees
    /// and production's chart at the taxi's start. At 20 points within 8 m of the edge, spread
    /// along it: the envelope production binds from the world's answer there agrees within
    /// 1e-15 m with the other side's account of the same point (the blend from the material
    /// beyond, at the opposite distance and gradient, through the same `blended`); and its
    /// gradient agrees within 1e-9 with a central difference of its RMS 1 mm either way along
    /// the chart's east and north, each point queried from the world (the amendment, which 4d
    /// must fail). Then each malformed answer fails a production tick and changes nothing, and a
    /// profile whose rough materials' bands differ is refused.
    #[test]
    fn production_binds_the_edge_from_either_side_and_refuses_what_it_must() {
        use super::super::live::{blended, envelope, rms};
        let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
        let grass = edge(30.0);
        taxi.ground = Some(rough(&taxi, grass));
        let (east, north) = taxi.chart_axes();
        let world =
            GatesWorld { plane: taxi.terrain.clone(), grass, edges: true, malformed: None, east, north };
        let start = from_ecef(taxi.state.position_ecef);
        let chart = super::super::roughness::Chart::nearest(start.lat, start.lon).unwrap();
        let axes = [chart.gradient_ecef([1.0, 0.0]), chart.gradient_ecef([0.0, 1.0])];
        // The world's answer at an ECEF point, and the envelope production binds from it.
        let bound = |p: Vec3| {
            let at = from_ecef(p);
            let here = world.contact_material(at.lat, at.lon).unwrap().material;
            let edge = world.contact_material_edge(at.lat, at.lon).unwrap();
            let here_rms = rms(&taxi.profile, here).unwrap();
            let envelope = envelope(&taxi.profile, &chart, here_rms, Some(edge.clone())).unwrap();
            (here_rms, edge, envelope)
        };
        let Grass::Beyond { point, normal } = grass else { unreachable!() };
        let (mut sides, mut slope, mut steepest) = (0.0f64, 0.0f64, 0.0f64);
        for k in 0..20 {
            let (d, t) = (-7.6 + 0.8 * k as f64, -20.0 + 2.0 * k as f64);
            let xy = [point[0] + d * normal[0] + t * normal[1], point[1] + d * normal[1] - t * normal[0]];
            let p = add(taxi.terrain.origin, add(scale(east, xy[0]), scale(north, xy[1])));
            let (here, edge, here_side) = bound(p);
            let beyond = rms(&taxi.profile, edge.beyond).unwrap();
            let other_side =
                blended(&chart, beyond, here, -edge.distance_m, scale(edge.gradient_ecef, -1.0)).unwrap();
            sides = sides.max((here_side.rms_m - other_side.rms_m).abs());
            for (j, axis) in axes.iter().enumerate() {
                let ahead = bound(add(p, scale(*axis, 1e-3))).2.rms_m;
                let behind = bound(sub(p, scale(*axis, 1e-3))).2.rms_m;
                slope = slope.max(((ahead - behind) / 2e-3 - here_side.gradient[j]).abs());
                steepest = steepest.max(here_side.gradient[j].abs());
            }
        }
        eprintln!(
            "20 points: the two sides within {sides:.1e} m; the gradient (at most {steepest:.2e}) within {slope:.1e} of the central difference"
        );
        assert!(sides <= 1e-15 && slope <= 1e-9);

        // Through production, the CG within 4 m of the edge, every wheel's answer in reach.
        PRODUCTION.set(true);
        PRODUCTION_SEED.set(Some(0));
        let distance = |taxi: &Taxi| {
            let xy = taxi.chart();
            (xy[0] - point[0]) * normal[0] + (xy[1] - point[1]) * normal[1]
        };
        while distance(&taxi) < -4.0 {
            drive(&mut taxi, 15.0, 1.0);
        }
        let controls = Controls { throttle: TAXI, ..neutral_controls() };
        for malformed in 0..5 {
            MALFORMED_EDGE.set(Some(malformed));
            let before = (bits(&taxi.legacy), memory(&taxi));
            let result = taxi.tick(&controls);
            assert!(
                matches!(result, Err(Failure::Model(SimError::InvalidInput("ground material edge")))),
                "malformed answer {malformed}: {result:?}"
            );
            assert_eq!((bits(&taxi.legacy), memory(&taxi)), before, "malformed answer {malformed}");
        }
        MALFORMED_EDGE.set(None);
        let mut twin = taxi.clone();
        taxi.tick(&controls).unwrap();
        for band in [0, 1] {
            let mut twin = twin.clone();
            let surface =
                twin.profile.surfaces.iter_mut().find(|s| s.material == GroundMaterial::Grass).unwrap();
            let roughness = surface.roughness.as_mut().unwrap();
            if band == 0 {
                roughness.minimum_wavelength_m *= 1.5;
            } else {
                roughness.maximum_wavelength_m *= 1.5;
            }
            let result = twin.tick(&controls);
            assert!(
                matches!(result, Err(Failure::Model(SimError::InvalidInput("ground roughness bands")))),
                "band {band}: {result:?}"
            );
        }
        twin.tick(&controls).unwrap();
        assert_eq!(bits(&twin.legacy), bits(&taxi.legacy));
        eprintln!(
            "at {:.2} m from the edge: each of the 5 malformed answers failed its tick and changed nothing; both band mismatches refused",
            distance(&taxi)
        );
        PRODUCTION_SEED.set(None);
        PRODUCTION.set(false);
    }
}
