//! M7 slice 2 step 5 (docs/design/m7-strip-step5.md): the strips in the production tick, airborne
//! here and in contact mode through `ground::live`, behind a guard.
//!
//! **Nothing is admitted.** [`admitted`] is false in every build but the crate's unit tests, where
//! a test holding an [`Admit`] turns it on. Without it the strip group and its memory are refused
//! as before, by [`checked_group`] and [`checked_memory`], and [`Strips::of`] refuses them again.
//!
//! With the group, all the airframe's aerodynamics are the strips' and the body element's; the
//! propeller, the engine, the systems and the contact stay. The memory is read as it was at the
//! tick's start by every stage and substep, and advances once the tick is accepted.
use std::cell::RefCell;
use std::rc::Rc;

use vfs_core::flight_model::{
    FlightModelDefinition, PropellerFactorsDefinition, StripAerodynamicsDefinition, StripAerodynamicsState,
};
use vfs_core::geodesy::{EARTH_RATE, from_ecef, ned_basis};
use vfs_core::math::{add, cross, dot, qnormalize, rotate, scale, sub, unit, unrotate};
use vfs_core::types::{
    AircraftDefinition, Controls, EnvironmentSnapshot, ForceResult, SimulationState, Weather,
};

use super::evaluate::{
    Commands, Downwash, FORCES, Failure, Ground, Input, Scratch, Settings, try_evaluate_with,
};
use super::geometry::{FIN, Prepared, TAIL, WING};
use super::kept;
use super::lag::{self, Targets, try_targets};
use super::solve::Why;
use crate::aerodynamics::evaluate_forces_for_strips;
use crate::dynamics::{
    PHYSICS_DT, below_the_crash_height, copy_without_flight_model, derivatives_from, step_from,
};
use crate::error::{AeroSolveFailure, AeroSystem, SimError};

/// The strips without the wind group: test-only, for steps 4 and 5's gates.
pub(crate) const GROUND_MODEL_ID: &str = "vectorfs-native-m7-ground-strips-v1";
/// The one released flight model with the strips, at revision 1 (m7-strip-step6.md, item 1). It fixes
/// the code: once step 7 admits it, a change that moves one bit of a flight takes a v2.
pub(crate) const GROUND_WIND_MODEL_ID: &str = "vectorfs-native-m7-ground-wind-strips-v1";

#[cfg(test)]
thread_local! {
    static ADMITTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FAULT: std::cell::Cell<Option<Fault>> = const { std::cell::Cell::new(None) };
    /// The strips' evaluations and targets on this thread, for step 5's reported cost.
    pub(crate) static EVALUATIONS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Test-only: whether a solve that fails under the crash height ends the tick as a crash, and how
    /// many have on this thread.
    pub(crate) static CRASH_RULE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// Test-only: how many of those the stage alone wouldn't have ended.
    pub(crate) static BY_ITS_PATH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub(crate) static INTO_THE_GROUND: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn count_an_evaluation() {
    #[cfg(test)]
    EVALUATIONS.with(|c| c.set(c.get() + 1));
}

/// Whether the strips may fly: only on a test's thread that holds an [`Admit`].
pub(crate) fn admitted() -> bool {
    #[cfg(test)]
    {
        ADMITTED.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// Test-only: while it lives, its thread's strips are admitted. Dropping it, a panicking gate
/// included, refuses them again and clears any fault.
#[cfg(test)]
pub(crate) struct Admit(());

#[cfg(test)]
impl Admit {
    pub(crate) fn new() -> Self {
        ADMITTED.with(|c| c.set(true));
        Self(())
    }

    /// Fails every strips evaluation at this place until it's changed.
    pub(crate) fn fault(&self, at: Option<Fault>) {
        FAULT.with(|c| c.set(at));
    }
}

#[cfg(test)]
impl Drop for Admit {
    fn drop(&mut self) {
        ADMITTED.with(|c| c.set(false));
        FAULT.with(|c| c.set(None));
    }
}

/// Where a gate plants a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    /// The frame the tick starts from.
    Before,
    /// The k-th RK stage of an airborne tick, from 1.
    Stage(u8),
    /// The k-th RK stage of an airborne tick, with an error that isn't the strips' own.
    OtherAtStage(u8),
    /// The contact substep with this index.
    Substep(usize),
    /// The targets after the tick's last substep.
    Targets,
    /// The snapshot's frame.
    Snapshot,
    /// The trim's evaluation with this number, from 1: the first guess.
    Trim(u32),
    /// The same, with an error that isn't the strips' own.
    OtherAtTrim(u32),
}

pub(crate) fn fault_at(at: Fault) -> Result<(), SimError> {
    #[cfg(test)]
    match (FAULT.with(std::cell::Cell::get), at) {
        (Some(planted), _) if planted == at => {
            return Err(failed(Failure { system: WING, why: Why::Check }));
        }
        (Some(Fault::OtherAtStage(k)), Fault::Stage(stage)) if k == stage => {
            return Err(SimError::NonFinite("a planted error"));
        }
        (Some(Fault::OtherAtTrim(k)), Fault::Trim(evaluation)) if k == evaluation => {
            return Err(SimError::NonFinite("a planted error"));
        }
        _ => {}
    }
    let _ = at;
    Ok(())
}

/// The strip group of `model`, on `a`: refused unless it's admitted and one the evaluator takes.
/// The caller has checked that the ground group is with it.
pub(crate) fn checked_group(a: &AircraftDefinition, model: &FlightModelDefinition) -> Result<(), SimError> {
    let Some(d) = &model.strips else { return Ok(()) };
    if !admitted() {
        return Err(SimError::InvalidInput("strip aerodynamics"));
    }
    kept::prepared(a, d).map(drop)
}

fn group(a: &AircraftDefinition) -> Option<&StripAerodynamicsDefinition> {
    a.flight_model.as_ref()?.strips.as_ref()
}

/// `s`'s strip memory against `a`'s group: both absent, or both present, admitted, and the memory
/// one the group's strips take.
pub(crate) fn checked_memory(a: &AircraftDefinition, s: &SimulationState) -> Result<(), SimError> {
    match (group(a), s.flight_model.as_ref().and_then(|f| f.strips.as_ref())) {
        (None, None) => Ok(()),
        (Some(d), Some(m)) if admitted() => lag::checked_memory(d, m),
        _ => Err(SimError::InvalidInput("strip memory")),
    }
}

/// A solve that failed closed, as the typed error, its substep not yet known.
fn failed(f: Failure) -> SimError {
    let system = match f.system {
        WING => AeroSystem::Wing,
        TAIL => AeroSystem::Tail,
        FIN => AeroSystem::Fin,
        FORCES.. => AeroSystem::Sum,
    };
    let reason = match f.why {
        Why::Check => AeroSolveFailure::Check,
        Why::Cycle => AeroSolveFailure::Cycle,
        Why::StillChanging => AeroSolveFailure::StillChanging,
        Why::Residual => AeroSolveFailure::Residual,
        Why::NonFinite => AeroSolveFailure::NonFinite,
    };
    SimError::AeroSolve { substep: 0, system, reason }
}

/// `error`, a strips' failure among them as `substep`'s.
pub(crate) fn in_substep(substep: usize, error: SimError) -> SimError {
    match error {
        SimError::AeroSolve { system, reason, .. } => SimError::AeroSolve { substep, system, reason },
        other => other,
    }
}

/// Whose aerodynamics the airframe's force and moment are.
#[derive(Clone, Copy)]
pub(crate) enum Air<'a> {
    /// The legacy evaluator's surfaces.
    Legacy,
    Strips(&'a Strips<'a>),
    /// Neither: the frame of a snapshot whose strips fail, with their propeller.
    Without(PropellerFactorsDefinition),
}

/// The memory of an airplane that has been at `s` for a while: its targets there, in `env`'s wind as
/// it is. A start's `env` is the steady mean wind (m7-strip-step7.md, items 3 and 4).
pub(super) fn settled(
    a: &AircraftDefinition,
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
) -> Result<StripAerodynamicsState, SimError> {
    // The targets read no memory, so there's none to give them.
    let none = StripAerodynamicsState { tail_downwash_mps: Vec::new(), fin_sidewash_mps: Vec::new() };
    let t = Strips::with(a, &none)?.targets(s, c, env, a)?;
    Ok(StripAerodynamicsState { tail_downwash_mps: t.tail, fin_sidewash_mps: t.fin })
}

/// The crash that ends a tick from `s` whose solve failed in the ground: `s`, one tick on.
fn crashed_from(s: &SimulationState) -> SimulationState {
    let start = copy_without_flight_model(s);
    SimulationState { time: s.time + PHYSICS_DT, contact_mode: false, crashed: true, ..start }
}

/// Whether the velocity of a tick's start `s` leads under the crash height within the tick.
pub(crate) fn into_the_ground(s: &SimulationState, env: &EnvironmentSnapshot) -> bool {
    let position = std::array::from_fn(|i| s.position[i] + s.velocity[i] * PHYSICS_DT);
    below_the_crash_height(&SimulationState { position, ..copy_without_flight_model(s) }, env)
}

/// Whether a stage at `probe`, of a tick from `s`, whose evaluation gave `r` ended in the ground: the
/// strips' own solve failed, and the CG is under the crash height there or would be by the tick's
/// end (m7-strip-step7.md, rule A).
fn failed_in_the_ground<T>(
    r: &Result<T, SimError>,
    s: &SimulationState,
    probe: &SimulationState,
    env: &EnvironmentSnapshot,
) -> bool {
    #[cfg(test)]
    if !CRASH_RULE.with(std::cell::Cell::get) {
        return false;
    }
    if !matches!(r, Err(SimError::AeroSolve { .. })) {
        return false;
    }
    let below = below_the_crash_height(probe, env);
    let crash = below || into_the_ground(s, env);
    #[cfg(test)]
    BY_ITS_PATH.with(|n| n.set(n.get() + u64::from(crash && !below)));
    crash
}

/// The strips' memory for a start at `s`: settled in the steady mean wind, by `trim_aircraft`'s rule;
/// None without the group. If the targets fail, so does the start: zeros would look like a good one.
pub(crate) fn first_memory(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    s: &SimulationState,
    c: &Controls,
) -> Result<Option<StripAerodynamicsState>, SimError> {
    if group(a).is_none() {
        return Ok(None);
    }
    let weather = Weather { turbulence: 0.0, gust: env.weather.wind_speed, ..env.weather };
    settled(a, s, c, &EnvironmentSnapshot { weather, ..env.clone() }).map(Some)
}

/// The strips at one state: the definition prepared for the aircraft, the evaluator's admitted
/// settings (B, as proposed), and the state's memory. Built once in each public call and kept by
/// none, so a tick is a function of its arguments alone (item 2); the prepared definition is the
/// thread's last where it's the same to the bit ([`kept`]).
pub(crate) struct Strips<'a> {
    pub(super) prepared: Rc<Prepared>,
    pub(super) settings: Settings,
    /// The group's own. The contact tick's aircraft carry no flight model to read it from.
    pub(crate) propeller: PropellerFactorsDefinition,
    memory: &'a StripAerodynamicsState,
    pub(super) scratch: RefCell<Scratch>,
}

impl<'a> Strips<'a> {
    /// `a`'s strips with `s`'s memory; None without the group. Refuses a group without its memory,
    /// a memory without its group, and both unless they're admitted.
    pub(crate) fn of(a: &AircraftDefinition, s: &'a SimulationState) -> Result<Option<Self>, SimError> {
        checked_memory(a, s)?;
        let (Some(d), Some(memory)) = (group(a), s.flight_model.as_ref().and_then(|f| f.strips.as_ref()))
        else {
            return Ok(None);
        };
        Self::on(a, d, memory).map(Some)
    }

    /// `a`'s strips on `memory`, for the trim, whose trial states carry none.
    pub(super) fn with(a: &AircraftDefinition, memory: &'a StripAerodynamicsState) -> Result<Self, SimError> {
        let d = group(a).filter(|_| admitted()).ok_or(SimError::InvalidInput("strip aerodynamics"))?;
        Self::on(a, d, memory)
    }

    fn on(
        a: &AircraftDefinition,
        d: &StripAerodynamicsDefinition,
        memory: &'a StripAerodynamicsState,
    ) -> Result<Self, SimError> {
        let prepared = kept::prepared(a, d)?;
        let scratch = RefCell::new(Scratch::new(&prepared));
        Ok(Self { prepared, settings: Settings::bounded(), propeller: d.propeller, memory, scratch })
    }

    /// The evaluator's input at `s`, whose attitude is normalized, from the forces without the
    /// airframe at it (m7-strip-step4.md, item 2; m7-strip-step5.md, item 5).
    pub(super) fn input(
        &self,
        s: &SimulationState,
        c: &Controls,
        env: &EnvironmentSnapshot,
        a: &AircraftDefinition,
        f: &ForceResult,
    ) -> Input {
        let l = &a.limits;
        let datum = sub(s.position, rotate(s.attitude, f.cg));
        let g = from_ecef(datum);
        let sample = env.terrain.sample(g.lat, g.lon);
        let normal = unit(sample.normal);
        let up = scale(ned_basis(g.lat, g.lon)[2], -1.0);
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
            ground: Some(Ground {
                normal: unrotate(s.attitude, normal),
                datum_height: (g.altitude - sample.height_ellipsoid) * dot(normal, up),
            }),
            thrust_n: f.thrust,
            gradient: crate::wind::field::with_active_field_ref(|field| {
                field.and_then(|field| field.gradient_body(s.attitude))
            }),
        }
    }

    /// The force result at `s` on `a`: the legacy evaluator's without its airframe, and the strips'
    /// force and moment, moved from the datum to the CG, with their warning as the stall value.
    pub(crate) fn forces(
        &self,
        s: &SimulationState,
        c: &Controls,
        env: &EnvironmentSnapshot,
        a: &AircraftDefinition,
    ) -> Result<ForceResult, SimError> {
        let s = SimulationState { attitude: qnormalize(s.attitude)?, ..copy_without_flight_model(s) };
        let mut f = evaluate_forces_for_strips(&s, c, env, a, self.propeller)?;
        let input = self.input(&s, c, env, a, &f);
        count_an_evaluation();
        let mut scratch = self.scratch.borrow_mut();
        let lagged = Downwash::Lagged(self.memory);
        let out = try_evaluate_with(&self.prepared, &self.settings, &input, lagged, &mut scratch)
            .map_err(failed)?;
        f.force = add(f.force, out.force);
        f.moment = add(f.moment, sub(out.moment, cross(f.cg, out.force)));
        f.stall = out.warning;
        if !f.force.iter().chain(&f.moment).chain([&f.stall]).all(|v| v.is_finite()) {
            return Err(failed(Failure { system: FORCES, why: Why::NonFinite }));
        }
        Ok(f)
    }

    /// The memory after the tick accepted at `next`: from the tick's start, toward the targets
    /// there, over the whole tick, in contact mode too (item 4). A wreck keeps the memory it had:
    /// its pose may have no targets, and nothing reads it (item 6).
    pub(crate) fn advanced(
        &self,
        next: &SimulationState,
        c: &Controls,
        env: &EnvironmentSnapshot,
        a: &AircraftDefinition,
    ) -> Result<StripAerodynamicsState, SimError> {
        if next.crashed {
            return Ok(self.memory.clone());
        }
        fault_at(Fault::Targets)?;
        Ok(lag::advance(self.memory, &self.targets(next, c, env, a)?, PHYSICS_DT))
    }

    /// [`Strips::advanced`] after an airborne tick from `s`. The targets are a solve of the tick too,
    /// so rule A covers them: where they fail and the tick was going into the ground, `next` becomes
    /// its crash and the memory stays.
    pub(crate) fn advanced_in_the_air(
        &self,
        s: &SimulationState,
        next: &mut SimulationState,
        c: &Controls,
        env: &EnvironmentSnapshot,
        a: &AircraftDefinition,
    ) -> Result<StripAerodynamicsState, SimError> {
        let advanced = self.advanced(next, c, env, a);
        if failed_in_the_ground(&advanced, s, next, env) {
            #[cfg(test)]
            INTO_THE_GROUND.with(|n| n.set(n.get() + 1));
            *next = crashed_from(s);
            return Ok(self.memory.clone());
        }
        advanced
    }

    /// The memory's targets at `s`, which don't depend on the memory.
    fn targets(
        &self,
        s: &SimulationState,
        c: &Controls,
        env: &EnvironmentSnapshot,
        a: &AircraftDefinition,
    ) -> Result<Targets, SimError> {
        let s = SimulationState { attitude: qnormalize(s.attitude)?, ..copy_without_flight_model(s) };
        let f = evaluate_forces_for_strips(&s, c, env, a, self.propeller)?;
        let input = self.input(&s, c, env, a, &f);
        count_an_evaluation();
        try_targets(&self.prepared, &self.settings, &input, &mut self.scratch.borrow_mut()).map_err(failed)
    }

    /// An airborne tick from `s`, without its memory's update: `dynamics::advance_core`'s path
    /// out of contact mode, one RK4 step of 1/120 s, on the strips' forces (item 3).
    ///
    /// A dive can put a stage under the ground within the tick, where the strips' solve may fail. The
    /// tick would have ended in a crash, so it does: with the state it started from, its time one
    /// tick on, crashed (m7-strip-step7.md, item 7). A failure anywhere higher is the tick's error.
    pub(crate) fn advance_airborne(
        &self,
        s: &SimulationState,
        c: &Controls,
        env: &EnvironmentSnapshot,
        a: &AircraftDefinition,
        autopilot: bool,
    ) -> Result<SimulationState, SimError> {
        let mut state = copy_without_flight_model(s);
        if state.crashed {
            return Ok(state);
        }
        state.contact_mode = false;
        crate::systems::prepare(&mut state, c, a, PHYSICS_DT, autopilot);
        let (mut stage, mut in_the_ground) = (0, false);
        let stepped = step_from(state, c, env, a, PHYSICS_DT, autopilot, |probe| {
            stage += 1;
            let forces = fault_at(Fault::Stage(stage)).and_then(|()| self.forces(probe, c, env, a));
            in_the_ground = failed_in_the_ground(&forces, s, probe, env);
            derivatives_from(probe, c, a, &forces?)
        });
        if in_the_ground {
            #[cfg(test)]
            INTO_THE_GROUND.with(|n| n.set(n.get() + 1));
            return Ok(crashed_from(s));
        }
        let mut state = stepped?;
        state.crashed = below_the_crash_height(&state, env);
        Ok(state)
    }
}
