//! What the cockpit's panel hears and points by, joined from the world for `vfs-avionics`
//! (docs/design/m8-radio-navigation.md). The simulation, its autopilot and its recordings fly by
//! true north; only what a pilot reads by a compass is magnetic.

use vfs_avionics::Signals;
use vfs_core::geodesy::Geodetic;
use vfs_core::math::{DEG, wrap360};
use vfs_core::types::SensorFrame;
use vfs_world::magnetic::{Field, MagneticModel};

/// The years the bundled model is good for. Any other date is given the nearest of them.
const MODEL_YEARS: [f64; 2] = [2025.0, 2030.0];

/// The Earth's magnetic field at `place`, on the date `utc_ms`, milliseconds since 1970.
pub fn field(place: Geodetic, utc_ms: f64) -> Field {
    let year = 1970.0 + utc_ms / (365.2425 * 86_400_000.0);
    let [first, last] = MODEL_YEARS;
    let year = if year.is_finite() { year.clamp(first, last) } else { first };
    MagneticModel::bundled().field(place.lat, place.lon, place.altitude, year)
}

/// The aircraft's heading by a compass without error, degrees from 0 to 360.
pub fn magnetic_heading_deg(sensors: &SensorFrame) -> f64 {
    wrap360(sensors.heading - field(sensors.location, sensors.utc).declination() / DEG)
}

/// What the panel has to go by where the aircraft is.
pub fn signals(sensors: &SensorFrame) -> Signals {
    let field = field(sensors.location, sensors.utc);
    Signals { variation_deg: field.declination() / DEG, field_nt: field.horizontal() }
}

#[cfg(test)]
mod tests {
    use vfs_avionics::{AvionicsState, InstrumentReadings, NavRunway};
    use vfs_core::geodesy::distance_bearing;
    use vfs_core::math::wrap_pi;
    use vfs_core::types::TerrainQuality;
    use vfs_world::catalogue::catalogue;
    use vfs_world::magnetic::MagneticModel;

    use super::*;

    /// 25 December 2026, 12:00Z.
    const CHRISTMAS_MS: f64 = 1_798_200_000_000.0;

    /// Runways whose localizers point straight along them, taken evenly across the FAA's magnetic
    /// variations: the course and the variation it publishes, east positive.
    const COURSES: [(&str, &str, f64, f64); 20] = [
        ("KBHB", "22", 224.0, -19.0),
        ("KSLK", "23", 228.9, -14.0),
        ("KOLE", "22", 223.0, -11.0),
        ("KOFP", "16", 158.7, -9.0),
        ("KCHS", "15", 154.41, -7.0),
        ("KHST", "06", 55.32, -6.0),
        ("KGMU", "01", 6.2, -5.0),
        ("KEZM", "02", 19.39, -4.0),
        ("KMIE", "32", 319.11, -3.0),
        ("KNMM", "19L", 190.02, -2.0),
        ("KUOX", "09", 91.83, -1.0),
        ("KMLI", "09", 90.18, 1.0),
        ("KBVO", "17", 175.87, 3.0),
        ("KIAB", "01L", 8.48, 4.0),
        ("KSWO", "17", 174.49, 5.0),
        ("KFTG", "17", 171.99, 8.0),
        ("PABE", "19R", 192.47, 11.0),
        ("KSMF", "17L", 167.76, 13.0),
        ("KOLM", "17", 176.31, 15.0),
        ("PAKT", "11", 114.59, 21.0),
    ];

    /// An aircraft flying level at `location`, towards `heading` degrees true.
    fn level(location: Geodetic, heading: f64) -> SensorFrame {
        SensorFrame {
            time: 0.0,
            utc: CHRISTMAS_MS,
            location,
            msl: 0.0,
            agl: 0.0,
            ias: 0.0,
            tas: 0.0,
            mach: 0.0,
            ground_speed: 0.0,
            altitude_indicated: 0.0,
            pressure_altitude: 0.0,
            vertical_speed: 0.0,
            roll: 0.0,
            pitch: 0.0,
            heading,
            track: heading,
            roll_rate: 0.0,
            pitch_rate: 0.0,
            yaw_rate: 0.0,
            alpha: 0.0,
            beta: 0.0,
            slip: 0.0,
            load_factor: 0.0,
            rpm: 0.0,
            fuel: 0.0,
            fuel_flow: 0.0,
            throttle: 0.0,
            flaps: 0.0,
            trim: 0.0,
            stall: 0.0,
            weight_on_wheels: false,
            gear_loads: [0.0; 3],
            valid: true,
            crashed: false,
            terrain_quality: TerrainQuality::Dem,
        }
    }

    fn turn(a: f64, b: f64) -> f64 {
        (wrap_pi((a - b) * DEG) / DEG).abs()
    }

    /// Gate 8 of docs/design/m8-radio-navigation.md.
    #[test]
    fn gate_8_the_compass_gyro_and_gps_read_the_faas_magnetic_courses() {
        let mut worst: f64 = 0.0;
        for (code, end, course, variation) in COURSES {
            let airport = catalogue().by_exact_code(code).and_then(|e| e.airport()).unwrap();
            let runway = airport.runways.iter().find(|r| r.id == end).unwrap();
            let threshold = Geodetic { lat: runway.lat, lon: runway.lon, altitude: runway.elevation };
            let far = Geodetic { lat: runway.end_lat, lon: runway.end_lon, altitude: runway.end_elevation };
            // As far before the threshold as the runway is long, on its line and flying along it.
            let before = Geodetic {
                lat: 2.0 * threshold.lat - far.lat,
                lon: 2.0 * threshold.lon - far.lon,
                altitude: threshold.altitude + 200.0,
            };
            let sensors = level(before, distance_bearing(threshold, far)[1] / DEG);

            let mut readings = InstrumentReadings::default();
            readings.signals = signals(&sensors);
            let target = NavRunway {
                id: runway.id.clone(),
                lat: runway.lat,
                lon: runway.lon,
                end_lat: runway.end_lat,
                end_lon: runway.end_lon,
                heading_deg: sensors.heading,
                elevation_m: runway.elevation,
            };
            readings.update_from_sensors(&sensors, &mut AvionicsState::default(), &target, 0.0, None, None);

            let today = field(sensors.location, sensors.utc).declination() / DEG;
            let allowed = 1.0 + (today - variation).abs();
            for (what, reads) in [
                ("compass", readings.wet_compass_deg),
                ("gyro", readings.dg_heading_deg),
                ("GPS", readings.active_bearing_deg),
                ("pause menu", magnetic_heading_deg(&sensors)),
            ] {
                let off = turn(reads, course);
                assert!(
                    off <= allowed,
                    "{code} {end}: the {what} reads {reads:.1}°, the FAA's course is {course}°, {variation} against {today:.1}"
                );
                // With the variation the FAA used in place of today's, what's left is small.
                worst = worst.max(turn(reads + today - variation, course));
            }
        }
        println!("worst, each by the FAA's own variation: {worst:.2}°");
        assert!(worst <= 1.0, "{worst}");
    }

    /// A date the model isn't good for is given the nearest that it is.
    #[test]
    fn the_magnetic_field_holds_at_its_model_s_ends() {
        let here = Geodetic { lat: 60.0 * DEG, lon: -150.0 * DEG, altitude: 0.0 };
        let at = |year: f64| MagneticModel::bundled().field(here.lat, here.lon, here.altitude, year);
        assert_eq!(field(here, 0.0), at(2025.0));
        assert_eq!(field(here, 4e12), at(2030.0));
        assert_eq!(field(here, f64::NAN), at(2025.0));
        let day = 365.2425 * 86_400_000.0;
        assert_eq!(field(here, (2027.5 - 1970.0) * day), at(2027.5));
    }
}
