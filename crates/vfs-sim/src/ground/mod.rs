//! Opt-in M7 ground handling under construction; the public evaluator remains fail-closed.
//! Production reaches it only through `live`, behind admission that stays refused until
//! adapter step 4, so the parts only the gates use yet are allowed to be unused outside tests.
#![cfg_attr(not(test), allow(dead_code))]
mod assembly;
mod integrate;
#[cfg(test)]
mod kjac;
pub(crate) mod live;
mod mass;
mod material;
mod predict;
#[cfg(test)]
mod replay_gate;
mod roughness;
mod solver;
mod steering;
mod support;
#[cfg(test)]
mod taxi;
