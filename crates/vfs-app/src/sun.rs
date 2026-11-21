//! Where the sun is, from the web build's `solar.ts`, and the moon.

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

/// The moon's centre in ECEF metres at `utc_ms`: the Astronomical Almanac's low-precision series
/// (good to about 0.3 degrees in direction from 1900 to 2100), its distance from the horizontal
/// parallax. Its direction from an observer then carries the parallax of being off the Earth's
/// centre, up to about a degree.
pub fn moon_ecef(utc_ms: f64) -> [f64; 3] {
    let t = days_from_j2000(utc_ms) / 36_525.0;
    let s = |a: f64, b: f64| ((a + b * t) * DEG).sin();
    let c = |a: f64, b: f64| ((a + b * t) * DEG).cos();
    let longitude = (218.32 + 481_267.881 * t + 6.29 * s(135.0, 477_198.87) - 1.27 * s(259.3, -413_335.36)
        + 0.66 * s(235.7, 890_534.22)
        + 0.21 * s(269.9, 954_397.74)
        - 0.19 * s(357.5, 35_999.05)
        - 0.11 * s(186.5, 966_404.03))
        * DEG;
    let latitude = (5.13 * s(93.3, 483_202.02) + 0.28 * s(228.2, 960_400.89)
        - 0.28 * s(318.3, 6_003.15)
        - 0.17 * s(217.6, -407_332.21))
        * DEG;
    let parallax = (0.9508
        + 0.0518 * c(135.0, 477_198.87)
        + 0.0095 * c(259.3, -413_335.36)
        + 0.0078 * c(235.7, 890_534.22)
        + 0.0028 * c(269.9, 954_397.74))
        * DEG;
    let distance = 6_378_140.0 / parallax.sin();
    // Ecliptic to equatorial, then the Earth's turn.
    let obliquity = (23.439 - 3.6e-7 * days_from_j2000(utc_ms)) * DEG;
    let (x, y, z) = (
        latitude.cos() * longitude.cos(),
        obliquity.cos() * latitude.cos() * longitude.sin() - obliquity.sin() * latitude.sin(),
        obliquity.sin() * latitude.cos() * longitude.sin() + obliquity.cos() * latitude.sin(),
    );
    let hour = y.atan2(x) - sidereal_angle(utc_ms);
    let across = x.hypot(y);
    [across * hour.cos() * distance, across * hour.sin() * distance, z * distance]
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

    fn degrees_between(a: [f64; 3], b: [f64; 3]) -> f64 {
        let dot: f64 = a.iter().zip(&b).map(|(a, b)| a * b).sum();
        let norm = |v: [f64; 3]| v.iter().map(|c| c * c).sum::<f64>().sqrt();
        (dot / (norm(a) * norm(b))).clamp(-1.0, 1.0).acos() / DEG
    }

    /// The total solar eclipse of 8 April 2024: at greatest eclipse (18:17:16 UTC) the moon's
    /// centre lies within a degree of the sun's from the Earth's centre, and some 384 000 km out;
    /// from Dallas, under the path of totality at 18:42, within half a degree.
    #[test]
    fn the_moon_covers_the_sun_in_the_april_2024_eclipse() {
        let moon = moon_ecef(1_712_600_236_000.0);
        let sun = direction_ecef(1_712_600_236_000.0);
        assert!(degrees_between(moon, sun) < 1.0, "{} degrees apart", degrees_between(moon, sun));
        let distance = moon.iter().map(|c| c * c).sum::<f64>().sqrt();
        assert!((356_000e3..407_000e3).contains(&distance), "{distance}");
        let at = 1_712_601_720_000.0;
        let dallas = vfs_core::geodesy::to_ecef(32.78 * DEG, -96.80 * DEG, 150.0);
        let seen = std::array::from_fn(|i| moon_ecef(at)[i] - dallas[i]);
        let apart = degrees_between(seen, direction_ecef(at));
        eprintln!("geocentric {:.2}, from Dallas {apart:.2} degrees", degrees_between(moon, sun));
        assert!(apart < 0.5, "from Dallas the moon is {apart} degrees off the sun");
    }

    /// The total lunar eclipse of 14 March 2025: at greatest eclipse (06:58:43 UTC) the moon
    /// stands within a degree of the point opposite the sun.
    #[test]
    fn the_moon_is_opposite_the_sun_in_the_march_2025_eclipse() {
        let at = 1_741_935_523_000.0;
        let opposite = direction_ecef(at).map(|c| -c);
        let apart = degrees_between(moon_ecef(at), opposite);
        eprintln!("{apart:.2} degrees from opposite the sun");
        assert!(apart < 1.0, "{apart} degrees from opposite the sun");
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
