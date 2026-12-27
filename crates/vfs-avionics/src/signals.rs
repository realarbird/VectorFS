//! What reaches the panel from outside the aircraft. Whoever flies it works these out, from the
//! world's stations and its magnetic field; this crate knows neither.

use vfs_core::math::{DEG, wrap_pi, wrap360};

use crate::state::ToFromFlag;

/// What the aircraft's antennas and compass have to go by where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Signals {
    /// Magnetic variation, degrees, east positive: true = magnetic + variation.
    pub variation_deg: f64,
    /// The Earth's magnetic field along the ground, nanotesla.
    pub field_nt: f64,
    /// What NAV 1 is picking up on its active frequency.
    pub nav1: NavSignal,
    /// While "AP OFF" flashes on the autopilot's display, whether it's lit now.
    pub autopilot_off: Option<bool>,
    /// What NAV or APR is doing, if one's chosen.
    pub coupling: Option<Coupling>,
    /// The altitude hold gives up its climb for want of airspeed.
    pub low_speed: bool,
}

/// The autopilot by the needles, for its display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coupling {
    /// APR, and not NAV.
    pub approach: bool,
    pub course: Coupled,
    /// The glideslope, on APR.
    pub slope: Option<Coupled>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coupled {
    /// It waits for its needle.
    Armed,
    On,
    /// Its line was taken away, which flashes.
    Lost {
        lit: bool,
    },
}

/// What a navigation receiver picks up. Nothing at all shows its flags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavSignal {
    pub course: Option<NavCourse>,
    /// What the course's station sends in Morse.
    pub ident: Option<String>,
    /// The glideslope's needle, dots, positive with the slope above.
    pub slope_dots: Option<f64>,
    /// A DME's ident and slant range, nautical miles.
    pub dme: Option<(String, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NavCourse {
    /// The radial of the VOR the aircraft is on, degrees by the station's own north.
    Vor { radial_deg: f64 },
    /// A localizer's needle, positive with the course to the right.
    Localizer { dots: f64 },
}

/// A VOR's needle is this far off at each dot, degrees.
const VOR_DEG_PER_DOT: f64 = 5.0;

impl NavCourse {
    /// The needle and the TO-FROM flag with the course selector at `obs_deg`. A localizer has one
    /// course, whatever is selected.
    pub fn needle(self, obs_deg: f64) -> (f64, ToFromFlag) {
        match self {
            Self::Localizer { dots } => (dots, ToFromFlag::To),
            Self::Vor { radial_deg } => {
                // How far the selected course is clockwise of the radial, going out.
                let out = wrap_pi((obs_deg - radial_deg) * DEG) / DEG;
                if out.abs() < 90.0 {
                    (out / VOR_DEG_PER_DOT, ToFromFlag::From)
                } else {
                    let back = wrap_pi((180.0 - out) * DEG) / DEG;
                    (back / VOR_DEG_PER_DOT, ToFromFlag::To)
                }
            }
        }
    }
}

impl Default for Signals {
    /// A place where magnetic north is true north, with a field like the northern US's.
    fn default() -> Self {
        Self {
            variation_deg: 0.0,
            field_nt: 20_000.0,
            nav1: NavSignal::default(),
            autopilot_off: None,
            coupling: None,
            low_speed: false,
        }
    }
}

/// Below this much level field a compass card has nothing to turn it, and up to the second it's
/// sluggish: NOAA's limits for the World Magnetic Model, round the magnetic poles.
const COMPASS_DEAD_NT: f64 = 2_000.0;
const COMPASS_WEAK_NT: f64 = 6_000.0;

impl Signals {
    /// `true_deg` by the compass, degrees from 0 to 360.
    pub fn magnetic(&self, true_deg: f64) -> f64 {
        wrap360(true_deg - self.variation_deg)
    }

    /// How many times slower than usual the compass card turns; `None` where it doesn't.
    pub(crate) fn compass_lag(&self) -> Option<f64> {
        let pull = (self.field_nt - COMPASS_DEAD_NT) / (COMPASS_WEAK_NT - COMPASS_DEAD_NT);
        (pull > 0.0).then(|| 1.0 / pull.min(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compass_slows_and_stops_near_the_magnetic_poles() {
        let lag = |field_nt| Signals { field_nt, ..Signals::default() }.compass_lag();
        assert_eq!([lag(50_000.0), lag(6_000.0)], [Some(1.0); 2]);
        assert_eq!(lag(4_000.0), Some(2.0));
        assert_eq!([lag(2_000.0), lag(0.0)], [None; 2]);
    }

    #[test]
    fn a_vor_s_needle_follows_the_course_selected() {
        for (radial_deg, obs, dots, flag) in [
            // On the 090 radial: flying out on it, and back in on 270.
            (90.0, 90.0, 0.0, ToFromFlag::From),
            (90.0, 270.0, 0.0, ToFromFlag::To),
            // On the 095 radial the 090 is to the left going out, and to the right coming in.
            (95.0, 90.0, -1.0, ToFromFlag::From),
            (95.0, 270.0, 1.0, ToFromFlag::To),
            // Across north.
            (358.0, 3.0, 1.0, ToFromFlag::From),
        ] {
            let read = NavCourse::Vor { radial_deg }.needle(obs);
            assert!((read.0 - dots).abs() < 1e-9 && read.1 == flag, "{radial_deg} by {obs}: {read:?}");
        }
        let localizer = NavCourse::Localizer { dots: 0.7 };
        assert_eq!(localizer.needle(10.0), localizer.needle(200.0));
    }

    #[test]
    fn magnetic_is_true_less_an_easterly_variation() {
        let east = Signals { variation_deg: 10.0, ..Signals::default() };
        assert_eq!((east.magnetic(190.0), east.magnetic(5.0)), (180.0, 355.0));
    }
}
