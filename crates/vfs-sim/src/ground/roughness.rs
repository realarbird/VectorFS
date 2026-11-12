//! Positional roughness in an immutable, recorded metre chart. No time, IO or random state.
//! This candidate stays test-only; the live geographic/material dependency binder is separate.
use crate::error::SimError;
use std::f64::consts::PI;
use vfs_core::{
    fdlibm::oracle::{cos, sin, sqrt},
    flight_model::SurfaceRoughnessDefinition,
    math::hypot,
};

const WAVES: usize = 8;
// Non-integral ratios break the old 16 m repetition. Each band has a differently rotated
// orthogonal pair, so neither the waves nor the gradient are tied to east/north.
const NUMBERS: [f64; 4] = [8.0, 13.014142135623732, 23.01732050807569, 41.022_360_679_775];
const ANGLES: [f64; 4] = [0.37, 0.83, 1.21, 1.66];
const CHART_RADIUS_M: f64 = 25_000.0;

#[derive(Clone, Copy, Debug)]
struct Wave {
    amplitude: f64,
    k: [f64; 2],
    phase: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Field {
    waves: [Wave; WAVES],
    maximum_rms_m: f64,
    maximum_gradient: f64,
    pub height_bound_sigmas: f64,
    pub gradient_bound_per_rms: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Sample {
    pub height_m: f64,
    pub gradient: [f64; 2],
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Envelope {
    pub rms_m: f64,
    pub gradient: [f64; 2],
}

fn finite2(v: [f64; 2]) -> bool {
    v.iter().all(|x| x.is_finite())
}

// SplitMix64 specifies the seed-to-phase mapping, rather than depending on a platform RNG.
fn phase(seed: u64, i: usize) -> f64 {
    let mut z = seed.wrapping_add((i as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^= z >> 31;
    (z >> 11) as f64 * (2.0 * PI / 9007199254740992.0)
}

impl Field {
    pub fn new(seed: u64, definition: SurfaceRoughnessDefinition) -> Result<Self, SimError> {
        let d = definition;
        if ![
            d.height_rms_m,
            d.minimum_wavelength_m,
            d.maximum_wavelength_m,
            d.maximum_height_sigmas,
            d.maximum_gradient,
        ]
        .iter()
        .all(|x| x.is_finite())
            || d.height_rms_m < 0.0
            || d.minimum_wavelength_m <= 0.0
            || d.maximum_wavelength_m < d.minimum_wavelength_m
            || d.maximum_height_sigmas < 0.0
            || d.maximum_gradient < 0.0
        {
            return Err(SimError::InvalidInput("ground roughness definition"));
        }
        // Keep the approved amplitude~frequency^-2 spectrum. 0.5% wavelength margin is
        // reserved for the geographic binder's chart distortion; the chart itself is metres.
        let period = 8.0 * d.maximum_wavelength_m * 0.995;
        if period / NUMBERS[3] < d.minimum_wavelength_m {
            return Err(SimError::InvalidInput("ground roughness wavelength band"));
        }
        let weights = NUMBERS.map(|n| (8.0 / n) * (8.0 / n));
        let normalization = sqrt(weights.iter().map(|a| a * a).sum());
        let waves = std::array::from_fn(|i| {
            let band = i / 2;
            let angle = ANGLES[band] + (i % 2) as f64 * PI / 2.0;
            let k = 2.0 * PI * NUMBERS[band] / period;
            Wave {
                amplitude: weights[band] / normalization,
                k: [k * cos(angle), k * sin(angle)],
                phase: phase(seed, i),
            }
        });
        let height_bound_sigmas = waves.iter().map(|w| w.amplitude).sum::<f64>();
        // Max norm over the vertices of the Minkowski sum of wave-gradient segments.
        // The norm is convex, so this bounds EVERY point, not merely a sampled grid.
        let mut gradient_bound_per_rms = 0.0_f64;
        for signs in 0..(1 << WAVES) {
            let mut g = [0.0; 2];
            for (i, wave) in waves.iter().enumerate() {
                let sign = if signs & (1 << i) == 0 { -1.0 } else { 1.0 };
                for (j, v) in g.iter_mut().enumerate() {
                    *v += sign * wave.amplitude * wave.k[j];
                }
            }
            gradient_bound_per_rms = gradient_bound_per_rms.max(hypot(&g));
        }
        if height_bound_sigmas > d.maximum_height_sigmas
            || gradient_bound_per_rms * d.height_rms_m > d.maximum_gradient
        {
            return Err(SimError::InvalidInput("ground roughness caps cannot support achieved RMS"));
        }
        Ok(Self {
            waves,
            maximum_rms_m: d.height_rms_m,
            maximum_gradient: d.maximum_gradient,
            height_bound_sigmas,
            gradient_bound_per_rms,
        })
    }

    /// The caller's envelope is the *same differentiable function* used for its RMS value.
    /// The product-rule term is mandatory, including where the material has zero roughness.
    pub fn sample(&self, xy_m: [f64; 2], envelope: Envelope) -> Result<Sample, SimError> {
        if !finite2(xy_m)
            || hypot(&xy_m) > CHART_RADIUS_M
            || !envelope.rms_m.is_finite()
            || envelope.rms_m < 0.0
            || !finite2(envelope.gradient)
            || envelope.rms_m > self.maximum_rms_m
        {
            return Err(SimError::InvalidInput("ground roughness chart/envelope"));
        }
        let bound = envelope.rms_m * self.gradient_bound_per_rms
            + self.height_bound_sigmas * hypot(&envelope.gradient);
        if bound > self.maximum_gradient {
            return Err(SimError::InvalidInput("ground roughness blend grade"));
        }
        let mut field = 0.0;
        let mut gradient = [0.0; 2];
        for w in &self.waves {
            let p = w.k[0] * xy_m[0] + w.k[1] * xy_m[1] + w.phase;
            field += w.amplitude * cos(p);
            for (j, g) in gradient.iter_mut().enumerate() {
                *g -= w.amplitude * w.k[j] * sin(p);
            }
        }
        let result = Sample {
            height_m: envelope.rms_m * field,
            gradient: std::array::from_fn(|j| envelope.rms_m * gradient[j] + field * envelope.gradient[j]),
        };
        if !result.height_m.is_finite() || !finite2(result.gradient) {
            return Err(SimError::NonFinite("ground roughness"));
        }
        Ok(result)
    }
}

/// Quintic smoothstep across a signed-distance material boundary. `distance_gradient` is
/// its derivative in the very same chart, not an unrelated sampled terrain normal.
/// Multiple boundaries require a differentiable partition of unity from the material binder.
pub(super) fn blend(
    from_rms_m: f64,
    to_rms_m: f64,
    distance_m: f64,
    distance_gradient: [f64; 2],
    width_m: f64,
) -> Result<Envelope, SimError> {
    if ![from_rms_m, to_rms_m, distance_m, width_m].iter().all(|v| v.is_finite())
        || from_rms_m < 0.0
        || to_rms_m < 0.0
        || width_m <= 0.0
        || !finite2(distance_gradient)
    {
        return Err(SimError::InvalidInput("ground roughness material blend"));
    }
    let u = (distance_m / width_m + 0.5).clamp(0.0, 1.0);
    let polynomial = |v: f64| v * v * v * (10.0 + v * (-15.0 + 6.0 * v));
    // Evaluate from the nearer endpoint: cancellation near one must not manufacture a
    // negative RMS when blending all the way to a smooth surface.
    let s = if u <= 0.5 { polynomial(u) } else { 1.0 - polynomial(1.0 - u) };
    let ds = 30.0 * u * u * (1.0 - u) * (1.0 - u) / width_m;
    let delta = to_rms_m - from_rms_m;
    Ok(Envelope { rms_m: from_rms_m + delta * s, gradient: distance_gradient.map(|g| g * delta * ds) })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn definition(rms: f64) -> SurfaceRoughnessDefinition {
        SurfaceRoughnessDefinition {
            height_rms_m: rms,
            minimum_wavelength_m: 0.35,
            maximum_wavelength_m: 2.0,
            maximum_height_sigmas: 3.0,
            maximum_gradient: 0.04,
        }
    }
    fn envelope(rms: f64) -> Envelope {
        Envelope { rms_m: rms, gradient: [0.0; 2] }
    }

    #[test]
    fn achieved_rms_and_continuous_caps_cover_every_approved_material() {
        let f = Field::new(0x763766735f6d37, definition(0.0035)).unwrap();
        let mut sum = 0.0;
        let mut square = 0.0;
        let mut peak = 0.0_f64;
        let mut grade = 0.0_f64;
        // Incommensurate spacing over a 1 km square avoids a grid locking to wave periods.
        for x in 0..512 {
            for y in 0..512 {
                let s = f.sample([x as f64 * 1.953125, y as f64 * 1.95703125], envelope(0.0035)).unwrap();
                sum += s.height_m / 0.0035;
                square += (s.height_m / 0.0035).powi(2);
                peak = peak.max(s.height_m.abs() / 0.0035);
                grade = grade.max(hypot(&s.gradient) / 0.0035);
            }
        }
        let achieved = sqrt(square / (512.0 * 512.0));
        assert!(sum.abs() / (512.0 * 512.0) < 0.002);
        assert!((achieved - 1.0).abs() < 0.005, "achieved {achieved}");
        assert!(peak <= f.height_bound_sigmas && f.height_bound_sigmas < 2.856);
        assert!(grade <= f.gradient_bound_per_rms);
        for rms in [0.0015, 0.002, 0.003, 0.0035] {
            let d = definition(rms);
            assert!(peak * rms < 3.0 * rms);
            // Includes even a full dirt-to-zero transition; 16 m is a proposed envelope width.
            let blend_bound = f.gradient_bound_per_rms * rms + f.height_bound_sigmas * 1.875 * rms / 16.0;
            assert!(blend_bound < 0.031168515, "{rms}: {blend_bound}");
            Field::new(9, d).unwrap();
        }
        eprintln!(
            "roughness: achieved unit RMS={achieved}, mean={}, sampled height={peak}, grade={grade}, bounds=({}, {})",
            sum / (512.0 * 512.0),
            f.height_bound_sigmas,
            f.gradient_bound_per_rms
        );
    }

    #[test]
    fn the_material_gradient_is_the_derivative_of_the_same_height() {
        let f = Field::new(87, definition(0.0035)).unwrap();
        for x in [-8.00001, -8.0, -7.99999, -3.3, 0.0, 4.2, 7.99999, 8.0, 8.00001] {
            let at = |p: [f64; 2]| f.sample(p, blend(0.0035, 0.0, p[0], [1.0, 0.0], 16.0).unwrap()).unwrap();
            let p = [x, -2.13];
            let s = at(p);
            for j in 0..2 {
                let mut a = p;
                let mut b = p;
                a[j] -= 1e-5;
                b[j] += 1e-5;
                let numerical = (at(b).height_m - at(a).height_m) / 2e-5;
                assert!((numerical - s.gradient[j]).abs() < 2e-10, "{x} {j}: {numerical} {}", s.gradient[j]);
            }
        }
        assert!(f.sample([0.0; 2], blend(0.0, 0.0035, 0.0, [1.0, 0.0], 0.01).unwrap()).is_err());
    }

    #[test]
    fn a_taxi_trace_is_positional_seeded_and_does_not_repeat_at_the_old_period() {
        let f = Field::new(13, definition(0.0035)).unwrap();
        let other = Field::new(14, definition(0.0035)).unwrap();
        let env = envelope(0.0035);
        for heading in [0.0, 0.37, 1.1, PI / 2.0] {
            for shift in [16.0, 32.0, 128.0, 1000.0, 10_000.0, 40_000.0] {
                let mut difference = 0.0;
                let mut seed_difference = 0.0;
                for i in 0..257 {
                    let d = -20_000.0 + i as f64 * 0.137;
                    let p = [d * cos(heading), d * sin(heading)];
                    let q = [(d + shift) * cos(heading), (d + shift) * sin(heading)];
                    let a = f.sample(p, env).unwrap().height_m;
                    assert_eq!(a.to_bits(), f.sample(p, env).unwrap().height_m.to_bits());
                    difference += (a - f.sample(q, env).unwrap().height_m).powi(2);
                    seed_difference += (a - other.sample(p, env).unwrap().height_m).powi(2);
                }
                assert!(sqrt(difference / 257.0) > 0.0001, "heading {heading}, shift {shift}");
                assert!(sqrt(seed_difference / 257.0) > 0.0001);
            }
        }
    }

    #[test]
    fn unsupported_coordinates_and_spectra_fail_closed() {
        let f = Field::new(0, definition(0.0035)).unwrap();
        for p in [[f64::NAN, 0.0], [25_000.1, 0.0]] {
            assert!(f.sample(p, envelope(0.0015)).is_err());
        }
        assert!(Field::new(0, definition(0.012)).is_err());
        assert!(
            Field::new(0, SurfaceRoughnessDefinition { minimum_wavelength_m: 1.0, ..definition(0.0015) })
                .is_err()
        );
    }
}
