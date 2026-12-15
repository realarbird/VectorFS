//! The propwash (m7-strip-step3.md, item 2): momentum theory on the actual thrust at the disk,
//! the axial increment aft of it on a vortex cylinder's axis, the slipstream's radius by
//! continuity, and a strip's share of it, with a smooth edge band.
//!
//! Step 3's seam: every function returns NaN until step 3's code.
use vfs_core::math::Vec3;

use super::geometry::Propwash;

/// The share's samples per strip: the midpoints of 8 equal parts of its span segment.
pub(crate) const SAMPLES: usize = 8;

/// v_i, solving T⁺ = 2ρA v_i (V₀ + v_i) with T⁺ = max(0, `thrust`), V₀ = max(0, `forward`) and
/// A = πR²; 0 at zero thrust.
pub(crate) fn induced_velocity(thrust: f64, forward: f64, density: f64, radius: f64) -> f64 {
    let _ = (thrust, forward, density, radius);
    f64::NAN
}

/// Δu(ξ) = v_i (1 + ξ / √(R² + ξ²)), the axial increment at ξ aft of the disk.
pub(crate) fn increment(induced: f64, radius: f64, xi: f64) -> f64 {
    let _ = (induced, radius, xi);
    f64::NAN
}

/// R_s(ξ) = R √((V₀ + v_i) / (V₀ + Δu(ξ))), V₀ clamped at 0; R when v_i = 0.
pub(crate) fn slipstream_radius(induced: f64, forward: f64, radius: f64, xi: f64) -> f64 {
    let _ = (induced, forward, radius, xi);
    f64::NAN
}

/// A strip's share of a slipstream of radius `r_s`: the mean of 1 − smoothstep(R_s − b/2,
/// R_s + b/2, ρ) at [`SAMPLES`] points along the segment from `a` to `b`, ρ each one's distance
/// from the disk's axis. A strip's bound segment has its quarter-chord segment's y and z, so the
/// same ρ.
pub(crate) fn share(disk: &Propwash, a: Vec3, b: Vec3, r_s: f64) -> f64 {
    let _ = (disk, a, b, r_s);
    f64::NAN
}
