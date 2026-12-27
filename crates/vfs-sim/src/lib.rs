//! DOM-free native flight dynamics, systems, autopilot and deterministic replay.
pub mod aerodynamics;
pub mod aircraft;
pub mod atmosphere;
pub mod dynamics;
pub mod error;
pub mod integrator;
pub mod sensors;
pub mod systems;
pub mod terrain;
pub mod types;
pub use error::{AeroSolveFailure, AeroSystem, GroundSolveFailure, SimError};
/// The M7 gates' scripted pilot, for the `m7_tick_cost` example (`m7-harness` feature).
#[cfg(feature = "m7-harness")]
pub use ground::pilot;
/// The contact solve's own time, for the `m7_tick_cost` example (`timing` feature).
#[cfg(feature = "timing")]
pub mod timing;

pub mod autopilot;
pub mod guide;
#[cfg(test)]
mod guided;
pub mod trim;
pub mod validation;

pub mod engine;
/// The acceptance harness's conditions and pilots, for the M7 calibration's tests
/// (docs/design/m7-calibration-ground-harness.md, m7-calibration-fit.md).
#[cfg(test)]
mod handbook;
pub mod recording;
/// How the tests look at the airplane's stance (docs/design/m7-stance-plan.md).
#[cfg(test)]
mod stance;
/// The tick atmosphere fix's identity gates (docs/design/m7-tick-cost-proposal.md).
#[cfg(test)]
mod tick_identity;

/// M7 ground handling: reached only for its one installation, admitted by identity (adapter
/// step 4, docs/design/m7-adapter-step4.md).
mod ground;

/// M7 slice 3 atmospheric disturbances: reached only for admitted installations by identity
/// (`docs/design/m7-wind-admission.md`).
mod wind;

/// M7 slice 2's strip aerodynamics: test-only until its admission
/// (`docs/design/m7-strip-step2.md`).
mod strips;
