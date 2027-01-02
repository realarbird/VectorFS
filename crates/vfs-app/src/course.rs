//! NAV and APR (docs/design/m8-autopilot-nav-approach.md): which line the autopilot follows, taken from
//! what the course needle goes by, and when it's given one and when that's taken away. The simulation
//! knows no stations. It flies the line it's given by its own sensors.

use vfs_avionics::{AvionicsState, CdiSource, Coupled, Coupling, DirectTo, NavCourse, PanelPower};
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::{DEG, FOOT, dot, norm, sub, wrap360};
use vfs_core::types::{AutopilotCommand, Guide, SimulationSnapshot, Slope, VerticalMode};
use vfs_sim::guide::LETS_GO_M;
use vfs_world::radio::{Course, Reception, STOP_DOTS};
use vfs_world::stations::{LandingAid, table::StationRow};

use crate::autopilot::Press;

/// A line is followed once its needle is this near the middle, dots.
const INSIDE_DOTS: f64 = 2.0;
/// The slope is reached from below up to this far over it, dots: more was flown with nobody looking.
const JUST_OVER_DOTS: f64 = 0.5;
/// How long a VOR's line stands in its cone, seconds.
const CONE_S: f64 = 120.0;
/// What the simulation was asked for and hasn't shown for this long, it was refused, or something else was
/// chosen since, seconds.
const ANSWER_S: f64 = 1.0;
/// How long a mode flashes once its line is taken away, seconds, and how often a second.
const FLASH_S: f64 = 5.0;
const FLASH_HZ: f64 = 2.0;

/// Climbed back over this, over the runway, it's no longer on the approach, metres.
const CLIMBED_BACK_M: f64 = 1_000.0 * FOOT;

/// The buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// NAV: whatever the course needle goes by.
    Nav,
    /// APR: a localizer, and its glideslope once that's reached from below.
    Approach,
}

/// What a line was taken from. Another of these is another line.
#[derive(Clone, Debug, PartialEq)]
enum Source {
    Vor { ident: String, khz: u32, course: f64 },
    Localizer { call: String, khz: u32 },
    Direct(DirectTo),
}

/// What the course needle goes by, as a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    source: Source,
    guide: Guide,
    /// The needle, positive with the line to the right. A VOR's cone has none.
    dots: Option<f64>,
    /// The glideslope's needle, positive with the slope above.
    slope: Option<(Slope, f64)>,
}

/// `aid`'s course.
fn along(aid: &LandingAid) -> Guide {
    let (latitude, longitude) = aid.localizer.place();
    Guide { latitude, longitude, course: degrees(aid.course() / DEG), slope: None }
}

fn slope(aid: &LandingAid) -> Option<Slope> {
    let (antenna, angle) = aid.slope.as_ref()?;
    Some(Slope { along: aid.slope_along()?, elevation: antenna.elevation, angle: angle / DEG })
}

/// `station`'s course `obs`, by its own north.
fn radial(station: &StationRow, obs: f64) -> Guide {
    let [latitude, longitude] = station.at.map(|v| f64::from(v) / 1e7 * DEG);
    let north = f64::from(station.variation.unwrap_or(0)) / 100.0;
    Guide { latitude, longitude, course: degrees(obs + north), slope: None }
}

/// The GPS's way, by its far end. It goes through both ends on the Earth's own shape, as the needle's
/// line, drawn on a sphere, does too.
fn way(direct: &DirectTo) -> Option<Guide> {
    let to = direct.to;
    let [north, east, _] = ned_basis(to.lat, to.lon);
    let back = sub(to_ecef(direct.from.lat, direct.from.lon, 0.0), to_ecef(to.lat, to.lon, 0.0));
    // Asked for when already there, any way leads to it.
    (norm(back) >= 1.0).then(|| Guide {
        latitude: to.lat,
        longitude: to.lon,
        course: degrees(dot(back, east).atan2(dot(back, north)) / DEG + 180.0),
        slope: None,
    })
}

/// `value` from 0 up to but not 360, to which `wrap360` can round.
fn degrees(value: f64) -> f64 {
    let value = wrap360(value);
    if value >= 360.0 { 0.0 } else { value }
}

impl Heard {
    /// What the needle on the panel goes by, if it has no flag. A localizer has no line from behind,
    /// where its needle leads the wrong way.
    pub fn of(
        snapshot: &SimulationSnapshot,
        avionics: &AvionicsState,
        power: PanelPower,
        received: &Reception,
    ) -> Option<Self> {
        let s = &snapshot.sensors;
        if avionics.cdi_source == CdiSource::Gps {
            let direct = avionics.direct.as_ref().filter(|_| power.gps)?;
            return Some(Self {
                guide: way(direct)?,
                dots: Some(direct.leg(s.location).dots),
                slope: None,
                source: Source::Direct(direct.clone()),
            });
        }
        let (khz, course) = (avionics.nav1_active_khz, avionics.obs1_course_deg);
        let vor = |station: &StationRow, dots| Self {
            source: Source::Vor { ident: station.ident.clone(), khz, course },
            guide: radial(station, course),
            dots,
            slope: None,
        };
        if !power.nav_com {
            return None;
        }
        // Straight over a station it's that one, even if another is heard behind it.
        if let Some(station) = received.under {
            return Some(vor(station, None));
        }
        match received.course? {
            Course::Vor { station, radial } => {
                let (dots, _) = NavCourse::Vor { radial_deg: radial }.needle(course);
                Some(vor(station, Some(dots)))
            }
            Course::Localizer { aid, dots } => {
                let guide = along(aid);
                let before = vfs_sim::guide::beside(&guide, s).along < 0.0;
                before.then(|| Self {
                    source: Source::Localizer { call: aid.row.call.clone(), khz },
                    guide,
                    dots: Some(dots),
                    slope: slope(aid).zip(received.slope),
                })
            }
        }
    }

    /// The line the simulation is given, and down the slope if `slope`.
    pub fn guide(&self, slope: bool) -> Guide {
        Guide { slope: self.slope.filter(|_| slope).map(|(slope, _)| slope), ..self.guide }
    }

    fn inside(&self) -> bool {
        self.dots.is_some_and(|dots| dots.abs() < INSIDE_DOTS)
    }

    fn has(&self, mode: Mode) -> bool {
        mode == Mode::Nav || matches!(self.source, Source::Localizer { .. })
    }
}

/// The line it's on.
#[derive(Clone, Debug)]
struct Followed {
    heard: Heard,
    slope: bool,
    /// The glideslope's needle at the last look, dots.
    needle: Option<f64>,
    /// The tick it went into a VOR's cone.
    cone: Option<u64>,
}

/// An approach that has taken its slope: the autopilot lets go at 200 ft over the runway by it, though the
/// line is gone. While the line's there, the simulation does.
#[derive(Clone, Copy, Debug)]
struct Approach {
    /// The slope's foot, metres over the sea.
    elevation: f64,
    /// Whether it has been under [`CLIMBED_BACK_M`].
    low: bool,
}

impl Approach {
    fn down(slope: &Slope) -> Self {
        Self { elevation: slope.elevation, low: false }
    }

    /// Whether it's still flown, with the aircraft as `snapshot` has it.
    fn goes_on(&mut self, snapshot: &SimulationSnapshot) -> bool {
        let high = self.over(snapshot) > CLIMBED_BACK_M;
        let climbed_back = high && self.low;
        self.low |= !high;
        !climbed_back
    }

    /// Metres over the runway.
    fn over(&self, snapshot: &SimulationSnapshot) -> f64 {
        snapshot.sensors.msl - self.elevation
    }
}

fn on_a_slope(ap: &AutopilotCommand) -> bool {
    ap.guide.is_some_and(|guide| guide.slope.is_some())
}

/// Where the airplane is by the slope's `needle`, in words: off it with the needle at its stop.
fn beside_the_slope(needle: Option<f64>) -> &'static str {
    match needle {
        Some(dots) if dots >= STOP_DOTS => ", below the slope",
        Some(dots) if dots <= -STOP_DOTS => ", above the slope",
        _ => " and the slope",
    }
}

/// What the simulation was last asked for and hasn't shown yet. The window sends it right after the look that
/// asked, and the flight may take a frame or more to act on it: until it shows, the command is an older one.
/// It counts from the last look, not from a press since then: a frame that took long counts whole at the next
/// one. That does no harm only while the window counts no frame as more than 0.25 s, well under [`ANSWER_S`].
///
/// Only the slow `gate_14_what_s_sent_shows_frames_later_at_every_rate` catches a request being taken as shown by a
/// command older than it, so it's run again whenever this file changes.
#[derive(Clone, Copy, Debug)]
struct Asked {
    /// Nothing, if it was asked for before the last had shown: an older command could look the same.
    shows_as: Option<Press>,
    /// Since then, on the window's clock, seconds, and on the simulation's.
    seconds: f64,
    ticks: u64,
}

impl Asked {
    /// By whichever clock went less far: the flight may be held still, and one frame may take long.
    fn waited(&self) -> f64 {
        self.seconds.min(self.ticks as f64 * vfs_sim::dynamics::PHYSICS_DT)
    }

    fn shows(&self, ap: &AutopilotCommand) -> bool {
        match self.shows_as {
            Some(Press::Follow(guide)) => ap.guide == Some(guide),
            Some(Press::Leave) => ap.guide.is_none(),
            Some(Press::Off) => !ap.enabled,
            _ => false,
        }
    }
}

/// A mode that lost its line, or was refused one. It flashes where the display would say HDG.
#[derive(Clone, Copy, Debug)]
struct Lost {
    mode: Mode,
    /// How long ago, seconds.
    since: f64,
    /// Whether the pilot has chosen since what holds the heading, which ends the flash, and the climb.
    heading: bool,
    climb: bool,
}

impl Lost {
    fn just(mode: Mode) -> Self {
        Self { mode, since: 0.0, heading: false, climb: false }
    }
}

/// What NAV and APR are doing.
#[derive(Debug, Default)]
pub struct Courses {
    mode: Option<Mode>,
    followed: Option<Followed>,
    /// Whether it has been under the slope since APR was pressed, or since the line changed.
    under: bool,
    approach: Option<Approach>,
    /// Whether the simulation had the autopilot on at the last look, and its sequence then.
    on: bool,
    seen: u64,
    asked: Option<Asked>,
    lost: Option<Lost>,
    /// Why the last press armed nothing.
    refused: Option<&'static str>,
}

impl Courses {
    /// NAV or APR pressed. Pressed again, it's off. `refused` is why the flight takes no line, if it
    /// doesn't.
    pub fn press(&mut self, mode: Mode, refused: Option<&'static str>) -> Option<Press> {
        self.refused = refused;
        if refused.is_some() {
            (self.mode, self.lost) = (None, Some(Lost::just(mode)));
            return None;
        }
        self.lost = None;
        self.under = false;
        self.approach = None;
        if self.mode == Some(mode) {
            self.mode = None;
            return self.leave();
        }
        self.mode = Some(mode);
        let followed = self.followed.as_mut()?;
        if !followed.heard.has(mode) {
            return self.leave();
        }
        if std::mem::take(&mut followed.slope) {
            let guide = followed.heard.guide(false);
            return self.send(Press::Follow(guide));
        }
        None
    }

    /// Notes what's asked for, by the pilot too, so that nothing's judged before it shows.
    fn send(&mut self, press: Press) -> Option<Press> {
        let shows_as = self.asked.is_none().then_some(press);
        self.asked = Some(Asked { shows_as, seconds: 0.0, ticks: 0 });
        Some(press)
    }

    /// Notes one of the autopilot's buttons as it's pressed: what to send after the next look. While a mode
    /// flashes the display doesn't show what came on in its place, so a button takes that over: it doesn't
    /// switch it off.
    pub fn pressed(&mut self, press: Press) -> Press {
        let (heading, climb) = self.lost.map_or((true, true), |lost| (lost.heading, lost.climb));
        let sent = match press {
            Press::Heading if !heading => Press::TakeHeading,
            Press::Altitude if !climb => Press::TakeAltitude,
            Press::VerticalSpeed if !climb => Press::TakeVerticalSpeed,
            _ => press,
        };
        match press {
            Press::Heading => self.chosen(Some(true), None),
            Press::Altitude => self.chosen(None, Some(VerticalMode::Altitude)),
            Press::VerticalSpeed => self.chosen(None, Some(VerticalMode::VerticalSpeed)),
            _ => {}
        }
        sent
    }

    /// Notes what the pilot chose: whether to hold a heading, and a vertical mode. That takes the place of the
    /// line or the slope at once, whatever the simulation still shows, and nothing lets go for the pilot.
    pub fn chosen(&mut self, heading: Option<bool>, vertical: Option<VerticalMode>) {
        if let Some(lost) = &mut self.lost {
            lost.heading |= heading.is_some();
            lost.climb |= vertical.is_some();
        }
        let Some(followed) = &mut self.followed else {
            if heading.is_some() || vertical.is_some() {
                self.approach = None;
            }
            return;
        };
        if heading == Some(true) {
            (self.mode, self.followed, self.approach) = (None, None, None);
            self.send(Press::Leave);
        } else if vertical.is_some() && !followed.slope {
            // What's left of a slope flown before this line.
            self.approach = None;
        } else if vertical.is_some_and(|mode| mode != VerticalMode::Off) {
            followed.slope = false;
            let guide = followed.heard.guide(false);
            (self.mode, self.approach) = (Some(Mode::Nav), None);
            self.send(Press::Follow(guide));
        }
    }

    /// Off the line, if it's on one.
    fn leave(&mut self) -> Option<Press> {
        self.followed.take()?;
        self.send(Press::Leave)
    }

    /// The line's gone, and the mode with it.
    fn lose(&mut self) -> Option<Press> {
        self.lost = self.mode.take().map(Lost::just);
        self.leave()
    }

    fn follow(&mut self, heard: Heard) -> Option<Press> {
        let guide = heard.guide(false);
        self.under = false;
        self.followed = Some(Followed { heard, slope: false, needle: None, cone: None });
        self.send(Press::Follow(guide))
    }

    /// Looks at the flight as `snapshot` has it and at what's `heard`, `dt` seconds after the last look:
    /// what the simulation is to be told, if anything. `refused` as for a press.
    pub fn look(
        &mut self,
        snapshot: &SimulationSnapshot,
        heard: Option<Heard>,
        refused: Option<&'static str>,
        dt: f64,
    ) -> Option<Press> {
        let lost = self.lost.map(|lost| Lost { since: lost.since + dt, ..lost });
        self.lost = lost.filter(|lost| lost.since < FLASH_S);
        let ticks = snapshot.sequence.saturating_sub(std::mem::replace(&mut self.seen, snapshot.sequence));
        let was_on = std::mem::replace(&mut self.on, snapshot.autopilot.enabled);
        if refused.is_some() || was_on && !self.on {
            // A replay flies its own lines, and whatever switched the autopilot off ended this one.
            (self.mode, self.followed) = (None, None);
        }
        if refused.is_some() || !self.on {
            (self.approach, self.asked) = (None, None);
            return None;
        }
        self.asked = self
            .asked
            .map(|asked| Asked { seconds: asked.seconds + dt, ticks: asked.ticks + ticks, ..asked })
            .filter(|asked| asked.waited() < ANSWER_S && !asked.shows(&snapshot.autopilot));
        if let (Some(followed), Some(heard)) = (&mut self.followed, &heard) {
            followed.needle = heard.slope.map(|(_, dots)| dots);
        }
        let settled = self.asked.is_none();
        if settled && let Some(press) = self.agree(&snapshot.autopilot) {
            return Some(press);
        }
        if self.approach.as_mut().is_some_and(|approach| !approach.goes_on(snapshot)) {
            self.approach = None;
        }
        if let Some(approach) = self.approach
            && !on_a_slope(&snapshot.autopilot)
            && approach.over(snapshot) <= LETS_GO_M
        {
            (self.mode, self.followed, self.approach) = (None, None, None);
            return self.send(Press::Off);
        }
        if !settled {
            return None;
        }
        let mode = self.mode?;
        let Some(followed) = &mut self.followed else {
            return self.follow(heard.filter(|heard| heard.inside() && heard.has(mode))?);
        };
        let Some(heard) = heard else { return self.lose() };
        if heard.source != followed.heard.source {
            // Tuned to something else, or the course turned: in the cone there's no needle to wait for.
            let on = heard.inside() || heard.dots.is_none();
            if on && heard.has(mode) {
                return self.follow(heard);
            }
            self.under = false;
            return self.leave();
        }
        let Some(dots) = heard.dots else {
            let since = *followed.cone.get_or_insert(self.seen);
            let seconds = (self.seen - since) as f64 * vfs_sim::dynamics::PHYSICS_DT;
            return if seconds > CONE_S { self.lose() } else { None };
        };
        if followed.cone.take().is_some() && dots.abs() > INSIDE_DOTS {
            return self.lose();
        }
        if mode == Mode::Nav {
            return None;
        }
        match heard.slope {
            None if followed.slope => self.lose(),
            Some((_, dots)) if !followed.slope && dots > 0.0 => {
                self.under = true;
                None
            }
            Some((_, dots)) if !followed.slope && dots < -JUST_OVER_DOTS => {
                self.under = false;
                None
            }
            Some(_) if !followed.slope && self.under => {
                followed.slope = true;
                let guide = heard.guide(true);
                self.approach = guide.slope.as_ref().map(Approach::down);
                self.send(Press::Follow(guide))
            }
            _ => None,
        }
    }

    /// Goes by the simulation's command where it isn't as it was asked to be.
    fn agree(&mut self, ap: &AutopilotCommand) -> Option<Press> {
        match (&mut self.followed, &ap.guide) {
            (Some(_), None) => (self.mode, self.followed, self.approach) = (None, None, None),
            (Some(followed), Some(guide)) if followed.slope && guide.slope.is_none() => {
                (followed.slope, self.mode, self.approach) = (false, Some(Mode::Nav), None);
            }
            // One left by a replay, with no radio behind it. On a slope, it still lets go at 200 ft.
            (None, Some(guide)) => {
                self.approach = guide.slope.as_ref().map(Approach::down);
                let mode = if guide.slope.is_some() { Mode::Approach } else { Mode::Nav };
                self.lost = Some(Lost::just(mode));
                return self.send(Press::Leave);
            }
            _ => {}
        }
        None
    }

    /// What the autopilot's display says of it, with the autopilot as `ap`.
    pub fn shown(&self, ap: &AutopilotCommand) -> Option<Coupling> {
        let coupling = |mode, course, slope| Coupling { approach: mode == Mode::Approach, course, slope };
        if let Some(guide) = ap.guide.filter(|_| ap.enabled) {
            let down = guide.slope.is_some();
            let armed = !down && self.mode == Some(Mode::Approach);
            let mode = if down { Mode::Approach } else { self.mode.unwrap_or(Mode::Nav) };
            let slope = if down { Some(Coupled::On) } else { armed.then_some(Coupled::Armed) };
            return Some(coupling(mode, Coupled::On, slope));
        }
        if let Some(mode) = self.mode {
            return Some(coupling(mode, Coupled::Armed, None));
        }
        let Lost { mode, since, .. } = self.lost.filter(|lost| !lost.heading)?;
        let lit = (since * FLASH_HZ).fract() < 0.5;
        Some(coupling(mode, Coupled::Lost { lit }, None))
    }

    /// What it's doing, in words.
    pub fn says(&self, mode: Mode, ap: &AutopilotCommand) -> String {
        if let Some(why) = self.refused {
            return format!("refused, {why}");
        }
        match (self.mode == Some(mode), &self.followed) {
            (true, Some(followed)) if on_a_slope(ap) => {
                format!("on the course{}", beside_the_slope(followed.needle))
            }
            (true, Some(_)) => "on the course".to_owned(),
            (true, None) if ap.enabled => "waits for the needle".to_owned(),
            (true, None) => "waits, once AP is on".to_owned(),
            (false, _) => "off".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_s_off_the_slope_in_words_once_the_needle_is_at_its_stop() {
        for (dots, says) in [
            (0.0, " and the slope"),
            (2.499, " and the slope"),
            (2.5, ", below the slope"),
            (4.6, ", below the slope"),
            (-2.499, " and the slope"),
            (-2.5, ", above the slope"),
            (-4.6, ", above the slope"),
        ] {
            assert_eq!(beside_the_slope(Some(dots)), says, "{dots}");
        }
        assert_eq!(beside_the_slope(None), " and the slope");
    }
}
