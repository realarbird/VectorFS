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
pub use error::{GroundSolveFailure, SimError};

pub mod autopilot;
pub mod trim;
pub mod validation;

pub mod engine;
pub mod recording;

/// M7 ground handling: reached only behind the admission guard, which stays closed in
/// production until adapter step 4 (docs/design/m7-adapter-step2.md).
mod ground;

/// M7 slice 3 atmospheric disturbances (step 2: test-only Dryden filters and noise,
/// docs/design/m7-wind-profile.md). Zero production code path until step 3.
#[cfg(test)]
mod wind;
