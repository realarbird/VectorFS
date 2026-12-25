//! The Earth's main magnetic field from NOAA's World Magnetic Model, WMM2025: degree and order 12,
//! good from 2025.0 to 2030.0. Runway numbers and compasses are magnetic; everything else here is
//! true. The coefficients are NOAA's file as published, checked against its 100 test values.

use std::sync::OnceLock;

use vfs_core::fdlibm::{asin, oracle as math};
use vfs_core::math::DEG;

const DEGREE: usize = 12;
/// The model's own ellipsoid and reference sphere, kilometres.
const A: f64 = 6_378.137;
const B: f64 = 6_356.752_314_2;
const SPHERE: f64 = 6_371.2;

/// The field at a point, nanotesla: true north, east and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub north: f64,
    pub east: f64,
    pub down: f64,
}

impl Field {
    /// Magnetic north's bearing from true north, radians, east positive: true = magnetic +
    /// declination.
    pub fn declination(self) -> f64 {
        math::atan2(self.east, self.north)
    }

    /// The strength along the ground, nanotesla. Compasses are unreliable below about 6,000 and
    /// useless below 2,000, round the magnetic poles.
    pub fn horizontal(self) -> f64 {
        (self.north * self.north + self.east * self.east).sqrt()
    }
}

#[derive(Debug)]
pub struct MagneticModel {
    epoch: f64,
    /// `[g, h, g per year, h per year]` by degree and order.
    coefficients: [[[f64; 4]; DEGREE + 1]; DEGREE + 1],
}

impl MagneticModel {
    /// The bundled WMM2025.
    pub fn bundled() -> &'static Self {
        static MODEL: OnceLock<MagneticModel> = OnceLock::new();
        MODEL.get_or_init(|| {
            Self::parse(include_str!("../data/magnetic/WMM2025.COF")).expect("the bundled model reads")
        })
    }

    /// A model in NOAA's `.COF` layout; `None` where a term is missing or doesn't read.
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let epoch = lines.next()?.split_whitespace().next()?.parse().ok()?;
        let mut coefficients = [[[0.0; 4]; DEGREE + 1]; DEGREE + 1];
        let mut terms = 0;
        for line in lines {
            let words: Vec<&str> = line.split_whitespace().collect();
            let [n, m, values @ ..] = words.as_slice() else { continue };
            let [g, h, g_dot, h_dot] = values else { continue };
            let (n, m): (usize, usize) = (n.parse().ok()?, m.parse().ok()?);
            let term = coefficients.get_mut(n)?.get_mut(m)?;
            *term = [g.parse().ok()?, h.parse().ok()?, g_dot.parse().ok()?, h_dot.parse().ok()?];
            terms += 1;
        }
        (terms == DEGREE * (DEGREE + 3) / 2).then_some(Self { epoch, coefficients })
    }

    /// The field at `lat`, `lon` (radians) and `altitude` metres over the ellipsoid, at `year`, a
    /// decimal year.
    pub fn field(&self, lat: f64, lon: f64, altitude: f64, year: f64) -> Field {
        let years = year - self.epoch;
        let height = altitude / 1000.0;
        // The point in geocentric latitude and radius.
        let (sin_lat, cos_lat) = (math::sin(lat), math::cos(lat));
        let curve = A * A / ((A * cos_lat).powi(2) + (B * sin_lat).powi(2)).sqrt();
        let across = (curve + height) * cos_lat;
        let along = (curve * (B * B) / (A * A) + height) * sin_lat;
        let radius = (across * across + along * along).sqrt();
        let s = along / radius;
        // At a pole "north" has no direction; the nearest thing to one is taken.
        let c = (across / radius).max(1e-10);

        // Schmidt semi-normalized functions of the sine of the latitude, and their derivatives.
        let mut p = [[0.0_f64; DEGREE + 1]; DEGREE + 1];
        let mut d = [[0.0_f64; DEGREE + 1]; DEGREE + 1];
        p[0][0] = 1.0;
        for n in 1..=DEGREE {
            for m in 0..=n {
                let (nf, mf) = (n as f64, m as f64);
                if n == m {
                    let k = if n == 1 { 1.0 } else { ((2.0 * nf - 1.0) / (2.0 * nf)).sqrt() };
                    p[n][m] = k * c * p[n - 1][m - 1];
                    d[n][m] = k * (c * d[n - 1][m - 1] + s * p[n - 1][m - 1]);
                } else {
                    let k = (nf * nf - mf * mf).sqrt();
                    let j = ((nf - 1.0) * (nf - 1.0) - mf * mf).max(0.0).sqrt();
                    let (p2, d2) = if n >= m + 2 { (p[n - 2][m], d[n - 2][m]) } else { (0.0, 0.0) };
                    p[n][m] = ((2.0 * nf - 1.0) * s * p[n - 1][m] - j * p2) / k;
                    d[n][m] = ((2.0 * nf - 1.0) * (s * d[n - 1][m] - c * p[n - 1][m]) - j * d2) / k;
                }
            }
        }

        let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
        let mut falloff = (SPHERE / radius).powi(2);
        for n in 1..=DEGREE {
            falloff *= SPHERE / radius;
            for m in 0..=n {
                let [g, h, g_dot, h_dot] = self.coefficients[n][m];
                let (g, h) = (g + years * g_dot, h + years * h_dot);
                let turn = m as f64 * lon;
                let (sin, cos) = (math::sin(turn), math::cos(turn));
                let level = g * cos + h * sin;
                x += falloff * level * d[n][m];
                y += falloff * m as f64 * (g * sin - h * cos) * p[n][m] / c;
                z -= falloff * (n as f64 + 1.0) * level * p[n][m];
            }
        }
        // From geocentric north and down to the ellipsoid's.
        let tilt = asin(s) - lat;
        let (sin, cos) = (math::sin(tilt), math::cos(tilt));
        Field { north: x * cos - z * sin, east: y, down: x * sin + z * cos }
    }

    /// Magnetic variation at a point, degrees, east positive.
    pub fn variation_degrees(&self, lat: f64, lon: f64, altitude: f64, year: f64) -> f64 {
        self.field(lat, lon, altitude, year).declination() / DEG
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NOAA's published test values: every one of the 100, as closely as they're printed.
    #[test]
    fn the_model_gives_noaas_test_values() {
        let model = MagneticModel::bundled();
        let mut checked = 0;
        for line in include_str!("../data/magnetic/WMM2025_TestValues.txt").lines() {
            let v: Vec<f64> = match line.split_whitespace().map(str::parse).collect() {
                Ok(v) => v,
                Err(_) => continue,
            };
            if v.len() < 11 {
                continue;
            }
            // Year, height (km), latitude, longitude, D, I, H, X, Y, Z, F.
            let got = model.field(v[2] * DEG, v[3] * DEG, v[1] * 1000.0, v[0]);
            let turn = (got.declination() / DEG - v[4] + 180.0).rem_euclid(360.0) - 180.0;
            assert!(turn.abs() <= 0.005 + 1e-6, "declination {turn} off at {line}");
            for (what, got, said) in
                [("north", got.north, v[7]), ("east", got.east, v[8]), ("down", got.down, v[9])]
            {
                assert!((got - said).abs() <= 0.06, "{what} {got}, not {said}, at {line}");
            }
            assert!((got.horizontal() - v[6]).abs() <= 0.06, "horizontal at {line}");
            checked += 1;
        }
        assert_eq!(checked, 100);
    }

    #[test]
    fn a_model_with_a_term_missing_doesnt_read() {
        let text = include_str!("../data/magnetic/WMM2025.COF");
        assert!(MagneticModel::parse(text).is_some());
        let short: Vec<&str> =
            text.lines().enumerate().filter(|(i, _)| *i != 5).map(|(_, line)| line).collect();
        assert!(MagneticModel::parse(&short.join("\n")).is_none());
    }

    #[test]
    fn the_poles_give_a_finite_field() {
        let model = MagneticModel::bundled();
        for lat in [90.0, -90.0, 89.999_999] {
            let field = model.field(lat * DEG, 0.5, 0.0, 2027.0);
            assert!(field.north.is_finite() && field.east.is_finite() && field.down.is_finite());
        }
    }
}
