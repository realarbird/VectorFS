//! The strips' air for the taxi harness (docs/design/m7-calibration-ground-harness.md): step 4's
//! forces and its airborne tick, with the lags' memory beside them, as `ground::taxi`'s `Strips`
//! provider takes them. Test-only.
//!
//! The memory rule on both sides of contact mode is step 4's item 4: every evaluation in a tick
//! reads the memory as it was at the tick's start; after the tick is accepted, the targets at
//! the accepted state, then `advance`.
use std::cell::{Cell, RefCell};
use std::sync::Arc;

use vfs_core::flight_model::StripAerodynamicsState;
use vfs_core::types::{AircraftDefinition, Controls, EnvironmentSnapshot, ForceResult, SimulationState};

use super::evaluate::{Downwash, Scratch};
use super::flight::{Fault, Flight, FlightError, Harness, injected, record_stage};
use super::lag::advance;
use super::profile;

/// The provider: step 4's harness on the taxi's smooth copy, whose wheels can't reach the
/// ground (item 6), and the strips' memory.
pub(crate) struct StripAir {
    pub(crate) harness: Arc<Harness>,
    pub(crate) memory: StripAerodynamicsState,
    /// The evaluator's workspace; it carries nothing from one evaluation to the next.
    scratch: RefCell<Scratch>,
    /// The tick's contact evaluations so far, for the planted failures.
    evaluations: Cell<u8>,
}

impl Clone for StripAir {
    fn clone(&self) -> Self {
        Self {
            harness: self.harness.clone(),
            memory: self.memory.clone(),
            scratch: RefCell::new(self.harness.scratch()),
            evaluations: self.evaluations.clone(),
        }
    }
}

impl std::fmt::Debug for StripAir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StripAir").field("memory", &self.memory).finish_non_exhaustive()
    }
}

impl StripAir {
    /// The frozen profile on `smooth`, the memory at its targets at `s` (item 4).
    pub(crate) fn new(
        smooth: AircraftDefinition,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
    ) -> Result<Self, FlightError> {
        let harness = Harness::new(smooth, profile::strip_profile().0)?;
        let mut scratch = harness.scratch();
        let memory = harness.initial_memory(env, s, c, &mut scratch)?;
        Ok(Self {
            harness: Arc::new(harness),
            memory,
            scratch: RefCell::new(scratch),
            evaluations: Cell::new(0),
        })
    }

    /// A tick begins: its contact evaluations count from one.
    pub(crate) fn begin(&self) {
        self.evaluations.set(0);
    }

    /// The force and moment at a contact substep's state, whose attitude the integrator has
    /// normalized, on the memory at the tick's start.
    pub(crate) fn forces(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
    ) -> Result<ForceResult, FlightError> {
        self.evaluations.set(self.evaluations.get().saturating_add(1));
        injected(Fault::Stage(self.evaluations.get()))?;
        let mut scratch = self.scratch.borrow_mut();
        let (f, _) = self.harness.forces(env, s, c, Downwash::Lagged(&self.memory), &mut scratch)?;
        record_stage(&scratch);
        Ok(f)
    }

    /// The memory after an accepted contact tick of `dt` ending at `s`.
    pub(crate) fn advanced(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        dt: f64,
    ) -> Result<StripAerodynamicsState, FlightError> {
        injected(Fault::Targets)?;
        let targets = self.harness.targets(env, s, c, &mut self.scratch.borrow_mut())?;
        Ok(advance(&self.memory, &targets, dt))
    }

    /// The rule itself from the memory `from`, for the hand-over's check: the targets at `s`,
    /// computed afresh, then `advance`.
    pub(crate) fn advanced_from(
        &self,
        from: &StripAerodynamicsState,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        dt: f64,
    ) -> StripAerodynamicsState {
        let targets = self.harness.targets(env, s, c, &mut self.harness.scratch()).unwrap();
        advance(from, &targets, dt)
    }

    /// A tick out of contact mode: step 4's, from `s` and the memory (item 1).
    pub(crate) fn tick(
        &self,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        dt: f64,
    ) -> Result<Flight, FlightError> {
        let flight = Flight { state: s.clone(), memory: self.memory.clone() };
        self.harness.tick(env, &flight, c, &mut self.scratch.borrow_mut(), dt)
    }
}
