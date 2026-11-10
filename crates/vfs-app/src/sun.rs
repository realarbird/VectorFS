//! Where the sun is, from the web build's `solar.ts`.

use vfs_core::math::DEG;

/// Days from the J2000 epoch (2000-01-01 12:00 TT, taken as UTC) to `utc_ms` milliseconds since
/// 1970.
fn days_from_j2000(utc_ms: f64) -> f64 {
    utc_ms / 86_400_000.0 + 2_440_587.5 - 2_451_545.0
}

/// How far the Earth has turned from the stars at `utc_ms`: Greenwich mean sidereal time as an
/// angle, radians, unwrapped. A star at right ascension `a` stands over longitude `a` minus it.
pub fn sidereal_angle(utc_ms: f64) -> f64 {
    (18.697_374_558 + 24.065_709_824_419_08 * days_from_j2000(utc_ms)) * 15.0 * DEG
}

/// Unit vector toward the sun in ECEF axes at `utc_ms` milliseconds since 1970. A low-precision
/// ephemeris (Astronomical Almanac), good to about 0.01° from 1950 to 2050.
pub fn direction_ecef(utc_ms: f64) -> [f64; 3] {
    let d = days_from_j2000(utc_ms);
    let g = (357.529 + 0.985_600_28 * d) * DEG;
    let q = 280.459 + 0.985_647_36 * d;
    let lambda = (q + 1.915 * g.sin() + 0.02 * (2.0 * g).sin()) * DEG;
    let obliquity = (23.439 - 3.6e-7 * d) * DEG;
    let right_ascension = (obliquity.cos() * lambda.sin()).atan2(lambda.cos());
    let declination = (obliquity.sin() * lambda.sin()).asin();
    let hour = right_ascension - sidereal_angle(utc_ms);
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

    /// At 2000-01-01 12:00 UT, Greenwich mean sidereal time was 18.697374558 hours: the vernal
    /// equinox (right ascension 0) stood over longitude -280.46 degrees, that is 79.54 east.
    #[test]
    fn sidereal_time_at_the_j2000_epoch() {
        let epoch = 946_728_000_000.0;
        let degrees = (sidereal_angle(epoch) / DEG).rem_euclid(360.0);
        assert!((degrees - 280.460_618_37).abs() < 1e-6, "{degrees}");
        // One sidereal day later it is back where it was.
        let sidereal_day_ms = 86_164_090.5;
        let turned =
            ((sidereal_angle(epoch + sidereal_day_ms) - sidereal_angle(epoch)) / DEG).rem_euclid(360.0);
        assert!(turned < 1e-3 || turned > 360.0 - 1e-3, "{turned}");
    }
}
