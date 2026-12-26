//! What a navigation receiver hears: pure functions of where the aircraft is and what's tuned
//! (docs/design/m8-radio-navigation.md). A station is heard as far as it's published to reach and
//! no further, over a smooth Earth: hills don't block it, and it has no errors.

use vfs_core::fdlibm::oracle as math;
use vfs_core::geodesy::{WGS84_A, WGS84_E2, to_ecef};
use vfs_core::math::{DEG, FOOT, Vec3, add, cross, dot, norm, scale, sub, unit, wrap360};

use crate::catalogue::same_end;
use crate::stations::table::{Marker, StationRow, Volume};
use crate::stations::{LandingAid, Stations, Tuned, level};

const NM: f64 = 1_852.0;
/// How far a needle goes, in dots. Its scale has two.
pub const STOP_DOTS: f64 = 2.5;

/// An antenna stands this high over its stated ground, for the line of sight.
const MAST_FT: f64 = 16.0;
/// A VOR has no bearing to give higher over it than this.
const CONE: f64 = 40.0 * DEG;
/// A localizer's reach: this far near its course, and less to either side.
const LOCALIZER_NEAR: (f64, f64) = (10.0 * DEG, 18.0 * NM);
const LOCALIZER_WIDE: (f64, f64) = (35.0 * DEG, 10.0 * NM);
const LOCALIZER_TOP: f64 = 7.0 * DEG;
const LOCALIZER_TOP_M: f64 = 4_500.0 * FOOT;
/// An ILS's DME is heard as far as its localizer, all round.
const ILS_DME_M: f64 = 18.0 * NM;
const SLOPE_REACH_M: f64 = 10.0 * NM;
const SLOPE_SIDE: f64 = 8.0 * DEG;
/// The glideslope's edges, and the needle's full scale, in parts of its angle.
const SLOPE_EDGES: [f64; 2] = [0.45, 1.75];
const SLOPE_SCALE: f64 = 0.24;
/// Half a marker's ellipse, along the course and across it, for each metre over it.
const MARKER: [f64; 2] = [1.2, 2.1];

/// Where the receiver is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Radians.
    pub lat: f64,
    pub lon: f64,
    /// Metres over the sea.
    pub altitude: f64,
    /// The ground under it, metres over the sea.
    pub ground: f64,
}

/// What settles which end of a runway is on the air, where both use one frequency.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InUse<'a> {
    /// The flight's airport, by its ident in the catalogue, and runway end.
    pub runway: Option<(&'a str, &'a str)>,
    /// Where the wind is from, true, radians, and its speed.
    pub wind: (f64, f64),
}

/// An antenna, and up there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Antenna {
    pub(crate) at: Vec3,
    pub(crate) up: Vec3,
    /// Metres over the sea.
    pub elevation: f64,
}

/// The way that's up at `at`, a point near the sea's surface, though not of length one.
pub(crate) fn flat(at: Vec3) -> Vec3 {
    [at[0], at[1], at[2] / (1.0 - WGS84_E2)]
}

/// The aircraft from an antenna.
#[derive(Clone, Copy)]
struct View {
    /// The level part of the way there, and its length.
    level: Vec3,
    ground: f64,
    height: f64,
    slant: f64,
    /// Above the horizon, radians.
    angle: f64,
}

impl Antenna {
    /// One `elevation` metres over the sea where `at` is, a point within some metres of the
    /// surface.
    pub(crate) fn over(at: Vec3, elevation: f64) -> Self {
        let up = unit(flat(at));
        let n = WGS84_A / (1.0 - WGS84_E2 * up[2] * up[2]).sqrt();
        let surface = [n * up[0], n * up[1], n * (1.0 - WGS84_E2) * up[2]];
        Self { at: add(surface, scale(up, elevation)), up, elevation }
    }

    fn of(at: [i32; 2], elevation: f64) -> Self {
        let [lat, lon] = at.map(|v| f64::from(v) / 1e7 * DEG);
        Self::over(to_ecef(lat, lon, 0.0), elevation)
    }

    /// Its latitude and longitude, radians.
    pub fn place(&self) -> (f64, f64) {
        (math::asin(self.up[2]), math::atan2(self.up[1], self.up[0]))
    }

    /// Level and north there, and east.
    pub(crate) fn compass(&self) -> [Vec3; 2] {
        let east = unit([-self.up[1], self.up[0], 0.0]);
        [cross(self.up, east), east]
    }

    fn view(&self, aircraft: Vec3) -> View {
        let away = sub(aircraft, self.at);
        let (height, level) = (dot(away, self.up), level(away, self.up));
        let ground = norm(level);
        View { level, ground, height, slant: norm(away), angle: math::atan2(height, ground) }
    }

    /// Whether the Earth's curve leaves the aircraft in sight.
    fn in_sight(&self, place: &Place, distance: f64) -> bool {
        let floor = self.elevation.min(place.ground);
        let feet = |height: f64| ((height - floor) / FOOT).max(0.0);
        let reach = 1.23 * (feet(place.altitude).sqrt() + (feet(self.elevation) + MAST_FT).sqrt());
        distance <= reach * NM
    }
}

/// How far a station of `volume` reaches `height` metres over it, metres, by the FAA's AIM 1-1-8.
/// The line of sight limits it further, and is all that limits a DME low down.
fn reach(volume: Volume, height: f64) -> f64 {
    let feet = height / FOOT;
    // Each step's top, and the reach under it.
    let steps: &[(f64, f64)] = match volume {
        Volume::Terminal => &[(12_000.0, 25.0)],
        Volume::Low => &[(18_000.0, 40.0)],
        Volume::High => &[(14_500.0, 40.0), (18_000.0, 100.0), (45_000.0, 130.0), (60_000.0, 100.0)],
        Volume::VorLow => &[(5_000.0, 40.0), (18_000.0, 70.0)],
        Volume::VorHigh => {
            &[(5_000.0, 40.0), (14_500.0, 70.0), (18_000.0, 100.0), (45_000.0, 130.0), (60_000.0, 100.0)]
        }
        Volume::DmeLow => &[(18_000.0, 130.0)],
        Volume::DmeHigh => &[(45_000.0, 130.0), (60_000.0, 100.0)],
    };
    let mut from = f64::NEG_INFINITY;
    let mut farthest: f64 = 0.0;
    for &(top, miles) in steps {
        // Where two steps meet, the longer reach is the published one.
        if (from..=top).contains(&feet) {
            farthest = farthest.max(miles * NM);
        }
        from = top;
    }
    farthest
}

/// What the course needle has to go by.
#[derive(Clone, Copy, Debug)]
pub enum Course<'a> {
    Vor {
        station: &'a StationRow,
        /// The radial the aircraft is on, degrees by the station's own north.
        radial: f64,
    },
    Localizer {
        aid: &'a LandingAid,
        /// Positive with the course to the right.
        dots: f64,
    },
}

impl<'a> Course<'a> {
    /// What it sends in Morse.
    pub fn ident(&self) -> &'a str {
        match self {
            Self::Vor { station, .. } => &station.ident,
            Self::Localizer { aid, .. } => &aid.row.call,
        }
    }
}

/// A DME's answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distance<'a> {
    pub ident: &'a str,
    /// Along the slant, metres.
    pub metres: f64,
}

/// Everything heard on one frequency. A needle with nothing to go by shows its flag.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reception<'a> {
    pub course: Option<Course<'a>>,
    /// The VOR close under the aircraft, in whose cone its bearing can't be told.
    pub under: Option<&'a StationRow>,
    /// The glideslope's needle, dots, positive with the slope above.
    pub slope: Option<f64>,
    pub distance: Option<Distance<'a>>,
}

/// Farther north or south than any station is heard, 1e-7 degrees.
const FAR: u32 = 30_000_000;

impl Stations {
    /// What a receiver tuned to `khz` hears at `place`: of two stations, the nearest it can.
    pub fn receive(&self, khz: u32, place: &Place, in_use: &InUse) -> Reception<'_> {
        let aircraft = to_ecef(place.lat, place.lon, place.altitude);
        let lat = (place.lat / DEG * 1e7) as i32;
        let mut course: Option<(f64, Course)> = None;
        let mut under = None;
        let mut distance: Option<Distance> = None;
        let mut nearer = |away: f64, heard| {
            if course.is_none_or(|(nearest, _)| away < nearest) {
                course = Some((away, heard));
            }
        };
        let mut measure = |ident, metres: f64| {
            if distance.is_none_or(|d: Distance| metres < d.metres) {
                distance = Some(Distance { ident, metres });
            }
        };
        for &tuned in self.tuned(khz) {
            match tuned {
                Tuned::Station(i) => {
                    let station = &self.all()[i as usize];
                    if station.at[0].abs_diff(lat) > FAR {
                        continue;
                    }
                    // One whose height nobody states is taken to stand on ground like that below.
                    let elevation = station.elevation.map_or(place.ground, |dm| f64::from(dm) / 10.0);
                    if let Some(volume) = station.vor.filter(|_| station.khz == khz) {
                        let antenna = Antenna::of(station.at, elevation);
                        let north = f64::from(station.variation.unwrap_or(0)) / 100.0;
                        match antenna.bearing(volume, place, aircraft) {
                            Some((away, Some(bearing))) => {
                                let radial = wrap360(bearing / DEG - north);
                                nearer(away, Course::Vor { station, radial });
                            }
                            Some((_, None)) => under = Some(station),
                            None => {}
                        }
                    }
                    if let Some(dme) = station.dme.filter(|dme| dme.khz == khz) {
                        let antenna = Antenna::of(dme.at, elevation);
                        let view = antenna.view(aircraft);
                        if view.ground <= reach(dme.volume, place.altitude - elevation)
                            && antenna.in_sight(place, view.ground)
                        {
                            measure(&station.ident, view.slant);
                        }
                    }
                }
                Tuned::Aid(i) => {
                    let aid = &self.aids()[i as usize];
                    if !self.on_the_air(aid, in_use) {
                        continue;
                    }
                    if let Some((away, dots)) = aid.localizer(place, aircraft) {
                        nearer(away, Course::Localizer { aid, dots });
                    }
                    if let Some(dme) = &aid.dme {
                        let view = dme.view(aircraft);
                        if view.ground <= ILS_DME_M && dme.in_sight(place, view.ground) {
                            measure(&aid.row.call, view.slant);
                        }
                    }
                }
            }
        }
        let course = course.map(|(_, heard)| heard);
        let slope = match course {
            Some(Course::Localizer { aid, .. }) => aid.slope(aircraft),
            _ => None,
        };
        Reception { course, under, slope, distance }
    }

    /// Whether `aid` transmits. Where an airport has more than one on a frequency an interlock
    /// lets only one: the flight's runway if it's one of them, else the one most into the wind,
    /// else the lowest number.
    fn on_the_air(&self, aid: &LandingAid, in_use: &InUse) -> bool {
        let rival = |a: &&LandingAid| a.row.khz == aid.row.khz;
        let rivals = || self.aids_at(&aid.row.airport).iter().filter(rival);
        let chosen = |a: &LandingAid| {
            in_use.runway.is_some_and(|(airport, end)| a.row.airport == airport && same_end(&a.row.end, end))
        };
        if rivals().count() == 1 || chosen(aid) {
            return true;
        }
        if rivals().any(chosen) {
            return false;
        }
        let (from, speed) = in_use.wind;
        // To the tenth of a metre a second: a wind straight across favors neither.
        let headwind = |a: &LandingAid| (speed * math::cos(from - a.course()) * 10.0).round() as i64;
        let best = rivals().min_by_key(|a| (-headwind(a), a.row.end.as_str()));
        best.is_some_and(|best| std::ptr::eq(best, aid))
    }

    /// The marker beacon the aircraft is over, if any: of two, the one it's deeper in.
    pub fn marker(&self, place: &Place) -> Option<Marker> {
        let aircraft = to_ecef(place.lat, place.lon, place.altitude);
        let heard = self.aids().iter().flat_map(|aid| {
            aid.markers.iter().filter_map(move |(marker, antenna)| {
                let view = antenna.view(aircraft);
                let along = dot(view.level, aid.toward);
                let across = dot(view.level, cross(aid.toward, antenna.up));
                let half = MARKER.map(|part| part * view.height);
                let depth = (along / half[0]).powi(2) + (across / half[1]).powi(2);
                (view.height > 0.0 && depth <= 1.0).then_some((depth, *marker))
            })
        });
        heard.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, marker)| marker)
    }
}

impl LandingAid {
    /// How far off the localizer is and its needle, if it's heard.
    fn localizer(&self, place: &Place, aircraft: Vec3) -> Option<(f64, f64)> {
        let antenna = &self.localizer;
        let view = antenna.view(aircraft);
        let (ahead, off) = self.beside(antenna, &view);
        if ahead < 0.0 && !self.row.back {
            return None;
        }
        let (_, reach) = [LOCALIZER_NEAR, LOCALIZER_WIDE].into_iter().find(|(side, _)| off.abs() <= *side)?;
        let heard = view.ground <= reach
            && view.angle <= LOCALIZER_TOP
            && place.altitude - antenna.elevation <= LOCALIZER_TOP_M
            && antenna.in_sight(place, view.ground);
        // The same signal on both sides of the antenna, so it leads back to front behind it.
        heard.then(|| (view.ground, (-2.0 * off / self.half_width).clamp(-STOP_DOTS, STOP_DOTS)))
    }

    /// The glideslope's needle, if it's heard.
    fn slope(&self, aircraft: Vec3) -> Option<f64> {
        let (antenna, angle) = self.slope.as_ref()?;
        let view = antenna.view(aircraft);
        // To the side of the course's line, not of the antenna, which stands well off the runway.
        let ahead = -dot(view.level, self.toward);
        let line = self.localizer.view(aircraft);
        let aside = dot(line.level, cross(self.toward, self.localizer.up)).abs();
        let heard = ahead > 0.0
            && math::atan2(aside, ahead) <= SLOPE_SIDE
            && view.ground <= SLOPE_REACH_M
            && (SLOPE_EDGES[0] * angle..=SLOPE_EDGES[1] * angle).contains(&view.angle);
        heard.then(|| (2.0 * (angle - view.angle) / (SLOPE_SCALE * angle)).clamp(-STOP_DOTS, STOP_DOTS))
    }

    /// How far the aircraft is from `antenna` on the side that approaches come from, metres, and
    /// its angle to the right of the course's line, radians.
    fn beside(&self, antenna: &Antenna, view: &View) -> (f64, f64) {
        let ahead = -dot(view.level, self.toward);
        let right = dot(view.level, cross(self.toward, antenna.up));
        (ahead, math::atan2(right, ahead.abs()))
    }
}

impl Antenna {
    /// How far off a VOR here is, if it's heard, and outside its cone the true bearing from it, radians.
    fn bearing(&self, volume: Volume, place: &Place, aircraft: Vec3) -> Option<(f64, Option<f64>)> {
        let view = self.view(aircraft);
        let heard = view.ground <= reach(volume, place.altitude - self.elevation)
            && self.in_sight(place, view.ground);
        let [north, east] = self.compass();
        let bearing = || math::atan2(dot(view.level, east), dot(view.level, north));
        heard.then(|| (view.ground, (view.angle <= CONE).then(bearing)))
    }
}
