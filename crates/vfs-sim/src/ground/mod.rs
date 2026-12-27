//! Opt-in M7 ground handling; the public evaluator remains fail-closed for every other flight
//! model. Production reaches it only through `live`, for the one installation it admits by
//! identity (adapter step 4), and the parts only the gates use are allowed to be unused outside
//! tests.
#![cfg_attr(not(test), allow(dead_code))]
mod assembly;
mod integrate;
#[cfg(test)]
mod kjac;
pub(crate) mod live;
mod mass;
mod material;
#[cfg(any(test, feature = "m7-harness"))]
pub mod pilot;
mod predict;
/// The frozen ground profile (docs/design/m7-ground-profile-revised.rs, unchanged), included as
/// the harness includes it: the installation's ground definition (adapter step 4, item 2).
pub(crate) mod profile {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/m7-ground-profile-revised.rs"));
}
#[cfg(test)]
pub(crate) mod replay_gate;
mod roughness;
mod solver;
#[cfg(test)]
pub(crate) use solver::{Rule, capture, pauses};
mod steering;
mod support;
#[cfg(test)]
mod taxi;
#[cfg(test)]
pub(crate) use taxi::static_run_up_rpm;
