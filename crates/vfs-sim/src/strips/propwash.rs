//! The propwash (m7-strip-step3.md, item 2): momentum theory on the actual thrust at the disk,
//! the axial increment aft of it on a vortex cylinder's axis, the slipstream's radius by
//! continuity, and a strip's share of it, with a smooth edge band.
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::math::{Vec3, smoothstep};

use super::geometry::Propwash;

/// The share's samples per strip: the midpoints of 8 equal parts of its span segment.
pub(crate) const SAMPLES: usize = 8;

/// max(0, x), a NaN kept so the evaluation fails closed on it.
fn positive(x: f64) -> f64 {
    if x <= 0.0 { 0.0 } else { x }
}

/// v_i, solving T⁺ = 2ρA v_i (V₀ + v_i) with T⁺ = max(0, `thrust`), V₀ = max(0, `forward`) and
/// A = πR²: (T⁺ / ρA) / (V₀ + √(V₀² + 2T⁺ / ρA)), which doesn't cancel when T⁺ is small next to
/// V₀². Exactly 0 at zero thrust.
pub(crate) fn induced_velocity(thrust: f64, forward: f64, density: f64, radius: f64) -> f64 {
    let (thrust, forward) = (positive(thrust), positive(forward));
    if thrust == 0.0 {
        return 0.0;
    }
    let k = thrust / (density * std::f64::consts::PI * radius * radius);
    k / (forward + fdlibm::sqrt(forward * forward + 2.0 * k))
}

/// Δu(ξ) = v_i (1 + ξ / √(R² + ξ²)), the axial increment at ξ aft of the disk on the axis of a
/// semi-infinite cylinder of uniform vorticity: v_i at the disk, 2 v_i far aft.
pub(crate) fn increment(induced: f64, radius: f64, xi: f64) -> f64 {
    induced * (1.0 + xi / fdlibm::sqrt(radius * radius + xi * xi))
}

/// R_s(ξ) = R √((V₀ + v_i) / (V₀ + Δu(ξ))), V₀ clamped at 0, by continuity through the disk;
/// R when v_i = 0.
pub(crate) fn slipstream_radius(induced: f64, forward: f64, radius: f64, xi: f64) -> f64 {
    if induced == 0.0 {
        return radius;
    }
    let forward = positive(forward);
    radius * fdlibm::sqrt((forward + induced) / (forward + increment(induced, radius, xi)))
}

/// A strip's share of a slipstream of radius `r_s`: the mean of 1 − smoothstep(R_s − b/2,
/// R_s + b/2, ρ) at [`SAMPLES`] points along the segment from `a` to `b`, ρ each one's distance
/// from the disk's axis. A strip's bound segment has its quarter-chord segment's y and z, so the
/// same ρ. Exactly 1 wholly inside R_s − b/2 and 0 wholly outside R_s + b/2.
pub(crate) fn share(disk: &Propwash, a: Vec3, b: Vec3, r_s: f64) -> f64 {
    let (inner, outer) = (r_s - 0.5 * disk.band, r_s + 0.5 * disk.band);
    let mut sum = 0.0;
    for k in 0..SAMPLES {
        let t = (2 * k + 1) as f64 / (2 * SAMPLES) as f64;
        let y = a[1] + t * (b[1] - a[1]) - disk.hub[1];
        let z = a[2] + t * (b[2] - a[2]) - disk.hub[2];
        sum += 1.0 - smoothstep(inner, outer, fdlibm::sqrt(y * y + z * z));
    }
    sum / SAMPLES as f64
}
