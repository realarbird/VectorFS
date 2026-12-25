//! M7 slice 3 atmospheric disturbances: MIL-F-8785C Dryden turbulence, counter-based noise,
//! terrain-slope ridge lift, and Allen thermals (`docs/design/m7-wind-profile.md`,
//! `docs/design/m7-wind-ridge-thermals.md`, `docs/design/m7-wind-admission.md`).
pub(crate) mod dryden;
pub(crate) mod field;
pub(crate) mod noise;
pub(crate) mod ridge;
pub(crate) mod thermals;

pub(crate) mod profile {
    include!("../../../../docs/design/m7-wind-profile.rs");
}

#[cfg(test)]
pub(crate) mod replay;
#[cfg(test)]
mod tests;
