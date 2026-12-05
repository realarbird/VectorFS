//! The seasons on the ground's calendar: how far into its winter the open ground is on a day, at a
//! latitude and a height. Mirrors `ground_dormancy` in shaders/terrain.wgsl, which turns the
//! satellite photographs' greens towards straw and grey-brown by it (docs/design/seasons.md).
//!
//! The calendar is the trees' (vfs-scenery's phenology): Hopkins' bioclimatic law, the growing
//! season later in spring and earlier in autumn poleward and uphill, six months apart south of the
//! equator, and fading out towards the tropics.

/// When the open ground's greens turn at [`REF_LAT_DEG`] north at sea level, 0-based days of the
/// year: greening from the first to the second (27 March to 6 May), browning from the third to the
/// fourth (13 October to 27 November). Estimates.
pub const GROUND_PHENOLOGY: [f32; 4] = [85.0, 125.0, 285.0, 330.0];
/// The latitude [`GROUND_PHENOLOGY`] holds at, degrees.
pub const REF_LAT_DEG: f32 = 42.0;
/// How far from [`REF_LAT_DEG`] the latitude shifts the calendar, degrees.
pub const LAT_CLAMP_DEG: f32 = 12.0;
/// Between these latitudes, degrees, the seasons' swing fades out towards the equator.
pub const TROPIC_DEG: [f32; 2] = [20.0, 32.0];
/// Spring comes this many days later per degree poleward and per 100 m uphill.
pub const SPRING_DAYS_PER_DEG: f32 = 4.0;
pub const SPRING_DAYS_PER_100M: f32 = 2.0;
/// Autumn comes this many days earlier per degree poleward and per 100 m uphill.
pub const AUTUMN_DAYS_PER_DEG: f32 = 4.0;
pub const AUTUMN_DAYS_PER_100M: f32 = 1.0;

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far into its winter the open ground is on `day` of the year (0-based, 1 January = 0) at
/// `lat_deg` and `height_m` above the sea: 0 through the growing season, 1 when dormant.
pub fn ground_dormancy(day: f32, lat_deg: f32, height_m: f32) -> f32 {
    let abs_lat = lat_deg.abs();
    let swing = smoothstep(TROPIC_DEG[0], TROPIC_DEG[1], abs_lat);
    if swing <= 0.0 {
        return 0.0;
    }
    let mut doy = if lat_deg < 0.0 { day + 182.5 } else { day };
    doy -= 365.0 * (doy / 365.0).floor();
    let d_lat = (abs_lat - REF_LAT_DEG).clamp(-LAT_CLAMP_DEG, LAT_CLAMP_DEG);
    let hm = height_m.max(0.0) / 100.0;
    let mut green_by = GROUND_PHENOLOGY[1] + SPRING_DAYS_PER_DEG * d_lat + SPRING_DAYS_PER_100M * hm;
    let mut brown_from = GROUND_PHENOLOGY[2] - AUTUMN_DAYS_PER_DEG * d_lat - AUTUMN_DAYS_PER_100M * hm;
    // Where the summer closes up entirely, high and far north: ten days of it.
    if green_by > brown_from - 10.0 {
        let mid = 0.5 * (green_by + brown_from);
        green_by = mid - 5.0;
        brown_from = mid + 5.0;
    }
    let green_from = green_by - (GROUND_PHENOLOGY[1] - GROUND_PHENOLOGY[0]);
    let brown_by = brown_from + (GROUND_PHENOLOGY[3] - GROUND_PHENOLOGY[2]);
    if doy < green_from {
        doy += 365.0;
    }
    let green = smoothstep(green_from, green_by, doy) * (1.0 - smoothstep(brown_from, brown_by, doy));
    (1.0 - green) * swing
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0-based day of the year of a date in a year that isn't a leap year.
    fn day(month: usize, date: u16) -> f32 {
        const STARTS: [f32; 12] =
            [0.0, 31.0, 59.0, 90.0, 120.0, 151.0, 181.0, 212.0, 243.0, 273.0, 304.0, 334.0];
        STARTS[month - 1] + f32::from(date) - 1.0
    }

    /// At Boston (42.4 N, sea level) the grass is green from May to mid-October and dormant from
    /// December to March, turning in between.
    #[test]
    fn the_ground_at_boston_is_green_in_summer_and_dormant_in_winter() {
        let boston = |d| ground_dormancy(d, 42.36, 6.0);
        for d in [day(5, 15), day(7, 15), day(9, 1), day(10, 10)] {
            assert_eq!(boston(d), 0.0, "day {d}");
        }
        for d in [day(1, 1), day(1, 15), day(2, 28), day(3, 25), day(12, 1), day(12, 31)] {
            assert_eq!(boston(d), 1.0, "day {d}");
        }
        let (april, november) = (boston(day(4, 15)), boston(day(11, 5)));
        assert!(april > 0.1 && april < 0.9, "mid-April {april}");
        assert!(november > 0.1 && november < 0.9, "early November {november}");
        // Browning goes one way through the autumn, greening the other through the spring.
        let autumn: Vec<f32> = (280..335).map(|d| boston(d as f32)).collect();
        assert!(autumn.windows(2).all(|w| w[1] >= w[0]), "{autumn:?}");
        let spring: Vec<f32> = (80..135).map(|d| boston(d as f32)).collect();
        assert!(spring.windows(2).all(|w| w[1] <= w[0]), "{spring:?}");
    }

    /// Uphill and poleward the ground greens later and browns earlier: Jackson Hole's valley
    /// (43.6 N, 1 900 m) is still turning on 1 June and dormant by early November, while Boston's
    /// is green and turning.
    #[test]
    fn the_ground_greens_later_and_browns_earlier_uphill_and_poleward() {
        let jackson = |d| ground_dormancy(d, 43.6, 1900.0);
        let boston = |d| ground_dormancy(d, 42.36, 6.0);
        assert_eq!(boston(day(6, 1)), 0.0);
        assert!(jackson(day(6, 1)) > 0.05, "Jackson on 1 June {}", jackson(day(6, 1)));
        assert_eq!(jackson(day(7, 15)), 0.0, "Jackson in July");
        assert!(jackson(day(10, 15)) > boston(day(10, 15)) + 0.3);
        assert_eq!(jackson(day(11, 10)), 1.0);
        for d in (0..365).map(|d| d as f32) {
            assert!(ground_dormancy(d, 50.0, 0.0) >= boston(d) - 1e-6, "50 N on {d}");
            assert!(ground_dormancy(d, 42.36, 800.0) >= boston(d) - 1e-6, "800 m on {d}");
        }
    }

    /// The southern hemisphere's seasons are six months on; the tropics stay green; and at the
    /// tree line far north the summer is short but still there.
    #[test]
    fn the_south_is_six_months_on_and_the_tropics_stay_green() {
        for d in (0..365).map(|d| d as f32) {
            let north = ground_dormancy(d, 42.0, 0.0);
            let south = ground_dormancy((d + 182.5) % 365.0, -42.0, 0.0);
            assert!((north - south).abs() < 1e-4, "day {d}: {north} north, {south} south");
            assert_eq!(ground_dormancy(d, 15.0, 0.0), 0.0, "15 N on {d}");
            assert_eq!(ground_dormancy(d, -20.0, 3000.0), 0.0, "20 S on {d}");
            let edge = ground_dormancy(d, 26.0, 0.0);
            assert!(edge <= 0.5 + 1e-6, "26 N, half the swing, on {d}: {edge}");
        }
        let summer = |lat, height| (0..365).filter(|&d| ground_dormancy(d as f32, lat, height) < 0.5).count();
        let (arctic, boston) = (summer(70.0, 1500.0), summer(42.36, 6.0));
        assert!(
            arctic > 20 && arctic < boston / 2,
            "{arctic} days of summer at 70 N, 1 500 m, {boston} at Boston"
        );
    }

    /// The year wraps: the last day of December and the first of January agree, and a day past the
    /// year is the same day.
    #[test]
    fn the_year_wraps() {
        for (lat, height) in [(42.0, 0.0), (-35.0, 200.0), (60.0, 1000.0)] {
            let (end, start) = (ground_dormancy(364.9, lat, height), ground_dormancy(0.0, lat, height));
            assert!((end - start).abs() < 0.01, "{lat}: {end} on 31 December, {start} on 1 January");
            assert_eq!(ground_dormancy(400.0, lat, height), ground_dormancy(35.0, lat, height));
        }
    }
}
