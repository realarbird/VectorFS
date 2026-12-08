//! Positional roughness in an immutable, recorded metre chart. No time, IO or random state.
//! This candidate stays test-only; the live geographic/material dependency binder is separate.
use crate::error::SimError;
use std::f64::consts::PI;
use vfs_core::{
    fdlibm::oracle::{cos, sin, sqrt},
    flight_model::SurfaceRoughnessDefinition,
    geodesy::{ned_basis, to_ecef},
    math::{Vec3, add, dot, hypot, scale, sub, unit},
};

const WAVES: usize = 8;
// Non-integral ratios break the old 16 m repetition. Each band has a differently rotated
// orthogonal pair, so neither the waves nor the gradient are tied to east/north.
const NUMBERS: [f64; 4] = [8.0, 13.014142135623732, 23.01732050807569, 41.022_360_679_775];
const ANGLES: [f64; 4] = [0.37, 0.83, 1.21, 1.66];
const CHART_RADIUS_M: f64 = 25_000.0;
/// The chart lattice's spacing, 0.1 degree of latitude and of longitude, rad.
const NODE_SPACING_RAD: f64 = 0.1 * PI / 180.0;
/// The roughness fades to nothing over the chart's last kilometre, m.
const FADE_M: f64 = 1_000.0;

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

/// A roughness chart (docs/design/m7-roughness-chart.md): east and north metres in the
/// ellipsoid's tangent plane at a lattice node, an orthographic map of ECEF position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Chart {
    /// The node's geodetic latitude and longitude, rad.
    pub node: [f64; 2],
    origin: Vec3,
    east: Vec3,
    north: Vec3,
}

impl Chart {
    /// The chart at the lattice node nearest `lat` and `lon`, rad, each rounded to the lattice.
    /// Each place has one node: the 180th meridian is +180 degrees, a pole's node is at
    /// longitude 0, and no angle is a negative zero, so the node's bits are the same however
    /// the place was approached.
    pub fn nearest(lat: f64, lon: f64) -> Result<Self, SimError> {
        if !lat.is_finite() || !lon.is_finite() || lat.abs() > PI / 2.0 || lon.abs() > PI {
            return Err(SimError::InvalidInput("ground roughness chart position"));
        }
        // Adding zero turns a negative zero into zero and leaves every other value alone.
        let mut node = [lat, lon].map(|v| (v / NODE_SPACING_RAD).round() * NODE_SPACING_RAD + 0.0);
        if node[1] == -PI {
            node[1] = PI;
        }
        if node[0].abs() == PI / 2.0 {
            node[1] = 0.0;
        }
        let [north, east, _] = ned_basis(node[0], node[1]);
        Ok(Self { node, origin: to_ecef(node[0], node[1], 0.0), east, north })
    }

    /// ECEF position `p`'s chart point, m east and north of the origin.
    pub fn locate(&self, p: Vec3) -> [f64; 2] {
        let offset = sub(p, self.origin);
        [dot(offset, self.east), dot(offset, self.north)]
    }

    /// An ECEF vector's components along the chart's east and north: an ECEF gradient of a
    /// function of position as its chart gradient, exact since the chart is linear in position.
    pub fn project(&self, v: Vec3) -> [f64; 2] {
        [dot(v, self.east), dot(v, self.north)]
    }

    /// A chart gradient as the ECEF gradient of the same function of position: exact, since
    /// the chart is linear in position.
    pub fn gradient_ecef(&self, gradient: [f64; 2]) -> Vec3 {
        add(scale(self.east, gradient[0]), scale(self.north, gradient[1]))
    }

    /// The unit normal of a planar macro surface with unit normal `up`, raised along it by the
    /// field's `sample` taken at the point.
    pub fn roughened_normal(&self, up: Vec3, sample: Sample) -> Vec3 {
        let gradient = self.gradient_ecef(sample.gradient);
        unit(sub(up, sub(gradient, scale(up, dot(gradient, up)))))
    }

    /// `material`'s envelope at chart point `xy`, faded to nothing over the chart's last
    /// kilometre with the product rule; None at or beyond the chart's edge, where the ground
    /// is smooth and the field isn't sampled.
    pub fn faded(&self, xy: [f64; 2], material: Envelope) -> Result<Option<Envelope>, SimError> {
        let r = hypot(&xy);
        if !r.is_finite() {
            return Err(SimError::InvalidInput("ground roughness chart point"));
        }
        if r >= CHART_RADIUS_M {
            return Ok(None);
        }
        if r <= CHART_RADIUS_M - FADE_M {
            return Ok(Some(material));
        }
        let fade = blend(1.0, 0.0, r - (CHART_RADIUS_M - 0.5 * FADE_M), [xy[0] / r, xy[1] / r], FADE_M)?;
        Ok(Some(Envelope {
            rms_m: material.rms_m * fade.rms_m,
            gradient: std::array::from_fn(|j| {
                material.rms_m * fade.gradient[j] + fade.rms_m * material.gradient[j]
            }),
        }))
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

    // The chart binder's checks (docs/design/m7-roughness-chart.md).

    const DEG: f64 = PI / 180.0;

    /// The point on the ellipsoid about `distance` m from `chart`'s node along `bearing`, rad
    /// clockwise from north, and its east and north.
    fn away(chart: &Chart, distance: f64, bearing: f64) -> (Vec3, Vec3, Vec3) {
        let [north, east, down] = ned_basis(chart.node[0], chart.node[1]);
        let along = add(scale(north, cos(bearing)), scale(east, sin(bearing)));
        let guess = add(
            chart.origin,
            add(scale(along, distance), scale(down, distance * distance / (2.0 * 6.371e6))),
        );
        let at = vfs_core::geodesy::from_ecef(guess);
        let [north, east, _] = ned_basis(at.lat, at.lon);
        (to_ecef(at.lat, at.lon, 0.0), east, north)
    }

    fn nodes() -> Vec<(&'static str, Chart)> {
        [
            ("0 N", 0.0, -75.0),
            ("40 N", 40.0, -75.0),
            ("60 N", 60.0, -75.0),
            ("80 N", 80.0, -75.0),
            ("89.9 N", 89.9, -75.0),
            ("the pole", 90.0, -75.0),
            ("40 N on the 180th meridian", 40.0, 180.0),
        ]
        .into_iter()
        .map(|(name, lat, lon)| (name, Chart::nearest(lat * DEG, lon * DEG).unwrap()))
        .collect()
    }

    /// Checks 1 and 2: the chart's scale on the ellipsoid within 25 km, and its radius.
    #[test]
    fn the_chart_keeps_its_scale_within_the_reserved_margin() {
        for (name, chart) in nodes() {
            let (mut deviation, mut rotation, mut shortest) = (0.0f64, 0.0f64, f64::INFINITY);
            for distance in [1_000.0, 5_000.0, 10_000.0, 20_000.0, 25_000.0] {
                for b in 0..16 {
                    let (p, east, north) = away(&chart, distance, b as f64 * PI / 8.0);
                    // The map from the tangent plane at p (east, north) to the chart.
                    let j = [chart.locate(add(p, east)), chart.locate(add(p, north))];
                    let o = chart.locate(p);
                    let m = [[j[0][0] - o[0], j[1][0] - o[0]], [j[0][1] - o[1], j[1][1] - o[1]]];
                    let sum = m.iter().flatten().map(|v| v * v).sum::<f64>();
                    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
                    let root = (sum * sum - 4.0 * det * det).max(0.0).sqrt();
                    let singular = [((sum + root) / 2.0).sqrt(), ((sum - root) / 2.0).sqrt()];
                    deviation = singular.iter().fold(deviation, |d, s| d.max((s - 1.0).abs()));
                    rotation = rotation.max((m[1][0] - m[0][1]).atan2(m[0][0] + m[1][1]).abs());
                    let straight = hypot(&sub(p, chart.origin));
                    let charted = hypot(&o);
                    assert!(charted <= straight * (1.0 + 1e-12), "{name}: {charted} {straight}");
                    shortest = shortest.min(charted / straight);
                }
            }
            eprintln!(
                "{name}: scale within {deviation:.2e} of 1, axes turned up to {:.3} deg, chart distance at least {shortest:.8} of the straight line",
                rotation / DEG
            );
            assert!(deviation <= 0.005 && shortest >= 0.995, "{name}");
        }
    }

    /// Check 3: no seam at the 180th meridian.
    #[test]
    fn the_chart_has_no_seam_at_the_180th_meridian() {
        let chart = Chart::nearest(40.0 * DEG, PI).unwrap();
        let degrees = 1_000.0 / (6.371e6 * cos(40.0 * DEG)) / DEG;
        let [west, east] = [180.0 - degrees, -180.0 + degrees].map(|lon| to_ecef(40.0 * DEG, lon * DEG, 0.0));
        let (a, b) = (chart.locate(west), chart.locate(east));
        let charted = hypot(&[b[0] - a[0], b[1] - a[1]]);
        let straight = hypot(&sub(east, west));
        eprintln!(
            "across the 180th meridian: chart points {a:.3?} and {b:.3?}, {charted:.6} m apart, {straight:.6} m in space"
        );
        assert!((charted - straight).abs() <= 1e-6 && a[0] < 0.0 && b[0] > 0.0);
    }

    /// Check 4: the binder's normal of a roughened 2% plane 20 km from the node against central
    /// differences of 1 mm on it.
    #[test]
    fn the_binders_normal_matches_the_roughened_surface() {
        let field = Field::new(0x763766735f6d37, definition(0.0035)).unwrap();
        let mut worst = 0.0f64;
        for lat in [40.0, 80.0] {
            let chart = Chart::nearest(lat * DEG, -75.0 * DEG).unwrap();
            for b in 0..4 {
                let (p, east, north) = away(&chart, 20_000.0, b as f64 * PI / 2.0);
                let up = unit(vfs_core::math::cross(east, north));
                let n = unit(sub(up, scale(north, 0.02)));
                let t1 = east;
                let t2 = vfs_core::math::cross(n, t1);
                let surface = |u: f64, v: f64| {
                    let q = add(p, add(scale(t1, u), scale(t2, v)));
                    add(q, scale(n, field.sample(chart.locate(q), envelope(0.0035)).unwrap().height_m))
                };
                let h = 1e-3;
                let du = scale(sub(surface(h, 0.0), surface(-h, 0.0)), 0.5 / h);
                let dv = scale(sub(surface(0.0, h), surface(0.0, -h)), 0.5 / h);
                let numeric = unit(vfs_core::math::cross(du, dv));
                let binder =
                    chart.roughened_normal(n, field.sample(chart.locate(p), envelope(0.0035)).unwrap());
                let angle = hypot(&vfs_core::math::cross(numeric, binder)).atan2(dot(numeric, binder));
                worst = worst.max(angle);
            }
        }
        eprintln!(
            "roughened 2% plane 20 km out: the binder's normal within {worst:.2e} rad of the surface's"
        );
        assert!(worst <= 1e-5);
    }

    /// Check 5: the fade over the chart's last kilometre.
    #[test]
    fn the_chart_fades_to_smooth_at_its_edge() {
        let field = Field::new(0x763766735f6d37, definition(0.0035)).unwrap();
        let chart = Chart::nearest(40.0 * DEG, -75.0 * DEG).unwrap();
        let direction = [cos(0.7), sin(0.7)];
        let at = |r: f64| [direction[0] * r, direction[1] * r];
        let dirt = envelope(0.0035);
        for r in [0.0, 10_000.0, 23_999.0, 24_000.0] {
            let e = chart.faded(at(r), dirt).unwrap().unwrap();
            assert!(e.rms_m == 0.0035 && e.gradient == [0.0; 2], "{r}");
        }
        // Exactly 25 km out: `at(25_000.0)` rounds to 4e-12 m inside.
        assert!(chart.faded([15_000.0, 20_000.0], dirt).unwrap().is_none());
        assert!(chart.faded(at(24_999.999), dirt).unwrap().unwrap().rms_m <= 1e-12 * 0.0035);
        let (mut error, mut samples) = (0.0f64, 0);
        for step in 0..1_100 {
            let r = 23_900.0 + step as f64;
            let e = chart.faded(at(r), dirt).unwrap().unwrap();
            if (24_001.0..24_999.0).contains(&r) {
                let rms = |r| chart.faded(at(r), dirt).unwrap().unwrap().rms_m;
                let numeric = (rms(r + 1.0) - rms(r - 1.0)) / 2.0;
                let analytic = dot3(e.gradient, direction);
                error = error.max((numeric - analytic).abs() / 0.0035);
            }
            field.sample(at(r), e).unwrap();
            samples += 1;
        }
        eprintln!(
            "fade: gradient within {error:.2e} of the RMS per metre; {samples} dirt samples within the caps"
        );
        assert!(error <= 1e-6);
    }

    fn dot3(a: [f64; 2], b: [f64; 2]) -> f64 {
        a[0] * b[0] + a[1] * b[1]
    }

    /// Check 6: every point's node is within 7.9 km of it, and a node is its own node.
    #[test]
    fn every_point_is_near_its_node() {
        let (mut farthest, mut at) = (0.0f64, [0.0; 2]);
        for k in 0..1_000_000u64 {
            let fraction = |a: f64| (k as f64 * a).fract();
            let lat = (fraction(0.754_877_666_246_692_7) - 0.5) * PI;
            let lon = (fraction(0.569_840_290_998_053_2) - 0.5) * 2.0 * PI;
            let chart = Chart::nearest(lat, lon).unwrap();
            let distance = hypot(&sub(to_ecef(lat, lon, 0.0), chart.origin));
            if distance > farthest {
                (farthest, at) = (distance, [lat / DEG, lon / DEG]);
            }
            assert_eq!(Chart::nearest(chart.node[0], chart.node[1]).unwrap(), chart);
        }
        eprintln!("nodes: the farthest point is {farthest:.1} m from its node, at {at:.3?}");
        assert!(farthest <= 7_900.0);
    }

    /// A place has one node, its bits the same from whichever side it's approached, since the
    /// node is held in the ground memory and recorded (Antigravity's review of the binder).
    #[test]
    fn a_place_has_one_node() {
        let hair = 0.01 * DEG;
        // Either side of the 180th meridian.
        let [west, east] = [PI - hair, -PI + hair].map(|lon| Chart::nearest(40.0 * DEG, lon).unwrap());
        assert_eq!(west, east);
        assert_eq!(west.node[1].to_bits(), PI.to_bits());
        // Near either pole, from any longitude.
        for pole in [1.0, -1.0] {
            let charts =
                [-PI, -2.0, 0.0, 0.3, PI].map(|lon| Chart::nearest(pole * (PI / 2.0 - hair), lon).unwrap());
            for chart in charts {
                assert_eq!(chart, charts[0]);
                assert_eq!(chart.node.map(f64::to_bits), [pole * PI / 2.0, 0.0].map(f64::to_bits));
            }
        }
        // No negative zero on the equator or the prime meridian.
        let chart = Chart::nearest(-1e-9, -1e-9).unwrap();
        assert_eq!(chart.node.map(f64::to_bits), [0, 0]);
        assert_eq!(chart, Chart::nearest(1e-9, 1e-9).unwrap());
    }
}
