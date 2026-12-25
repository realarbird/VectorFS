//! M7 slice 2 step 4's flight harness (docs/design/m7-strip-step4.md): the trainer flown airborne
//! in still air on the strips under B, as the taxi harness was for the ground. Test-only.
//!
//! - The forces are the legacy's without its airframe (the propeller, the crash points and the
//!   gear), plus the strips' force and moment in `Lagged` mode, moved to the CG (item 2).
//! - A tick is one RK4 step. Every stage reads the memory as it was at the step's start; after
//!   the step is accepted, the targets at the accepted state, then `advance` (item 4).
//! - `trim_with` is `trim_aircraft`'s Gauss-Newton, generic over a derivatives function, with the
//!   flaps a fixed input (item 5, finding 3).
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use vfs_core::flight_model::{
    PropellerFactorsDefinition, StripAerodynamicsDefinition, StripAerodynamicsState,
};
use vfs_core::geodesy::{EARTH_RATE, from_ecef, ned_basis};
use vfs_core::math::{add, clamp, cross, dot, max, qnormalize, rotate, scale, solve, sub, unit, unrotate};
use vfs_core::types::{
    AircraftDefinition, Controls, EnvironmentSnapshot, ForceResult, SimulationState, Weather,
    neutral_controls,
};

use super::evaluate::{
    Commands, Downwash, Failure, Ground, Input, Output, Scratch, Settings, try_evaluate_with,
};
use super::geometry::{Prepared, prepare};
use super::lag::{Targets, advance, checked_memory, try_targets};
use super::profile;
use super::validation::checked_definition;
use crate::aerodynamics::{evaluate_forces_legacy_view, evaluate_forces_without_airframe, wind_at};
use crate::aircraft::trainer;
use crate::dynamics::{PHYSICS_DT, PackedState, derivatives_from, pack, unpack};
use crate::error::SimError;
use crate::integrator::rk4;
use crate::trim::{InitialCondition, create_state};

/// The gates' faults (gate H item 4): the k-th of a tick's four RK stages, or the targets after
/// the step is accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    Stage(u8),
    Targets,
}

/// The memory one RK stage's evaluation used, as the evaluator records it (gate H item 3).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StageMemory {
    pub(crate) tail: Vec<f64>,
    pub(crate) fin: Vec<f64>,
}

thread_local! {
    /// Gate H item 4: the fault the next tick injects.
    static FAULT: Cell<Option<Fault>> = const { Cell::new(None) };
    /// Gate H item 3: when set, each stage's memory as the evaluator used it.
    static STAGES: RefCell<Option<Vec<StageMemory>>> = const { RefCell::new(None) };
    /// Gate H item 10: the stages' force is the legacy's whole, `evaluate_forces_legacy_view`.
    static LEGACY_FORCES: Cell<bool> = const { Cell::new(false) };
    /// Step 5's gate S3: what shadows the flight, called after each accepted tick.
    static SHADOW: RefCell<Option<Shadow>> = const { RefCell::new(None) };
    /// The reported tick cost: when set, the time spent in the strips' evaluations and targets.
    static STRIP_TIME: Cell<Option<Duration>> = const { Cell::new(None) };
}

/// The flight a tick started from, its controls and the flight it accepted.
pub(crate) type Shadow = Box<dyn FnMut(&Flight, &Controls, &Flight)>;

/// Runs `f` with `shadow` called after every tick the harness accepts.
pub(crate) fn shadowed<R>(shadow: Shadow, f: impl FnOnce() -> R) -> R {
    SHADOW.with(|c| *c.borrow_mut() = Some(shadow));
    let r = f();
    SHADOW.with(|c| *c.borrow_mut() = None);
    r
}

/// Runs `f`, and returns the time it spent in the strips' evaluations and targets.
pub(crate) fn timing_strips<R>(f: impl FnOnce() -> R) -> (R, Duration) {
    STRIP_TIME.with(|c| c.set(Some(Duration::ZERO)));
    let r = f();
    let spent = STRIP_TIME.with(|c| c.take()).unwrap_or_default();
    (r, spent)
}

/// `f`, timed into `STRIP_TIME` when it's set.
fn timed<T>(f: impl FnOnce() -> T) -> T {
    if STRIP_TIME.with(Cell::get).is_none() {
        return f();
    }
    let start = Instant::now();
    let r = f();
    let spent = start.elapsed();
    STRIP_TIME.with(|c| c.set(c.get().map(|t| t + spent)));
    r
}

/// Runs `f` with `fault` injected, and clears it after.
pub(crate) fn with_fault<R>(fault: Fault, f: impl FnOnce() -> R) -> R {
    FAULT.with(|c| c.set(Some(fault)));
    let r = f();
    FAULT.with(|c| c.set(None));
    r
}

/// Runs `f`, recording each stage's memory as the evaluator used it.
pub(crate) fn capturing_stages<R>(f: impl FnOnce() -> R) -> (R, Vec<StageMemory>) {
    STAGES.with(|c| *c.borrow_mut() = Some(vec![]));
    let r = f();
    let stages = STAGES.with(|c| c.borrow_mut().take()).unwrap_or_default();
    (r, stages)
}

/// Runs `f` with the stages' force the legacy's whole.
pub(crate) fn with_legacy_forces<R>(f: impl FnOnce() -> R) -> R {
    LEGACY_FORCES.with(|c| c.set(true));
    let r = f();
    LEGACY_FORCES.with(|c| c.set(false));
    r
}

fn injected(at: Fault) -> Result<(), FlightError> {
    if FAULT.with(Cell::get) == Some(at) { Err(FlightError::Fault(at)) } else { Ok(()) }
}

/// The legacy's contact-mode decision (`advance_core`'s): under 3 m above the ground under the CG
/// if `s` is already in contact mode, under 2 m if not. Step 4's tick and the ground-roll
/// harness's tick (m7-calibration-ground-harness.md, item 1) both decide by it.
pub(crate) fn contact_mode(env: &EnvironmentSnapshot, s: &SimulationState) -> bool {
    let geo = from_ecef(s.position);
    let agl = geo.altitude - env.terrain.sample(geo.lat, geo.lon).height_ellipsoid;
    if s.contact_mode { agl < 3.0 } else { agl < 2.0 }
}

/// Why a tick, an evaluation or a trim didn't run or failed.
#[derive(Debug)]
pub(crate) enum FlightError {
    Sim(SimError),
    Strips(Failure),
    Refused(&'static str),
    Fault(Fault),
    /// The definition doesn't prepare.
    Prepare(String),
}

impl std::fmt::Display for FlightError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FlightError::Sim(e) => write!(f, "{e}"),
            FlightError::Strips(x) => write!(f, "the strips failed closed: {x}"),
            FlightError::Refused(why) => write!(f, "refused: {why}"),
            FlightError::Fault(at) => write!(f, "the fault {at:?}, injected"),
            FlightError::Prepare(why) => write!(f, "the definition doesn't prepare: {why}"),
        }
    }
}

impl From<SimError> for FlightError {
    fn from(e: SimError) -> Self {
        FlightError::Sim(e)
    }
}

impl From<vfs_core::math::MathError> for FlightError {
    fn from(e: vfs_core::math::MathError) -> Self {
        FlightError::Sim(SimError::Math(e))
    }
}

/// A flight's state and its strips' memory, together (item 4).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Flight {
    pub(crate) state: SimulationState,
    pub(crate) memory: StripAerodynamicsState,
}

/// The aircraft, its strip definition, prepared, and the evaluator's settings, built once.
pub(crate) struct Harness {
    pub(crate) a: AircraftDefinition,
    pub(crate) d: StripAerodynamicsDefinition,
    pub(crate) p: Prepared,
    pub(crate) settings: Settings,
    /// Slice 4's factors on the propeller's thrust and torque (m7-calibration-fit.md, A6 and
    /// A7): 1 and 1 but in the fitting tool's overlay.
    pub(crate) propeller: [f64; 2],
}

impl Harness {
    /// `trainer()` and the profile, under B as admitted.
    pub(crate) fn trainer() -> Result<Harness, FlightError> {
        Harness::with_profile(trainer())
    }

    /// `a` and the profile, under B as admitted: the ground-roll harness's, on its taxi's
    /// aircraft (m7-calibration-ground-harness.md, item 6).
    pub(crate) fn with_profile(a: AircraftDefinition) -> Result<Harness, FlightError> {
        let (d, _) = profile::strip_profile();
        Harness::new(a, d)
    }

    /// Refuses an aircraft with systems or a flight model, and a definition `checked_definition`
    /// refuses (item 1).
    pub(crate) fn new(a: AircraftDefinition, d: StripAerodynamicsDefinition) -> Result<Harness, FlightError> {
        if a.systems.is_some() {
            return Err(FlightError::Refused("the harness flies an aircraft without systems"));
        }
        Harness::build(a, d)
    }

    /// Step 5's gates S4 and S5 (m7-strip-step5.md): the same harness on an aircraft with M3's
    /// systems, whose ticks make `advance_core`'s three systems calls.
    pub(crate) fn with_systems(
        a: AircraftDefinition,
        d: StripAerodynamicsDefinition,
    ) -> Result<Harness, FlightError> {
        if a.systems.is_none() {
            return Err(FlightError::Refused("the systems harness flies an aircraft with systems"));
        }
        Harness::build(a, d)
    }

    fn build(a: AircraftDefinition, d: StripAerodynamicsDefinition) -> Result<Harness, FlightError> {
        if a.flight_model.is_some() {
            return Err(FlightError::Refused("the harness flies an aircraft without a flight model"));
        }
        checked_definition(&a, &d)?;
        // The harness applies the factors itself, in `split`: the group's would then count twice
        // (m7-strip-step7.md, the lead's additions).
        if d.propeller != PropellerFactorsDefinition::UNCHANGED {
            return Err(FlightError::Refused("the harness takes the propeller's factors on its own"));
        }
        let p = prepare(&d, a.wing_area, a.prop_diameter).map_err(FlightError::Prepare)?;
        Ok(Harness { a, d, p, settings: Settings::bounded(), propeller: [1.0; 2] })
    }

    pub(crate) fn scratch(&self) -> Scratch {
        Scratch::new(&self.p)
    }

    /// Still air only (item 1): no wind, gust or turbulence, and no active slice 3 field.
    pub(crate) fn still(env: &EnvironmentSnapshot) -> Result<(), FlightError> {
        let Weather { wind_speed, gust, turbulence, .. } = env.weather;
        if wind_speed != 0.0 || gust != 0.0 || turbulence != 0.0 {
            return Err(FlightError::Refused("the harness flies in still air"));
        }
        if crate::wind::field::with_active_field_ref(|f| f.is_some()) {
            return Err(FlightError::Refused("the harness flies without an active wind field"));
        }
        Ok(())
    }

    /// The ground's plane (item 1): the terrain's sample under the datum, its normal in body
    /// axes, and the datum's height above it, the height difference times the normal's vertical
    /// component.
    fn ground(&self, env: &EnvironmentSnapshot, s: &SimulationState, cg: [f64; 3]) -> Ground {
        let datum = sub(s.position, rotate(s.attitude, cg));
        let g = from_ecef(datum);
        let sample = env.terrain.sample(g.lat, g.lon);
        let normal = unit(sample.normal);
        let up = scale(ned_basis(g.lat, g.lon)[2], -1.0);
        Ground {
            normal: unrotate(s.attitude, normal),
            datum_height: (g.altitude - sample.height_ellipsoid) * dot(normal, up),
        }
    }

    /// The strips' input at `s` (item 2), from the legacy's evaluation `f` at it.
    pub(crate) fn input(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        f: &ForceResult,
    ) -> Input {
        let l = &self.a.limits;
        Input {
            point: f.cg,
            velocity: unrotate(s.attitude, sub(s.velocity, f.wind)),
            rates: sub(s.omega, unrotate(s.attitude, EARTH_RATE)),
            density: f.atmosphere.density,
            commands: Commands {
                elevator: s.surfaces[0] / l.elevator,
                aileron: s.surfaces[1] / l.aileron,
                rudder: s.surfaces[2] / l.rudder,
                trim: c.trim,
                flaps: s.surfaces[3] / l.flaps,
            },
            ground: Some(self.ground(env, s, f.cg)),
            thrust_n: f.thrust,
            gradient: None,
        }
    }

    /// The legacy's forces without its airframe, with the propeller's thrust and torque times the
    /// harness's factors. At 1 both corrections are zero times a finite number, so the bits
    /// stand. At throttle 0 the engine's torque is 0, so the RPM's rate there, less the friction's
    /// share, is the propeller's torque alone, on the ground or off it.
    pub(crate) fn split(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
    ) -> Result<ForceResult, FlightError> {
        let mut f = evaluate_forces_without_airframe(s, c, env, &self.a)?;
        let idle = evaluate_forces_without_airframe(s, &Controls { throttle: 0.0, ..*c }, env, &self.a)?;
        let [thrust, torque] = self.propeller;
        let friction = 2.0 * vfs_core::fdlibm::oracle::tanh(s.rpm / 80.0);
        let per_torque = 30.0 / (std::f64::consts::PI * self.a.prop_inertia);
        let propeller = -idle.rpm_derivative / per_torque - friction;
        f.rpm_derivative -= (torque - 1.0) * propeller * per_torque;
        f.force[0] += (thrust - 1.0) * f.thrust;
        f.thrust += (thrust - 1.0) * f.thrust;
        Ok(f)
    }

    /// The harness's force at `s`, whose attitude the caller has normalized, with the memory in
    /// `downwash` (item 2): the legacy's without its airframe, plus the strips' moved to the CG,
    /// the stall the strips' warning. Also the strips' output.
    pub(crate) fn forces(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        downwash: Downwash,
        scratch: &mut Scratch,
    ) -> Result<(ForceResult, Output), FlightError> {
        let mut f = self.split(env, s, c)?;
        let input = self.input(env, s, c, &f);
        let out = timed(|| try_evaluate_with(&self.p, &self.settings, &input, downwash, scratch))
            .map_err(FlightError::Strips)?;
        let moment = sub(out.moment, cross(f.cg, out.force));
        f.force = add(f.force, out.force);
        f.moment = add(f.moment, moment);
        f.stall = out.warning;
        if !f.force.iter().chain(&f.moment).all(|v| v.is_finite()) || !f.stall.is_finite() {
            return Err(FlightError::Sim(SimError::NonFinite("strip flight forces")));
        }
        Ok((f, out))
    }

    /// The strips' output at `s`, its attitude normalized here, with the memory `m`.
    pub(crate) fn evaluate(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        m: &StripAerodynamicsState,
        scratch: &mut Scratch,
    ) -> Result<Output, FlightError> {
        let normalized = SimulationState { attitude: qnormalize(s.attitude)?, ..s.clone() };
        self.forces(env, &normalized, c, Downwash::Lagged(m), scratch).map(|(_, out)| out)
    }

    /// The packed state's rates at `s` with the memory `m` (item 3): the forces at the state with
    /// its attitude normalized, as `derivatives_inner` evaluates them, then `derivatives_from`.
    pub(crate) fn derivatives(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        m: &StripAerodynamicsState,
        scratch: &mut Scratch,
    ) -> Result<PackedState, FlightError> {
        let normalized = SimulationState { attitude: qnormalize(s.attitude)?, ..s.clone() };
        let f = if LEGACY_FORCES.with(Cell::get) {
            evaluate_forces_legacy_view(&normalized, c, env, &self.a)?
        } else {
            let (f, _) = self.forces(env, &normalized, c, Downwash::Lagged(m), scratch)?;
            STAGES.with(|cell| {
                if let Some(stages) = cell.borrow_mut().as_mut() {
                    stages
                        .push(StageMemory { tail: scratch.tail_used.clone(), fin: scratch.fin_used.clone() });
                }
            });
            f
        };
        derivatives_from(s, c, &self.a, &f).map_err(FlightError::from)
    }

    /// The lags' targets at `s` (item 4), its attitude normalized here.
    pub(crate) fn targets(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        scratch: &mut Scratch,
    ) -> Result<Targets, FlightError> {
        let normalized = SimulationState { attitude: qnormalize(s.attitude)?, ..s.clone() };
        let f = self.split(env, &normalized, c)?;
        let input = self.input(env, &normalized, c, &f);
        timed(|| try_targets(&self.p, &self.settings, &input, scratch)).map_err(FlightError::Strips)
    }

    /// The memory at its targets at `s`: a settled start (item 5).
    pub(crate) fn initial_memory(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        scratch: &mut Scratch,
    ) -> Result<StripAerodynamicsState, FlightError> {
        let t = self.targets(env, s, c, scratch)?;
        Ok(StripAerodynamicsState { tail_downwash_mps: t.tail, fin_sidewash_mps: t.fin })
    }

    /// One tick (item 4): `advance_core`'s airborne path, n = 1, on the harness's forces, then
    /// the memory's update. It takes the flight by reference and returns a new one, so an error
    /// leaves the caller's flight as it was.
    pub(crate) fn tick(
        &self,
        env: &EnvironmentSnapshot,
        flight: &Flight,
        c: &Controls,
        scratch: &mut Scratch,
        dt: f64,
    ) -> Result<Flight, FlightError> {
        let next = self.tick_with(env, flight, c, scratch, dt, false)?;
        SHADOW.with(|cell| {
            if let Some(shadow) = cell.borrow_mut().as_mut() {
                shadow(flight, c, &next);
            }
        });
        Ok(next)
    }

    /// [`Harness::tick`], with the autopilot's draw on the systems if `autopilot`.
    pub(crate) fn tick_with(
        &self,
        env: &EnvironmentSnapshot,
        flight: &Flight,
        c: &Controls,
        scratch: &mut Scratch,
        dt: f64,
        autopilot: bool,
    ) -> Result<Flight, FlightError> {
        if !dt.is_finite() || dt <= 0.0 || dt > PHYSICS_DT + 1e-10 {
            return Err(FlightError::Sim(SimError::InvalidTimestep));
        }
        let s = &flight.state;
        if s.crashed {
            return Ok(flight.clone());
        }
        if s.flight_model.is_some()
            || self.a.systems.is_none() && (s.systems.is_some() || c.systems.is_some())
        {
            return Err(FlightError::Refused("the harness flies without systems or a flight model"));
        }
        crate::systems::checked_pair(s, c, &self.a)?;
        Harness::still(env)?;
        checked_memory(&self.d, &flight.memory).map_err(|e| match e {
            SimError::InvalidInput(why) => FlightError::Refused(why),
            other => FlightError::Sim(other),
        })?;
        let contact_mode = contact_mode(env, s);
        if contact_mode {
            return Err(FlightError::Refused("the harness flies airborne only, outside contact mode"));
        }
        // M3's three calls, as `advance_core` makes them; each does nothing without systems.
        let mut base = SimulationState { contact_mode, ..s.clone() };
        crate::systems::prepare(&mut base, c, &self.a, dt, autopilot);
        let mut failure = None;
        let mut stage = 0u8;
        let result = rk4(&pack(&base), base.time, dt, |time, x| {
            stage += 1;
            let mut probe = unpack(x, &base, time);
            crate::systems::allocate(&base, &mut probe, c, &self.a)?;
            let rates = injected(Fault::Stage(stage))
                .and_then(|()| self.derivatives(env, &probe, c, &flight.memory, scratch));
            rates.map_err(|e| {
                failure = Some(e);
                SimError::InvalidInput("a strip flight stage failed")
            })
        });
        let result = match result {
            Ok(r) => r,
            Err(e) => return Err(failure.take().unwrap_or(FlightError::Sim(e))),
        };
        let mut state = unpack(&result, &base, base.time + dt);
        crate::systems::allocate(&base, &mut state, c, &self.a)?;
        state.attitude = qnormalize(state.attitude)?;
        state.fuel = max(0.0, state.fuel);
        state.rpm = max(0.0, state.rpm);
        crate::systems::finish(&base, &mut state, c, env, &self.a, dt, autopilot)?;
        let here = from_ecef(state.position);
        if here.altitude - env.terrain.sample(here.lat, here.lon).height_ellipsoid < 0.4 {
            state.crashed = true;
        }
        injected(Fault::Targets)?;
        let targets = self.targets(env, &state, c, scratch)?;
        let memory = advance(&flight.memory, &targets, dt);
        Ok(Flight { state, memory })
    }
}

/// What the ground-roll harness's contact substeps need (m7-calibration-ground-harness.md):
/// the forces at a state with the memory as it was at the tick's start, and the memory's update
/// once the tick is accepted, by step 4's item 4 rule.
impl Harness {
    /// The checks `tick` makes before it flies: still air and a memory the definition accepts.
    pub(crate) fn checked(
        &self,
        env: &EnvironmentSnapshot,
        memory: &StripAerodynamicsState,
    ) -> Result<(), FlightError> {
        Harness::still(env)?;
        checked_memory(&self.d, memory).map_err(|e| match e {
            SimError::InvalidInput(why) => FlightError::Refused(why),
            other => FlightError::Sim(other),
        })
    }

    /// The harness's force at `s`, its attitude normalized here, with the memory `m`: as one of
    /// `tick`'s stages evaluates it.
    pub(crate) fn lagged_forces(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        m: &StripAerodynamicsState,
    ) -> Result<ForceResult, FlightError> {
        let normalized = SimulationState { attitude: qnormalize(s.attitude)?, ..s.clone() };
        let mut scratch = self.scratch();
        self.forces(env, &normalized, c, Downwash::Lagged(m), &mut scratch).map(|(f, _)| f)
    }

    /// The harness's force at `s` with its motion taken out: no velocity, no rates but the Earth's
    /// and nothing in the memory. The attitude is normalized once, before the Earth's rate is set
    /// from it, so the rates the strips read are exactly zero (gate R2a).
    pub(crate) fn forces_at_rest(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
    ) -> Result<ForceResult, FlightError> {
        let attitude = qnormalize(s.attitude)?;
        let omega = unrotate(attitude, EARTH_RATE);
        let still = SimulationState { attitude, omega, velocity: [0.0; 3], ..s.clone() };
        let strips = |k: usize| self.p.systems[k].strips.len();
        let memory = StripAerodynamicsState {
            tail_downwash_mps: vec![0.0; strips(super::geometry::TAIL)],
            fin_sidewash_mps: vec![0.0; strips(super::geometry::FIN)],
        };
        self.forces(env, &still, c, Downwash::Lagged(&memory), &mut self.scratch()).map(|(f, _)| f)
    }

    /// The memory after an accepted step of `dt` ending at `s`: the targets there, then
    /// `advance` from `m`, as `tick` updates it.
    pub(crate) fn advanced(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        m: &StripAerodynamicsState,
        dt: f64,
    ) -> Result<StripAerodynamicsState, FlightError> {
        let mut scratch = self.scratch();
        let targets = self.targets(env, s, c, &mut scratch)?;
        Ok(advance(m, &targets, dt))
    }
}

/// A trim: the state and controls, the residual, the iterations and the seven unknowns (α, the
/// elevator, throttle, aileron and rudder, β and the RPM).
#[derive(Debug, Clone)]
pub(crate) struct Trimmed {
    pub(crate) state: SimulationState,
    pub(crate) controls: Controls,
    pub(crate) residual: f64,
    pub(crate) iterations: u32,
    pub(crate) x: [f64; 7],
}

/// `trim_aircraft`'s statements in its order (trim.rs), generic over a derivatives function
/// from a state, controls and the calm environment to the packed rates, with the flaps a fixed
/// input: `controls.flaps = flaps` and `surfaces[3] = flaps × limits.flaps` (item 5, finding 3).
/// At flaps 0 on the legacy's `derivatives` it is `trim_aircraft` (gate H item 9).
pub(crate) fn trim_with<E: From<SimError>>(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    flaps: f64,
    mut derivatives: impl FnMut(&SimulationState, &Controls, &EnvironmentSnapshot) -> Result<PackedState, E>,
) -> Result<Trimmed, E> {
    use vfs_core::math::{DEG, hypot};
    // `trim_aircraft` initializes systems after its trim; this copy has none to initialize.
    if a.systems.is_some() {
        return Err(SimError::InvalidInput("trim_with trims an aircraft without systems").into());
    }
    let calm = EnvironmentSnapshot {
        weather: Weather { turbulence: 0.0, gust: env.weather.wind_speed, ..env.weather },
        ..env.clone()
    };
    let initial = create_state(a, &calm, p, 0.0)?;
    let make = |x: &[f64; 7]| -> Result<(SimulationState, Controls), SimError> {
        let controls = Controls {
            elevator: x[1],
            throttle: x[2],
            aileron: x[3],
            rudder: x[4],
            flaps,
            ..neutral_controls()
        };
        let mut state = create_state(a, &calm, p, x[0])?;
        state.rpm = x[6];
        state.surfaces = [
            x[1] * a.limits.elevator,
            x[3] * a.limits.aileron,
            x[4] * a.limits.rudder,
            flaps * a.limits.flaps,
        ];
        let tas = vfs_core::math::norm(sub(initial.velocity, wind_at(&calm, 0.0, initial.position)));
        state.velocity = add(
            rotate(
                state.attitude,
                [
                    tas * vfs_core::fdlibm::oracle::cos(x[0]) * vfs_core::fdlibm::oracle::cos(x[5]),
                    tas * vfs_core::fdlibm::oracle::sin(x[5]),
                    tas * vfs_core::fdlibm::oracle::sin(x[0]) * vfs_core::fdlibm::oracle::cos(x[5]),
                ],
            ),
            wind_at(&calm, 0.0, state.position),
        );
        Ok((state, controls))
    };
    let mut residual = |x: &[f64; 7]| -> Result<[f64; 7], E> {
        let (state, controls) = make(x)?;
        let d = derivatives(&state, &controls, &calm)?;
        let acc = unrotate(state.attitude, [d[3], d[4], d[5]]);
        Ok([acc[0], acc[1], acc[2], d[10], d[11], d[12], d[14] / 200.0])
    };
    let bounds = |x: [f64; 7]| {
        std::array::from_fn(|i| {
            clamp(
                x[i],
                [-8.0 * DEG, -0.98, 0.001, -0.8, -0.8, -0.2, 700.0][i],
                [20.0 * DEG, 0.98, 1.0, 0.8, 0.8, 0.2, 3300.0][i],
            )
        })
    };
    let mut x = [3.0 * DEG, -0.05, 0.65, 0.02, 0.01, 0.0, 2500.0];
    let mut r = residual(&x)?;
    let mut error = hypot(&r);
    let mut iteration = 0;
    while iteration < 60 && error > 1e-5 {
        let eps = [1e-5, 1e-5, 1e-5, 1e-5, 1e-5, 1e-5, 0.1];
        let mut columns = [[0.0; 7]; 7];
        for j in 0..7 {
            let mut xx = x;
            xx[j] += eps[j];
            let rr = residual(&xx)?;
            for i in 0..7 {
                columns[j][i] = (rr[i] - r[i]) / eps[j];
            }
        }
        let mut normal: Vec<Vec<f64>> = columns
            .iter()
            .map(|row| {
                columns
                    .iter()
                    .map(|col| row.iter().enumerate().fold(0.0, |sum, (k, v)| sum + v * col[k]))
                    .collect()
            })
            .collect();
        let rhs: Vec<f64> = columns
            .iter()
            .map(|row| -row.iter().enumerate().fold(0.0, |sum, (k, v)| sum + v * r[k]))
            .collect();
        for (j, row) in normal.iter_mut().enumerate() {
            row[j] += 1e-9;
        }
        let delta = match solve(&normal, &rhs) {
            Ok(value) => value,
            Err(_) => break,
        };
        let mut improved = false;
        let mut fraction = 1.0;
        while fraction >= 1.0 / 128.0 {
            let trial = bounds(std::array::from_fn(|i| x[i] + delta[i] * fraction));
            let rr = residual(&trial)?;
            let ee = hypot(&rr);
            if ee < error {
                x = trial;
                r = rr;
                error = ee;
                improved = true;
                break;
            }
            fraction /= 2.0;
        }
        if !improved {
            break;
        }
        if !columns.iter().flatten().all(|v| v.is_finite()) {
            return Err(SimError::NonFinite("trim Jacobian").into());
        }
        iteration += 1;
    }
    if error > 1e-3 || !error.is_finite() {
        return Err(SimError::TrimFailed { residual: error }.into());
    }
    let (state, controls) = make(&x)?;
    Ok(Trimmed { state, controls, residual: error, iterations: iteration, x })
}

/// The strips' trim (item 5): `trim_with` on the harness's derivatives, the memory at each trial
/// state its targets; the trimmed flight's memory is `initial_memory` at the trimmed state.
pub(crate) fn trim_strips(
    h: &Harness,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    flaps: f64,
    scratch: &mut Scratch,
) -> Result<(Flight, Controls, Trimmed), FlightError> {
    Harness::still(env)?;
    let t = trim_with(&h.a, env, p, flaps, |s, c, e| {
        let m = h.initial_memory(e, s, c, scratch)?;
        h.derivatives(e, s, c, &m, scratch)
    })?;
    let memory = h.initial_memory(env, &t.state, &t.controls, scratch)?;
    Ok((Flight { state: t.state.clone(), memory }, t.controls, t))
}
