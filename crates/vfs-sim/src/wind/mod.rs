//! M7 slice 3 atmospheric disturbances: test-only Dryden filters, counter-based noise,
//! ridge lift, and thermals (`docs/design/m7-wind-profile.md`,
//! `docs/design/m7-wind-ridge-thermals.md`).
pub(crate) mod dryden;
pub(crate) mod field;
pub(crate) mod noise;
pub(crate) mod ridge;
pub(crate) mod thermals;

#[allow(dead_code)]
mod profile {
    include!("../../../../docs/design/m7-wind-profile.rs");
}

mod replay;
mod tests;
