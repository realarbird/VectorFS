//! M7 slice 2's strip aerodynamics, the evaluator over the frozen profile
//! (docs/design/m7-strip-step2.md). Production's tick reaches it through [`live`] alone, whose guard
//! is off in every build but the crate's unit tests (docs/design/m7-strip-step5.md).
#![cfg_attr(not(test), allow(dead_code))]

mod evaluate;
mod geometry;
mod kept;
mod lag;
pub(crate) mod live;
mod propwash;
mod section;
mod solve;
pub(crate) mod trim;
mod validation;
mod vortex;
pub(crate) mod wheels;

#[cfg(test)]
mod altitude_hold;
#[cfg(test)]
pub(crate) mod calibrated;
#[cfg(test)]
mod cases;
#[cfg(test)]
mod checks;
#[cfg(test)]
mod comparison;
#[cfg(test)]
mod convergence;
#[cfg(test)]
mod cost;
#[cfg(test)]
mod diagnostic;
#[cfg(test)]
mod explore7;
#[cfg(test)]
mod explore_r4;
#[cfg(test)]
mod fade;
#[cfg(test)]
pub(crate) mod fit;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod flaps_finding;
#[cfg(test)]
pub(crate) mod flight;
#[cfg(test)]
mod gate2;
#[cfg(test)]
mod gate3;
#[cfg(test)]
mod gate4;
#[cfg(test)]
mod gate5;
#[cfg(test)]
mod gate6;
#[cfg(test)]
mod gate7;
#[cfg(test)]
mod gate7r1;
#[cfg(test)]
mod gate_a;
#[cfg(test)]
mod gate_b;
#[cfg(test)]
mod gate_d2;
#[cfg(test)]
mod gate_e;
#[cfg(test)]
mod gate_e_profile;
#[cfg(test)]
mod gate_gg;
#[cfg(test)]
mod gate_h;
#[cfg(test)]
mod gate_s;
#[cfg(test)]
mod gate_st;
#[cfg(test)]
mod gate_t;
#[cfg(test)]
mod gate_u;
#[cfg(test)]
mod gate_v;
#[cfg(test)]
mod gate_w;
#[cfg(test)]
mod ground_pauses;
#[cfg(test)]
mod heading_hold;
#[cfg(test)]
mod jump_180;
#[cfg(test)]
mod legacy;
#[cfg(test)]
mod profile_runs;
#[cfg(test)]
mod report3;
#[cfg(test)]
mod report4;
#[cfg(test)]
pub(crate) mod revision2;
#[cfg(test)]
mod rotary;
#[cfg(test)]
mod section_past_90;
#[cfg(test)]
mod spin_diagnosis;
#[cfg(test)]
mod spin_entries;
#[cfg(test)]
pub(crate) mod tap;
/// The trainer's frozen strip profile (docs/design/m7-strip-profile.rs, m7-strip-step1.md):
/// test-only until its evaluator is admitted.
#[cfg(test)]
pub(crate) mod profile {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/m7-strip-profile.rs"));
}
