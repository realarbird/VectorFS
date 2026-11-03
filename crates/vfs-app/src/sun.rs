//! Where the sun is, from the web build's `solar.ts`.

use vfs_core::math::DEG;

/// Unit vector toward the sun in ECEF axes at `utc_ms` milliseconds since 1970. A low-precision
/// ephemeris (Astronomical Almanac), good to about 0.01° from 1950 to 2050.
pub fn direction_ecef(utc_ms: f64) -> [f64; 3] {
    let d = utc_ms / 86_400_000.0 + 2_440_587.5 - 2_451_545.0;
    let g = (357.529 + 0.985_600_28 * d) * DEG;
    let q = 280.459 + 0.985_647_36 * d;
    let lambda = (q + 1.915 * g.sin() + 0.02 * (2.0 * g).sin()) * DEG;
    let obliquity = (23.439 - 3.6e-7 * d) * DEG;
    let right_ascension = (obliquity.cos() * lambda.sin()).atan2(lambda.cos());
    let declination = (obliquity.sin() * lambda.sin()).asin();
    let hour = right_ascension - (18.697_374_558 + 24.065_709_824_419_08 * d) * 15.0 * DEG;
    let c = declination.cos();
    [c * hour.cos(), c * hour.sin(), declination.sin()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn june_solstice_noon_at_greenwich_is_overhead_the_tropic() {
        // 2026-06-21 12:00 UTC.
        let [x, y, z] = direction_ecef(1_782_043_200_000.0);
        let latitude = z.asin() / DEG;
        let longitude = y.atan2(x) / DEG;
        assert!((latitude - 23.44).abs() < 0.05, "subsolar latitude {latitude}");
        assert!(longitude.abs() < 1.0, "subsolar longitude {longitude}");
    }
}
