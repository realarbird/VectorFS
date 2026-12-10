//! M7 slice 3 atmospheric disturbances: test-only Dryden filters and counter-based noise
//! (Step 2 of `docs/design/m7-atmospheric-disturbances.md`, frozen spec in
//! `docs/design/m7-wind-profile.md`).
pub(crate) mod dryden;
pub(crate) mod noise;

#[allow(dead_code)]
mod profile {
    include!("../../../../docs/design/m7-wind-profile.rs");
}

mod tests;
