//! Following a line over the ground (docs/design/m8-autopilot-nav-approach.md): a localizer's
//! course, a VOR's radial or the way to a place, some with a slope down to a runway. The app works
//! out the line; nothing here knows of stations. It steers by the ground track, so a crosswind
//! needs no term of its own.
use crate::autopilot::Law;
use crate::types::{AircraftDefinition, Guide, SensorFrame, Slope};
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::*;

/// It closes on the line as if to reach it in this long, seconds.
const CLOSES_S: f64 = 20.0;
/// The most it turns off the line's course to do it, radians.
const STEEPEST_JOIN: f64 = 45.0 * DEG;
/// Bank for each degree the ground track is off, and the most: the heading hold's.
const BANK_PER_DEGREE: f64 = 1.4;
const MOST_BANK: f64 = 25.0 * DEG;
/// An eighth of the height it's off the slope is made up each second.
const HEIGHT_CLOSES_S: f64 = 8.0;
/// It never asks for more of a descent than this on a slope, m/s: 1,500 ft a minute. Up, the vertical
/// speed hold's limit.
const STEEPEST_DESCENT: f64 = 1_500.0 * FOOT / 60.0;
const STEEPEST_CLIMB: f64 = 5.0;
/// The height over the slope's foot where the autopilot lets go, metres: 200 ft.
pub const LETS_GO_M: f64 = 200.0 * FOOT;
/// The Earth's mean radius, for how far a slope that's straight rises off its curve.
const EARTH_M: f64 = 6_371_000.0;

/// Where the aircraft is by a guide's line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beside {
    /// Metres along the line from its point, and to the right of it.
    pub along: f64,
    pub right: f64,
    /// The line's true course here, radians: a great circle's changes along it.
    pub course: f64,
}

/// Where `s` is by `guide`'s line. It's the great circle through the point along its course, as the
/// upright plane there cuts the Earth.
pub fn beside(guide: &Guide, s: &SensorFrame) -> Beside {
    let point = to_ecef(guide.latitude, guide.longitude, 0.0);
    let [north, east, down] = ned_basis(guide.latitude, guide.longitude);
    let (sin, cos) = (fdlibm::sin(guide.course * DEG), fdlibm::cos(guide.course * DEG));
    let ahead = add(scale(north, cos), scale(east, sin));
    let right = sub(scale(east, cos), scale(north, sin));
    let place = s.location;
    let away = sub(to_ecef(place.lat, place.lon, 0.0), point);
    let [north, east, here_down] = ned_basis(place.lat, place.lon);
    // Level, and in the line's plane.
    let on = cross(right, here_down);
    // Along the ground, and not only as far as the point's own level goes.
    let (level, below) = (dot(away, ahead), dot(away, down));
    let along = fdlibm::sqrt(level * level + below * below);
    Beside {
        along: if level < 0.0 { -along } else { along },
        right: dot(away, right),
        course: fdlibm::atan2(dot(on, east), dot(on, north)),
    }
}

/// Why a flight of `aircraft` on `law` isn't offered a guide, if it isn't. The simulation itself takes one
/// on any aircraft, as the gates fly it.
pub fn not_offered(aircraft: &AircraftDefinition, law: Law) -> Option<&'static str> {
    let newer = aircraft.flight_model.as_ref().is_some_and(|m| m.strips.is_some() || m.wind.is_some());
    if law != Law::FollowedAngle {
        Some("this flight keeps the older altitude hold")
    } else if newer {
        // The strips and the newer wind fail gate 5 in gusts, where the trainer passes.
        Some("not on this flight model yet")
    } else {
        None
    }
}

/// What following a guide asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Followed {
    /// Radians, right positive.
    pub bank: f64,
    /// The vertical speed that flies its slope, m/s, if it has one.
    pub climb: Option<f64>,
}

/// What `s` needs to follow `guide`.
pub fn follow(guide: &Guide, s: &SensorFrame) -> Followed {
    let at = beside(guide, s);
    let join = fdlibm::atan2(at.right, CLOSES_S * max(s.ground_speed, 1.0));
    let track = at.course - clamp(join, -STEEPEST_JOIN, STEEPEST_JOIN);
    Followed {
        bank: clamp(wrap_pi(track - s.track * DEG) * BANK_PER_DEGREE, -MOST_BANK, MOST_BANK),
        climb: guide.slope.map(|slope| {
            let along = -s.ground_speed * fdlibm::tan(slope.angle * DEG);
            let over = s.msl - height(&slope, slope.along - at.along);
            clamp(along - over / HEIGHT_CLOSES_S, -STEEPEST_DESCENT, STEEPEST_CLIMB)
        }),
    }
}

/// How far over `guide`'s slope `s` is, metres, if it has one.
pub fn over_slope(guide: &Guide, s: &SensorFrame) -> Option<f64> {
    guide.slope.map(|slope| s.msl - height(&slope, slope.along - beside(guide, s).along))
}

/// Whether `s` is as low as the autopilot takes a slope.
pub(crate) fn lets_go(guide: &Guide, s: &SensorFrame) -> bool {
    guide.slope.is_some_and(|slope| s.msl - slope.elevation <= LETS_GO_M)
}

/// `slope`'s height over the sea `before` metres short of its foot.
fn height(slope: &Slope, before: f64) -> f64 {
    slope.elevation + before * fdlibm::tan(slope.angle * DEG) + before * before / (2.0 * EARTH_M)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aircraft::trainer;
    use crate::autopilot::{Autopilot, Law};
    use crate::sensors::read_sensors;
    use crate::terrain::AnalyticTerrain;
    use crate::trim::{InitialCondition, create_state};
    use crate::types::*;
    use crate::validation::checked_autopilot;
    use vfs_core::geodesy::Geodetic;

    const NM: f64 = 1_852.0;
    /// Boston, to the northeast.
    const GUIDE: Guide = Guide {
        latitude: 42.36 * DEG,
        longitude: -71.0 * DEG,
        course: 35.0,
        slope: Some(Slope { along: -300.0, elevation: 6.0, angle: 3.0 }),
    };

    fn sensors() -> SensorFrame {
        let a = trainer();
        let at = InitialCondition { altitude_msl: 600.0, airspeed: 46.0, ..Default::default() };
        let env = EnvironmentSnapshot {
            terrain: std::sync::Arc::new(AnalyticTerrain::new(at.lat, at.lon, 0.0)),
            weather: Weather::default(),
            utc: 0.0,
            turbulence_seed: 172,
        };
        let state = create_state(&a, &env, &at, 0.0).unwrap();
        read_sensors(&state, &Controls::default(), &env, &a).unwrap()
    }

    /// `north` and `east` metres from the guide's point, over the level ground there.
    fn at(north: f64, east: f64) -> SensorFrame {
        let [n, e, _] = ned_basis(GUIDE.latitude, GUIDE.longitude);
        let point = to_ecef(GUIDE.latitude, GUIDE.longitude, 0.0);
        let place = vfs_core::geodesy::from_ecef(add(point, add(scale(n, north), scale(e, east))));
        let mut s = sensors();
        s.location = Geodetic { altitude: 600.0, ..place };
        s.ground_speed = 46.0;
        s.track = GUIDE.course;
        s
    }

    /// `along` the guide's line and `right` of it, metres.
    fn by(along: f64, right: f64) -> SensorFrame {
        let (sin, cos) = (GUIDE.course * DEG).sin_cos();
        at(along * cos - right * sin, along * sin + right * cos)
    }

    #[test]
    fn it_knows_where_it_is_by_the_line() {
        for (along, right) in [(-12.0 * NM, 900.0), (-300.0, -40.0), (2_000.0, 0.0), (5.0 * NM, -3_000.0)] {
            let beside = beside(&GUIDE, &by(along, right));
            assert!((beside.along - along).abs() < 1.0, "{beside:?} for {along}");
            assert!((beside.right - right).abs() < 0.1, "{beside:?} for {right}");
            assert!((beside.course / DEG - 35.0).abs() < 0.3, "{beside:?}");
        }
    }

    /// Away from the point its course is the great circle's: the same line, given from its other end,
    /// has the same course there and leaves the aircraft in the same place.
    #[test]
    fn far_along_it_is_still_the_same_great_circle() {
        let far = by(200.0 * NM, 0.0);
        let there = beside(&GUIDE, &far);
        assert!((there.course / DEG - 35.0).abs() > 1.0, "{there:?}");
        let back = Guide {
            latitude: far.location.lat,
            longitude: far.location.lon,
            course: (there.course / DEG).rem_euclid(360.0),
            slope: None,
        };
        for along in [20.0, 100.0, 180.0] {
            let s = by(along * NM, 500.0);
            let (one, other) = (beside(&GUIDE, &s), beside(&back, &s));
            assert!((one.right - other.right).abs() < 20.0, "{one:?} {other:?}");
            assert!(wrap_pi(one.course - other.course).abs() < 0.02 * DEG, "{one:?} {other:?}");
        }
    }

    #[test]
    fn it_turns_toward_the_line_and_no_steeper_than_it_may() {
        // Bank in degrees, on the line's course.
        let bank = |right: f64| follow(&GUIDE, &by(-5.0 * NM, right)).bank / DEG;
        assert!(bank(0.0).abs() < 0.2, "{}", bank(0.0));
        assert!(bank(100.0) < -5.0 && bank(-100.0) > 5.0, "{} {}", bank(100.0), bank(-100.0));
        assert!((bank(5_000.0) + 25.0).abs() < 1e-9 && (bank(-5_000.0) - 25.0).abs() < 1e-9);
        // Far off and already across it at 45 degrees, it goes straight on.
        let mut across = by(-5.0 * NM, 60_000.0);
        across.track = GUIDE.course - 45.0;
        let level = follow(&GUIDE, &across).bank / DEG;
        assert!(level.abs() < 2.0, "{level}");
    }

    #[test]
    fn it_flies_down_the_slope_and_dives_for_none() {
        let slope = GUIDE.slope.unwrap();
        let before = 4.0 * NM;
        let on = slope.elevation + before * (3.0 * DEG).tan() + before * before / (2.0 * EARTH_M);
        let climb = |over: f64| {
            let mut s = by(slope.along - before, 0.0);
            s.msl = on + over;
            assert!((over_slope(&GUIDE, &s).unwrap() - over).abs() < 0.1);
            follow(&GUIDE, &s).climb.unwrap()
        };
        let along = -46.0 * (3.0 * DEG).tan();
        assert!((climb(0.0) - along).abs() < 0.02, "{}", climb(0.0));
        assert!((climb(8.0) - along + 1.0).abs() < 0.02 && (climb(-8.0) - along - 1.0).abs() < 0.02);
        assert!((climb(500.0) + STEEPEST_DESCENT).abs() < 1e-9 && (climb(-500.0) - 5.0).abs() < 1e-9);
        let level = Guide { slope: None, ..GUIDE };
        assert_eq!(follow(&level, &by(-before, 0.0)).climb, None);
    }

    fn command(guide: Guide) -> AutopilotCommand {
        AutopilotCommand { enabled: true, guide: Some(guide), ..Default::default() }
    }

    /// Gate 3: what a guide may hold.
    #[test]
    fn a_guide_that_isn_t_a_line_is_refused() {
        assert!(checked_autopilot(&command(GUIDE)).is_ok());
        let slope = GUIDE.slope.unwrap();
        let sloped = |slope| Guide { slope: Some(slope), ..GUIDE };
        let mut bad = vec![
            Guide { latitude: 91.0 * DEG, ..GUIDE },
            Guide { longitude: -181.0 * DEG, ..GUIDE },
            Guide { course: 360.0, ..GUIDE },
            Guide { course: -0.1, ..GUIDE },
            sloped(Slope { angle: 0.9, ..slope }),
            sloped(Slope { angle: 10.1, ..slope }),
            sloped(Slope { elevation: -1_001.0, ..slope }),
            sloped(Slope { elevation: 20_001.0, ..slope }),
        ];
        for not in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            bad.extend([
                Guide { latitude: not, ..GUIDE },
                Guide { longitude: not, ..GUIDE },
                Guide { course: not, ..GUIDE },
                sloped(Slope { along: not, ..slope }),
                sloped(Slope { elevation: not, ..slope }),
                sloped(Slope { angle: not, ..slope }),
            ]);
        }
        for guide in bad {
            assert!(checked_autopilot(&command(guide)).is_err(), "{guide:?}");
        }
    }

    #[test]
    fn only_the_second_law_takes_a_guide_and_it_lets_go_at_200_ft() {
        let mut s = by(-4.0 * NM, 0.0);
        let input = Controls::default();
        let fly = |law, s: &SensorFrame, command: &mut AutopilotCommand| {
            let mut ap = Autopilot::new();
            ap.set_law(law);
            ap.update(command, &input, s, 1.0 / 120.0)
        };
        assert!(fly(Law::KeptAngle, &s, &mut command(GUIDE)).is_err());
        let foot = GUIDE.slope.unwrap().elevation;
        for (over_ft, on) in [(201.0, true), (199.0, false)] {
            s.msl = foot + over_ft * FOOT;
            let mut command = command(GUIDE);
            fly(Law::FollowedAngle, &s, &mut command).unwrap();
            assert_eq!((command.enabled, command.guide.is_some()), (on, on), "at {over_ft} ft");
        }
    }
}
