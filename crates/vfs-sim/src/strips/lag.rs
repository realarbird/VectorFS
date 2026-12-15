//! The lags and their memory (m7-strip-step3.md, items 3 and 4): each tail and fin strip's
//! target, the instantaneous wake value at the accepted state, and τᵢ; the exact update after an
//! accepted step; the initial memory; and `strips::checked_memory` (m7-strip-step1.md, item 6).
//!
//! Step 3's seam: the targets and the initial memory are NaN, the update leaves the memory as
//! it was, and `checked_memory` accepts everything, until step 3's code.
use vfs_core::flight_model::{StripAerodynamicsDefinition, StripAerodynamicsState};

use super::evaluate::{Failure, Input, Scratch, Settings};
use super::geometry::{FIN, Prepared, TAIL};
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

/// The targets at a state: the wing solved alone, then the wake products (item 3).
pub(crate) fn try_targets(
    p: &Prepared,
    s: &Settings,
    input: &Input,
    scratch: &mut Scratch,
) -> Result<Targets, Failure> {
    let _ = (s, input, scratch);
    let nan = |k: usize| vec![f64::NAN; p.systems[k].len()];
    Ok(Targets { tail: nan(TAIL), fin: nan(FIN), tail_tau: nan(TAIL), fin_tau: nan(FIN) })
}

/// [`try_targets`], for the gates: a failure fails them by panicking with it.
pub(crate) fn targets(p: &Prepared, s: &Settings, input: &Input, scratch: &mut Scratch) -> Targets {
    try_targets(p, s, input, scratch).unwrap_or_else(|f| panic!("the targets failed closed: {f}"))
}

/// The update after an accepted step of `h`: lᵢ ← tᵢ + (lᵢ − tᵢ) exp(−h / τᵢ), with fdlibm.
pub(crate) fn advance(memory: &StripAerodynamicsState, t: &Targets, h: f64) -> StripAerodynamicsState {
    let _ = (t, h);
    memory.clone()
}

/// The initial memory: the targets at the initial state (item 4).
pub(crate) fn initial_memory(
    p: &Prepared,
    s: &Settings,
    input: &Input,
    scratch: &mut Scratch,
) -> StripAerodynamicsState {
    let _ = (s, input, scratch);
    StripAerodynamicsState {
        tail_downwash_mps: vec![f64::NAN; p.systems[TAIL].len()],
        fin_sidewash_mps: vec![f64::NAN; p.systems[FIN].len()],
    }
}

/// `strips::checked_memory` (m7-strip-step1.md, item 6): refuses a tail length that isn't the
/// horizontal-tail surfaces' strip sum, a fin length that isn't the fin surfaces', and any value
/// that isn't finite.
pub(crate) fn checked_memory(
    d: &StripAerodynamicsDefinition,
    m: &StripAerodynamicsState,
) -> Result<(), SimError> {
    let _ = (d, m);
    Ok(())
}
