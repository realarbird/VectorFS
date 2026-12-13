//! M7 slice 2's strip aerodynamics, the evaluator over the frozen profile
//! (docs/design/m7-strip-step2.md). Test-only: nothing in production calls it (gate P).
#![cfg_attr(not(test), allow(dead_code))]

mod evaluate;
mod geometry;
mod section;
mod solve;
mod vortex;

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
mod fixture;
#[cfg(test)]
mod gate2;
#[cfg(test)]
mod gate3;
#[cfg(test)]
mod gate_e;
#[cfg(test)]
mod legacy;
