//! The lags and their memory (m7-strip-step3.md, items 3 and 4): each tail and fin strip's
//! target, the instantaneous wake value at the accepted state, and τᵢ; the exact update after an
//! accepted step; the initial memory; and `strips::checked_memory` (m7-strip-step1.md, item 6).
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::{LiftingSurfaceKind, StripAerodynamicsDefinition, StripAerodynamicsState};

use super::evaluate::{Failure, Input, Scratch, Settings, try_wing_targets};
use super::geometry::Prepared;
use crate::error::SimError;

/// Each lag's target tᵢ and time constant τᵢ at one state: the tail's strips, then the fin's,
/// in surface and strip order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Targets {
    pub(crate) tail: Vec<f64>,
    pub(crate) fin: Vec<f64>,
    pub(crate) tail_tau: Vec<f64>,
    pub(crate) fin_tau: Vec<f64>,
}

/// The targets at a state: the wing solved alone, then the wake products (item 3). They don't
/// depend on the memory, which this doesn't take.
pub(crate) fn try_targets(
    p: &Prepared,
    s: &Settings,
    input: &Input,
    scratch: &mut Scratch,
) -> Result<Targets, Failure> {
    try_wing_targets(p, s, input, scratch)?;
    #[cfg(test)]
    super::tap::values(
        scratch.tail_wake.iter().chain(&scratch.fin_wake).chain(&scratch.tail_tau).chain(&scratch.fin_tau),
    );
    Ok(Targets {
        tail: scratch.tail_wake.clone(),
        fin: scratch.fin_wake.clone(),
        tail_tau: scratch.tail_tau.clone(),
        fin_tau: scratch.fin_tau.clone(),
    })
}

/// [`try_targets`], for the gates: a failure fails them by panicking with it.
pub(crate) fn targets(p: &Prepared, s: &Settings, input: &Input, scratch: &mut Scratch) -> Targets {
    try_targets(p, s, input, scratch).unwrap_or_else(|f| panic!("the targets failed closed: {f}"))
}

/// lᵢ ← tᵢ + (lᵢ − tᵢ) exp(−h / τᵢ), with fdlibm.
fn step(lagged: &[f64], target: &[f64], tau: &[f64], h: f64) -> Vec<f64> {
    assert!(
        lagged.len() == target.len() && tau.len() == target.len(),
        "the memory's lengths are the targets'"
    );
    lagged.iter().zip(target).zip(tau).map(|((&l, &t), &tau)| t + (l - t) * fdlibm::exp(-h / tau)).collect()
}

/// The update after an accepted step of `h` (item 3): the exact solution of τ l' = t − l for a
/// target held over the step. It returns a target to the bit.
pub(crate) fn advance(memory: &StripAerodynamicsState, t: &Targets, h: f64) -> StripAerodynamicsState {
    StripAerodynamicsState {
        tail_downwash_mps: step(&memory.tail_downwash_mps, &t.tail, &t.tail_tau, h),
        fin_sidewash_mps: step(&memory.fin_sidewash_mps, &t.fin, &t.fin_tau, h),
    }
}

/// The initial memory: the targets at the initial state (item 4).
pub(crate) fn initial_memory(
    p: &Prepared,
    s: &Settings,
    input: &Input,
    scratch: &mut Scratch,
) -> StripAerodynamicsState {
    let t = targets(p, s, input, scratch);
    StripAerodynamicsState { tail_downwash_mps: t.tail, fin_sidewash_mps: t.fin }
}

/// `strips::checked_memory` (m7-strip-step1.md, item 6): refuses a tail length that isn't the
/// horizontal-tail surfaces' strip sum, a fin length that isn't the fin surfaces', and any value
/// that isn't finite.
pub(crate) fn checked_memory(
    d: &StripAerodynamicsDefinition,
    m: &StripAerodynamicsState,
) -> Result<(), SimError> {
    let strips = |kind: LiftingSurfaceKind| -> usize {
        d.surfaces.iter().filter(|s| s.kind == kind).map(|s| s.strips as usize).sum()
    };
    if m.tail_downwash_mps.len() != strips(LiftingSurfaceKind::HorizontalTail) {
        return Err(SimError::InvalidInput("strip memory: the tail's length"));
    }
    if m.fin_sidewash_mps.len() != strips(LiftingSurfaceKind::Fin) {
        return Err(SimError::InvalidInput("strip memory: the fin's length"));
    }
    if !m.tail_downwash_mps.iter().chain(&m.fin_sidewash_mps).all(|x| x.is_finite()) {
        return Err(SimError::InvalidInput("strip memory: a value isn't finite"));
    }
    Ok(())
}
