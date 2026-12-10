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

/// M7 ground handling: reached only for its one installation, admitted by identity (adapter
/// step 4, docs/design/m7-adapter-step4.md).
mod ground;

/// M7 slice 3 atmospheric disturbances: reached only for admitted installations by identity
/// (`docs/design/m7-wind-admission.md`).
mod wind;
