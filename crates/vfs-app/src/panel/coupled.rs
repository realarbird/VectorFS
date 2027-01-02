//! NAV and APR by the panel's own receivers (docs/design/m8-autopilot-nav-approach.md): gates 2, 4 to 11
//! and 14, on the two flight models the app flies.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use vfs_avionics::{Coupled, Coupling};
use vfs_core::geodesy::{from_ecef, ned_basis, to_ecef};
use vfs_core::math::{FOOT, KNOT, add, scale, sub};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{AircraftDefinition, EnvironmentSnapshot, Guide, VerticalMode, Weather};
use vfs_sim::dynamics::PHYSICS_DT;
use vfs_sim::engine::{ReplayProgress, SimulationEngine};
use vfs_sim::guide::{LETS_GO_M, beside};
use vfs_sim::recording::Recording;
use vfs_sim::terrain::AnalyticTerrain;
use vfs_sim::trim::InitialCondition;
use vfs_sim::validation::checked_autopilot;
use vfs_world::stations::table::{LocalizerKind, Volume};

use crate::autopilot::Edit;
use crate::flight::{self, Model};

use super::*;

mod frames;
mod let_go;
mod low_speed;

const MODELS: [Model; 2] = [Model::Systems, Model::M7GroundWind];

/// A flight with its panel, looked at once a frame in the window's order: the snapshot, the look, and then
/// what's asked for is sent, the overlay's edits last.
struct Flown {
    e: SimulationEngine,
    aircraft: AircraftDefinition,
    panel: Panel,
    avionics: AvionicsState,
    shown: SimulationSnapshot,
    /// What the panel asked for, and the ticks flown when it took effect.
    sent: Vec<(u32, Press)>,
    /// What's sent and hasn't taken effect, and the tick before which it does.
    due: VecDeque<(u32, Sent)>,
    /// The overlay's copy of the command, and the simulation's sequence when that was last edited.
    overlay: (AutopilotCommand, u64),
    /// How many ticks late it does.
    late: u32,
    /// Ticks to a frame, and the frames so far.
    rate: f64,
    frames: u32,
}

/// What the window sends the flight.
#[derive(Clone, Copy)]
enum Sent {
    Press(Press),
    Edit(Edit),
}

/// `ahead` along `course` from `place` and `right` of it, metres over the Earth's own surface.
fn from(place: (f64, f64), course: f64, ahead: f64, right: f64) -> Geodetic {
    let [north, east, _] = ned_basis(place.0, place.1);
    let (sin, cos) = (course * DEG).sin_cos();
    let way = add(scale(north, cos), scale(east, sin));
    let aside = sub(scale(east, cos), scale(north, sin));
    from_ecef(add(to_ecef(place.0, place.1, 0.0), add(scale(way, ahead), scale(aside, right))))
}

/// `wind` knots from `from`, true, and what a report that adds `gusts` more says of the air.
fn weather(from: f64, wind: f64, gusts: f64) -> Weather {
    let (wind_speed, gust) = (wind * KNOT, (wind + gusts) * KNOT);
    let turbulence = ((gust - wind_speed) / 12.0).min(1.0);
    Weather { wind_direction: wrap360(from), wind_speed, gust, turbulence, ..Weather::default() }
}

impl Flown {
    /// At `at`, over ground `ground` metres over the sea, with its heading, altitude and airspeed held. Where the
    /// power isn't enough for `kt` in level flight it starts at the fastest it is, by fives, and is still
    /// asked for `kt`.
    fn new(
        model: Model,
        (at, ground): (Geodetic, f64),
        (msl, heading, kt): (f64, f64, f64),
        weather: Weather,
        avionics: AvionicsState,
    ) -> Self {
        let environment = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(at.lat, at.lon, ground)),
            weather,
            utc: 1_798_200_000_000.0,
            turbulence_seed: 172,
        };
        let at = |airspeed: f64| {
            let start = InitialCondition {
                lat: at.lat,
                lon: at.lon,
                altitude_msl: msl,
                heading: vfs_core::math::wrap_pi(heading * DEG),
                airspeed,
                ..InitialCondition::default()
            };
            let (mut e, aircraft) =
                flight::engine(environment.clone(), &start, SystemsInitialCondition::Running, model).ok()?;
            // NAV and APR take the second law or a later one, whatever the window's flights start on.
            e.set_autopilot_law(vfs_sim::autopilot::Law::NEWEST).ok()?;
            Some((e, aircraft))
        };
        let slower = (0..8).map(|i| kt - 5.0 * f64::from(i));
        let (from, (mut e, aircraft)) =
            slower.filter_map(|from| Some((from, at(from * KNOT)?))).next().unwrap();
        if from != kt {
            println!("{model:?} at {msl:.0} m can't fly level at {kt} kt and starts at {from}");
        }
        let shown = e.snapshot().unwrap();
        let s = &shown.sensors;
        e.ap = AutopilotCommand {
            enabled: true,
            heading_hold: true,
            vertical_mode: VerticalMode::Altitude,
            throttle_hold: true,
            heading: s.heading,
            altitude: s.altitude_indicated,
            airspeed: s.ias * (kt / from),
            ..Default::default()
        };
        // With the autopilot on.
        let shown = e.snapshot().unwrap();
        let overlay = (shown.autopilot, 0);
        Self {
            e,
            aircraft,
            panel: Panel::default(),
            avionics,
            shown,
            sent: vec![],
            due: VecDeque::new(),
            overlay,
            late: 0,
            rate: 2.0,
            frames: 0,
        }
    }

    /// What the simulation does with a press.
    fn ask(&mut self, press: Press) {
        self.e.ap = checked_autopilot(&press.on(self.e.ap, &self.shown)).unwrap();
    }

    fn press(&mut self, mode: Mode) {
        let asked = self.panel.courses.press(mode, self.panel.no_lines);
        self.panel.presses.extend(asked);
    }

    /// The pilot presses one of the autopilot's buttons, and the simulation has it at once.
    fn button(&mut self, press: Press) {
        let sent = self.panel.courses.pressed(press);
        self.ask(sent);
    }

    fn look(&mut self, dt: f64) -> Vec<Press> {
        let systems = self.shown.systems.as_ref().unwrap();
        let power = PanelPower::of_systems(systems, self.aircraft.systems.as_ref()).unwrap();
        let asked = self.panel.couple(&self.shown, &self.avionics, power, dt);
        self.panel.low_speed.look(&self.shown, self.panel.law);
        asked
    }

    fn step(&mut self, ticks: usize) {
        for _ in 0..ticks {
            while let Some((_, sent)) = self.due.pop_front_if(|(tick, _)| *tick <= self.e.ticks()) {
                match sent {
                    Sent::Press(press) => {
                        self.sent.push((self.e.ticks(), press));
                        self.ask(press);
                    }
                    Sent::Edit(edit) => {
                        self.e.ap = checked_autopilot(&edit.on(self.e.ap, &self.shown)).unwrap();
                    }
                }
            }
            self.shown = self.e.step().unwrap();
            assert!(!self.shown.paused, "{:?}", self.e.pause_reason);
        }
    }

    /// Looks, `dt` seconds after the last look, and sends what's asked for.
    fn look_and_send(&mut self, dt: f64) {
        let at = self.e.ticks() + self.late;
        let asked = self.look(dt);
        self.due.extend(asked.into_iter().map(|press| (at, Sent::Press(press))));
        if self.shown.sequence > self.overlay.1 + crate::dev::AUTOPILOT_SETTLE_TICKS {
            self.overlay.0 = self.shown.autopilot;
        }
    }

    /// Begins a frame, at 60 a second unless `rate` says otherwise: how many ticks are flown in it.
    fn begin(&mut self) -> usize {
        self.look_and_send(self.rate * PHYSICS_DT);
        let until = |frames: u32| (f64::from(frames) * self.rate) as usize;
        self.frames += 1;
        until(self.frames) - until(self.frames - 1)
    }

    fn frame(&mut self) {
        let ticks = self.begin();
        self.step(ticks);
    }

    /// Edits the overlay's copy, as it's laid out after the look, and sends that at once.
    fn edit(&mut self, edit: impl FnOnce(&mut AutopilotCommand)) {
        let was = self.overlay.0;
        edit(&mut self.overlay.0);
        self.overlay.1 = self.shown.sequence;
        let edit = Edit::noted(was, self.overlay.0, Some(&mut self.panel.courses));
        self.due.push_back((self.e.ticks() + self.late, Sent::Edit(edit)));
    }

    fn frame_with(&mut self, edit: impl FnOnce(&mut AutopilotCommand)) {
        let ticks = self.begin();
        self.edit(edit);
        self.step(ticks);
    }

    fn frames(&mut self, count: usize) {
        (0..count).for_each(|_| self.frame());
    }

    /// The course needle and the slope's, dots.
    fn needles(&self) -> (Option<f64>, Option<f64>) {
        let received = self.panel.receive(&self.shown, &self.avionics);
        let course = received.course.map(|course| match course {
            Course::Vor { radial, .. } => {
                NavCourse::Vor { radial_deg: radial }.needle(self.avionics.obs1_course_deg).0
            }
            Course::Localizer { dots, .. } => dots,
        });
        (course, received.slope)
    }

    fn coupling(&self) -> Option<Coupling> {
        self.panel.signals(&self.shown, &self.avionics).coupling
    }

    fn sloped(&self) -> bool {
        self.e.ap.guide.is_some_and(|guide| guide.slope.is_some())
    }
}

/// One of a flight's numbers and the most it may be.
type Read = (&'static str, f64, f64);

/// Flies `cases` side by side, prints their numbers and fails on any that are over.
fn judged<C: Copy + Sync>(cases: &[C], named: impl Fn(C) -> String, flown: impl Fn(C) -> Vec<Read> + Sync) {
    let next = AtomicUsize::new(0);
    let mut rows: Vec<(usize, Vec<Read>)> = std::thread::scope(|scope| {
        let work = || {
            let mut mine = vec![];
            while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                let i = cases.iter().position(|c| std::ptr::eq(c, case)).unwrap();
                mine.push((i, flown(*case)));
            }
            mine
        };
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        workers.into_iter().flat_map(|worker| worker.join().unwrap()).collect()
    });
    rows.sort_by_key(|(i, _)| *i);
    let mut failed = 0;
    let mut worst: Vec<Read> = vec![];
    for (i, reads) in rows {
        let over = reads.iter().any(|(_, value, most)| value.is_nan() || value > most);
        failed += usize::from(over);
        let text: Vec<_> = reads.iter().map(|(name, value, _)| format!("{name} {value:.3}")).collect();
        println!("{}: {}{}", named(cases[i]), text.join(", "), if over { "  FAILS" } else { "" });
        for (i, read) in reads.iter().enumerate() {
            match worst.get_mut(i) {
                Some(most) => (most.1, most.2) = (most.1.max(read.1), most.2.max(read.2)),
                None => worst.push(*read),
            }
        }
    }
    let text: Vec<_> =
        worst.iter().map(|(name, value, most)| format!("{name} {value:.3} of {most}")).collect();
    println!("{} flights, {failed} fail; the worst: {}", cases.len(), text.join(", "));
    assert_eq!(failed, 0);
}

/// Of the FAA's localizers with a glideslope that lead straight to a runway, by airport and runway, the
/// first and every 68th or 69th after it: the simulation's own tests fly the same.
fn twenty() -> Vec<&'static LandingAid> {
    let fits = |aid: &&LandingAid| aid.row.kind == LocalizerKind::Localizer && aid.slope.is_some();
    let mut aids: Vec<_> = stations().aids().iter().filter(fits).collect();
    aids.sort_by_key(|aid| (&aid.row.airport, &aid.row.end));
    (0..20).map(|i| aids[i * aids.len() / 20]).collect()
}

fn named(aid: &LandingAid) -> String {
    format!("{} {}", aid.row.airport, aid.row.end)
}

fn course(aid: &LandingAid) -> f64 {
    aid.course() / DEG
}

/// Tuned to `aid`, `short` of where its slope meets the ground and `right` of its course, metres, `over`
/// that ground and off its course by `turned` degrees.
fn to_land(
    model: Model,
    aid: &LandingAid,
    (short, right): (f64, f64),
    (over, turned, kt): (f64, f64, f64),
    air: Weather,
) -> Flown {
    let at = from(aid.localizer.place(), course(aid), aid.slope_along().unwrap() - short, right);
    let ground = aid.slope.as_ref().unwrap().0.elevation;
    let avionics =
        AvionicsState { nav1_active_khz: aid.row.khz, cdi_source: CdiSource::Vloc, ..Default::default() };
    let mut f = Flown::new(model, (at, ground), (ground + over, course(aid) + turned, kt), air, avionics);
    f.panel.in_use = Some((aid.row.airport.clone(), aid.row.end.clone()));
    f
}

/// How far short of where `aid`'s slope meets the ground, metres.
fn short_of(aid: &LandingAid, f: &Flown) -> f64 {
    let (latitude, longitude) = aid.localizer.place();
    let line = Guide { latitude, longitude, course: wrap360(course(aid)), slope: None };
    aid.slope_along().unwrap() - beside(&line, &f.shown.sensors).along
}

/// Every station's line is one the simulation takes, and leads where its needle does.
#[test]
fn every_station_s_line_is_its_needle_s() {
    let mut f = to_land(Model::Systems, twenty()[0], (9_000.0, 0.0), (600.0, 0.0, 90.0), Weather::default());
    let power = PanelPower { nav_com: true, ..Default::default() };
    let heard = |f: &Flown| Heard::of(&f.shown, &f.avionics, power, &f.panel.receive(&f.shown, &f.avionics));
    let mut lines = 0;
    for aid in stations().aids() {
        f.avionics.nav1_active_khz = aid.row.khz;
        f.panel.in_use = Some((aid.row.airport.clone(), aid.row.end.clone()));
        let short = 5.0 * NM;
        let at = from(aid.localizer.place(), course(aid), aid.slope_along().unwrap_or(-2_000.0) - short, 0.0);
        let ground = aid.localizer.elevation;
        let s = &mut f.shown.sensors;
        // Three degrees up from where the slope meets the ground, or would.
        let up = aid.slope.as_ref().map_or(3.0 * DEG, |(_, angle)| *angle);
        s.msl = aid.slope.as_ref().map_or(ground, |(a, _)| a.elevation) + short * up.tan();
        s.agl = s.msl - ground;
        s.location = Geodetic { altitude: s.msl, ..at };
        // Some lead to a runway from beyond another station's reach on the same frequency.
        let line = heard(&f).unwrap_or_else(|| panic!("{} isn't heard", named(aid)));
        let guide = line.guide(aid.slope.is_some());
        let ap = AutopilotCommand { guide: Some(guide), ..Default::default() };
        assert!(checked_autopilot(&ap).is_ok(), "{}: {guide:?}", named(aid));
        let (dots, slope) = f.needles();
        assert!(dots.unwrap().abs() < 0.02, "{}: {dots:?}", named(aid));
        assert!(beside(&guide, &f.shown.sensors).right.abs() < 5.0, "{}", named(aid));
        if let Some(over) = vfs_sim::guide::over_slope(&guide, &f.shown.sensors) {
            let slope = slope.unwrap_or_else(|| panic!("{}: no slope", named(aid)));
            // Two dots are about a quarter of the slope's angle: 120 m or so here.
            assert!((over + slope * 0.12 * up * short).abs() < 3.0, "{}: {over} m, {slope}", named(aid));
        }
        lines += 1;
    }
    println!("{lines} localizers' lines agree with their needles");
}

// -----------------------------------------------------------------------------------------------
// Gates 4 and 5.

#[derive(Clone, Copy)]
struct Joining {
    model: Model,
    aid: &'static LandingAid,
    kt: f64,
    /// 1 from the right of the course, −1 from the left.
    side: f64,
    /// Degrees.
    angle: f64,
    /// Knots across, from the right.
    wind: f64,
}

/// From 12 NM out and four dots off, on a heading to the course, with NAV pressed there. It's 1,000 ft over
/// the runway: over 7° up from the antenna no localizer is heard.
fn joined(c: Joining) -> Vec<Read> {
    let aid = c.aid;
    let short = 12.0 * NM;
    let aside = (short - aid.slope_along().unwrap()) * (2.0 * aid.half_width).tan();
    let air = weather(course(aid) + 90.0, c.wind, 0.0);
    let how = (1_000.0 * FOOT, -c.side * c.angle, c.kt);
    let mut f = to_land(c.model, aid, (short, c.side * aside), how, air);
    f.press(Mode::Nav);
    f.frame();
    assert_eq!(f.coupling().unwrap().course, Coupled::Armed);
    let (mut past, mut off, mut banks) = (0.0_f64, 0.0_f64, vec![]);
    loop {
        f.frame();
        assert!(f.e.ap.enabled, "it let go");
        let short = short_of(aid, &f);
        if short <= NM {
            break;
        }
        let dots = f.needles().0.expect("heard");
        past = past.max(dots * c.side);
        if short <= 5.0 * NM {
            off = off.max(dots.abs());
        }
        banks.push(f.shown.sensors.roll);
    }
    assert_eq!(f.sent.len(), 1, "{:?}", f.sent);
    let last = &banks[banks.len().saturating_sub(180 * 60)..];
    let turns = last.windows(2).filter(|w| (w[0] > 0.0) != (w[1] > 0.0)).count();
    vec![
        ("past the course, dots", past, 0.5),
        ("off it from 5 NM to 1, dots", off, 0.25),
        ("changes of bank", turns as f64, 4.0),
    ]
}

fn gate_4(model: Model, aids: &[&'static LandingAid]) {
    let mut all = vec![];
    for &aid in aids {
        for kt in [90.0, 120.0] {
            for side in [1.0, -1.0] {
                for angle in [30.0, 45.0] {
                    all.extend([0.0, 20.0].map(|wind| Joining { model, aid, kt, side, angle, wind }));
                }
            }
        }
    }
    let named = |c: Joining| {
        let side = if c.side > 0.0 { "right" } else { "left" };
        let (model, aid) = (c.model, named(c.aid));
        format!("{model:?} {aid} at {} kt, {}° from the {side}, {} kt across", c.kt, c.angle, c.wind)
    };
    judged(&all, named, joined);
}

#[test]
fn gate_4_nav_joins_a_localizer_and_keeps_it() {
    gate_4(Model::Systems, &twenty()[..1]);
}

#[test]
#[ignore = "slow, 320 flights; must pass before a change to NAV lands"]
fn gate_4_nav_joins_twenty_localizers() {
    gate_4(Model::Systems, &twenty());
}

#[test]
#[ignore = "slow, 320 flights; must pass before a change to NAV lands"]
fn gate_4_nav_joins_twenty_localizers_on_the_m7_model() {
    gate_4(Model::M7GroundWind, &twenty());
}

#[derive(Clone, Copy)]
struct Landing {
    model: Model,
    aid: &'static LandingAid,
    kt: f64,
    /// Knots across, from the right, and of gusts on top.
    wind: (f64, f64),
}

/// On the course from 9 NM out, 2,000 ft over the runway, with APR pressed there, to where it lets go.
fn landed(c: Landing) -> Vec<Read> {
    let aid = c.aid;
    let air = weather(course(aid) + 90.0, c.wind.0, c.wind.1);
    let mut f = to_land(c.model, aid, (9.0 * NM, 0.0), (2_000.0 * FOOT, 0.0, c.kt), air);
    let (held, ground) = (f.e.ap.airspeed, aid.slope.as_ref().unwrap().0.elevation);
    f.press(Mode::Approach);
    let (mut off, mut over, mut speed) = (0.0_f64, 0.0_f64, 0.0_f64);
    let height = loop {
        f.frame();
        let s = &f.shown.sensors;
        let height = s.msl - ground;
        if !f.e.ap.enabled {
            break height;
        }
        if height <= 1_000.0 * FOOT {
            let (dots, slope) = f.needles();
            off = off.max(dots.unwrap().abs());
            over = over.max(slope.unwrap().abs());
            speed = speed.max((s.ias - held).abs() / KNOT);
        }
    };
    assert_eq!(f.sent.len(), 2, "{:?}", f.sent);
    f.frame();
    assert!(f.e.ap.guide.is_none() && f.coupling().is_none(), "{:?}", f.coupling());
    let most = if c.wind.0 == 0.0 { 0.5 } else { 1.0 };
    vec![
        ("off the course, dots", off, most),
        ("off the slope, dots", over, most),
        ("off the airspeed, kt", speed, 5.0),
        // Seen a frame later at most, 2 ticks.
        ("from 200 ft as it lets go, ft", (height - LETS_GO_M).abs() / FOOT, 1.0),
    ]
}

fn gate_5(model: Model, aids: &[&'static LandingAid]) {
    let mut all = vec![];
    for &aid in aids {
        for kt in [90.0, 120.0] {
            all.extend([(0.0, 0.0), (20.0, 8.0)].map(|wind| Landing { model, aid, kt, wind }));
        }
    }
    let named = |c: Landing| {
        let ((wind, gusts), aid) = (c.wind, named(c.aid));
        format!("{:?} {aid} at {} kt, {wind} kt across gusting {gusts} more", c.model, c.kt)
    };
    judged(&all, named, landed);
}

/// How far off the airspeed is in the same air with APR never pressed: on the runway's heading, and down at the
/// slope's angle from where the approach goes down, by the vertical speed hold.
fn unguided(c: Landing) -> Vec<Read> {
    let aid = c.aid;
    let air = weather(course(aid) + 90.0, c.wind.0, c.wind.1);
    let mut f = to_land(c.model, aid, (9.0 * NM, 0.0), (2_000.0 * FOOT, 0.0, c.kt), air);
    let (held, (antenna, angle)) = (f.e.ap.airspeed, aid.slope.as_ref().unwrap());
    let mut speed = 0.0_f64;
    loop {
        f.frame();
        assert!(f.e.ap.enabled && f.sent.is_empty(), "{:?}", f.sent);
        let s = &f.shown.sensors;
        let height = s.msl - antenna.elevation;
        if height <= LETS_GO_M {
            return vec![("off the airspeed, kt", speed, f64::INFINITY)];
        }
        if height <= 1_000.0 * FOOT {
            speed = speed.max((s.ias - held).abs() / KNOT);
        }
        if f.e.ap.vertical_mode == VerticalMode::Altitude && f.needles().1.is_some_and(|dots| dots <= 0.0) {
            f.e.ap.vertical_mode = VerticalMode::VerticalSpeed;
            f.e.ap.vertical_speed = -s.ground_speed * angle.tan();
        }
    }
}

/// Reported beside gate 5, and not judged: all of its gusty flights on the newer wind.
#[test]
#[ignore = "a measurement, 40 flights"]
fn the_airspeed_is_held_as_well_with_no_guide() {
    let mut all = vec![];
    for aid in twenty() {
        all.extend([90.0, 120.0].map(|kt| Landing {
            model: Model::M7GroundWind,
            aid,
            kt,
            wind: (20.0, 8.0),
        }));
    }
    judged(&all, |c| format!("{} at {} kt, no guide", named(c.aid), c.kt), unguided);
}

#[test]
fn gate_5_apr_flies_an_approach_to_200_ft() {
    gate_5(Model::Systems, &twenty()[..1]);
}

#[test]
#[ignore = "slow, 80 flights; must pass before a change to APR lands"]
fn gate_5_apr_flies_twenty_approaches_to_200_ft() {
    gate_5(Model::Systems, &twenty());
}

#[test]
#[ignore = "slow, 80 flights; in gusts the airspeed hold is known to miss its 5 kt here (the note's As run)"]
fn gate_5_apr_flies_twenty_approaches_to_200_ft_on_the_m7_model() {
    gate_5(Model::M7GroundWind, &twenty());
}

/// What the plan asks to be told and doesn't judge: down the slope at 90 kt, and at 1,000 ft the airspeed is
/// let go and the throttle closed. Every change of what's lit is printed, and where it ends.
#[test]
#[ignore = "a measurement"]
fn an_approach_with_too_little_power_is_reported() {
    let aid = twenty()[0];
    let ground = aid.slope.as_ref().unwrap().0.elevation;
    for model in MODELS {
        let mut f = to_land(model, aid, (6.0 * NM, 0.0), (1_600.0 * FOOT, 0.0, 90.0), Weather::default());
        f.press(Mode::Approach);
        while !f.sloped() {
            f.frame();
        }
        let guide = f.e.ap.guide.unwrap();
        let told = |f: &Flown, what: &str| {
            let s = &f.shown.sensors;
            println!(
                "{model:?}, {what}: {:.0} ft over the runway, {:.0} ft from the slope, {:.2} NM short of where \
                 that meets the ground, {:.1} kt, {:.0} ft/min; AP {}, lit {:?}",
                (s.msl - ground) / FOOT,
                vfs_sim::guide::over_slope(&guide, s).unwrap() / FOOT,
                short_of(aid, f) / NM,
                s.ias / KNOT,
                s.vertical_speed / FOOT * 60.0,
                f.e.ap.enabled,
                f.coupling(),
            );
        };
        while f.shown.sensors.msl - ground > 1_000.0 * FOOT {
            f.frame();
        }
        told(&f, "the throttle closed");
        f.e.ap.throttle_hold = false;
        f.e.controls.throttle = 0.0;
        // Whether it flashes on or off is no change.
        let lit = |f: &Flown| {
            f.coupling()
                .map(|c| (matches!(c.course, Coupled::Lost { .. }), matches!(c.slope, Some(Coupled::On))))
        };
        let (mut slowest, mut was) = ((f64::MAX, 0.0), lit(&f));
        while f.e.ap.enabled && f.shown.sensors.msl - ground > 100.0 * FOOT {
            f.frame();
            let s = &f.shown.sensors;
            if s.ias / KNOT < slowest.0 {
                slowest = (s.ias / KNOT, (s.msl - ground) / FOOT);
            }
            if lit(&f) != was {
                was = lit(&f);
                told(&f, "a change");
            }
        }
        told(&f, "the end");
        println!("{model:?}: {:.1} kt the slowest, {:.0} ft over the runway", slowest.0, slowest.1);
    }
}

// -----------------------------------------------------------------------------------------------
// Gate 6.

/// 6 NM out and 1,000 ft over the slope, level or coming down at 900 ft a minute, with APR on: it stays
/// armed and goes on as it was, until it's under the slope and meets it from there.
#[test]
fn gate_6_from_above_it_stays_armed_and_doesn_t_dive() {
    let aid = twenty()[0];
    let angle = aid.slope.as_ref().unwrap().1;
    for model in MODELS {
        for down in [false, true] {
            let over = 6.0 * NM * angle.tan() + 1_000.0 * FOOT;
            let mut f = to_land(model, aid, (6.0 * NM, 0.0), (over, 0.0, 90.0), Weather::default());
            f.press(Mode::Approach);
            if down {
                f.button(Press::VerticalSpeed);
                f.ask(Press::Climb(-9));
            }
            let (mut fastest, mut under, mut captured) = (0.0_f64, false, None);
            loop {
                f.frame();
                // Until it lets go on the slope, or goes over the top of the localizer's signal.
                if !f.e.ap.enabled || f.needles().0.is_none() {
                    break;
                }
                fastest = fastest.max(-f.shown.sensors.vertical_speed / FOOT * 60.0);
                let slope = f.needles().1;
                if f.sloped() {
                    captured.get_or_insert(under);
                } else {
                    let shown = f.coupling().unwrap();
                    assert_eq!((shown.course, shown.slope), (Coupled::On, Some(Coupled::Armed)));
                }
                if down && !under && slope.is_some_and(|dots| dots > 0.5) {
                    under = true;
                    // Level again, so that the slope comes down to it.
                    f.button(Press::Altitude);
                }
            }
            println!("{model:?}, coming down {down}: {fastest:.0} ft/min at the most, captured {captured:?}");
            assert!(fastest <= 1_500.0);
            assert_eq!(captured, down.then_some(true));
        }
    }
}

// -----------------------------------------------------------------------------------------------
// Gate 7.

#[derive(Clone, Copy)]
struct Over {
    model: Model,
    station: &'static StationRow,
    course: f64,
    wind: f64,
}

/// NAV from 10 NM out on a VOR's course, 3,000 ft over it, across it and 20 NM out.
fn over_a_vor(c: Over) -> Vec<Read> {
    let place = place_of(c.station);
    let elevation = f64::from(c.station.elevation.unwrap_or(0)) / 10.0;
    let north = f64::from(c.station.variation.unwrap_or(0)) / 100.0;
    let course = c.course + north;
    let at = from((place.lat, place.lon), course, -10.0 * NM, 0.0);
    let avionics = AvionicsState {
        nav1_active_khz: c.station.khz,
        cdi_source: CdiSource::Vloc,
        obs1_course_deg: c.course,
        ..Default::default()
    };
    let air = weather(course + 90.0, c.wind, 0.0);
    let how = (elevation + 3_000.0 * FOOT, course, 100.0);
    let mut f = Flown::new(c.model, (at, elevation), how, air, avionics);
    f.press(Mode::Nav);
    let (mut off, mut bank, mut cone) = (0.0_f64, 0.0_f64, 0);
    loop {
        f.frame();
        assert!(f.e.ap.guide.is_some(), "the line went, {:.0} frames into the cone", cone);
        let gone = distance_bearing(place, f.shown.sensors.location)[0];
        match f.needles().0 {
            Some(_) if cone > 0 && gone >= 20.0 * NM => break,
            Some(dots) => off = off.max(dots.abs()),
            None => {
                cone += 1;
                bank = bank.max((f.shown.sensors.roll / DEG).abs());
                assert_eq!(f.coupling().unwrap().course, Coupled::On);
            }
        }
    }
    assert!(cone > 60, "no cone");
    vec![("off the course, dots", off, 0.5), ("bank in the cone, °", bank, 10.0)]
}

fn gate_7(count: usize) {
    let vors: Vec<_> = stations().all().iter().filter(|s| s.faa && s.vor.is_some()).collect();
    let mut all = vec![];
    for i in 0..count {
        let (station, course) = (vors[i * vors.len() / count], 10.0 + 73.0 * i as f64);
        for model in MODELS {
            all.extend([0.0, 20.0].map(|wind| Over { model, station, course: wrap360(course), wind }));
        }
    }
    let named =
        |c: Over| format!("{:?} {} on {:.0}°, {} kt across", c.model, c.station.ident, c.course, c.wind);
    judged(&all, named, over_a_vor);
}

#[test]
fn gate_7_nav_follows_a_vor_in_over_it_and_out() {
    gate_7(1);
}

#[test]
#[ignore = "slow; must pass before a change to NAV lands"]
fn gate_7_nav_follows_eight_vors_in_over_them_and_out() {
    gate_7(8);
}

// -----------------------------------------------------------------------------------------------
// Gate 8.

/// By the GPS's needle, to a place 60 NM off in 20 kt across.
#[test]
#[ignore = "slow; must pass before a change to NAV lands"]
fn gate_8_nav_flies_direct_to_a_place_60_nm_off() {
    let start = Geodetic { lat: 60.0 * DEG, lon: 10.0 * DEG, altitude: 0.0 };
    let cases: Vec<_> =
        MODELS.into_iter().flat_map(|model| [20.0, 95.0, 275.0].map(|course| (model, course))).collect();
    let named = |(model, course): (Model, f64)| format!("{model:?} on {course}°");
    judged(&cases, named, |(model, course)| {
        let to = from((start.lat, start.lon), course, 60.0 * NM, 0.0);
        let direct = DirectTo { ident: "FIX".to_owned(), from: start, to, airport: false };
        let avionics =
            AvionicsState { direct: Some(direct.clone()), cdi_source: CdiSource::Gps, ..Default::default() };
        let air = weather(course + 90.0, 20.0, 0.0);
        let mut f = Flown::new(model, (start, 0.0), (1_000.0, course, 100.0), air, avionics);
        f.press(Mode::Nav);
        let mut off = 0.0_f64;
        loop {
            f.frame();
            let leg = direct.leg(f.shown.sensors.location);
            if !leg.ahead {
                break;
            }
            if distance_bearing(start, f.shown.sensors.location)[0] > 5.0 * NM {
                // Two dots are 5 NM.
                off = off.max((leg.dots * 2.5).abs());
            }
        }
        assert_eq!(f.sent.len(), 1, "{:?}", f.sent);
        vec![("off the way, NM", off, 0.1)]
    });
}

// -----------------------------------------------------------------------------------------------
// Gate 9.

#[derive(Clone, Copy, Debug)]
enum Cut {
    Breaker,
    Master,
    Range,
}

/// Joining a VOR's radial going out, from two dots off less a hair, `gone` metres from it; the signal is
/// cut at the frame `at`. Gives the most bank there was before any cut, its frame and how far out it was.
fn turning(model: Model, gone: f64, cut: Option<(Cut, usize)>) -> (Flown, [f64; 3]) {
    let vor = stations().all().iter().find(|s| s.faa && s.vor == Some(Volume::Terminal)).unwrap();
    let (place, north) = (place_of(vor), f64::from(vor.variation.unwrap_or(0)) / 100.0);
    let elevation = f64::from(vor.elevation.unwrap_or(0)) / 10.0;
    let course = 60.0;
    let aside = 9.8 * DEG;
    let at = from((place.lat, place.lon), course + north, gone * aside.cos(), gone * aside.sin());
    let avionics = AvionicsState {
        nav1_active_khz: vor.khz,
        cdi_source: CdiSource::Vloc,
        obs1_course_deg: course,
        ..Default::default()
    };
    let how = (elevation + 3_000.0 * FOOT, course + north, 100.0);
    let mut f = Flown::new(model, (at, elevation), how, Weather::default(), avionics);
    f.press(Mode::Nav);
    // By the Earth's own shape: on a sphere it's tens of metres off out here.
    let line = Guide { latitude: place.lat, longitude: place.lon, course: course + north, slope: None };
    let out = |f: &Flown| {
        let at = beside(&line, &f.shown.sensors);
        at.along.hypot(at.right)
    };
    let mut most = [0.0; 3];
    for frame in 0..60 * 20 {
        if let Some((cut, at)) = cut
            && frame == at
        {
            let definition = f.aircraft.systems.as_ref().unwrap();
            let slot = |id| definition.electrical.circuits.iter().find(|c| c.id == id).unwrap().slot;
            let electrical = &mut f.e.controls.systems.as_mut().unwrap().electrical;
            match cut {
                Cut::Breaker => electrical.breakers_closed &= !(1 << slot("nav_com1")),
                Cut::Master => (electrical.master_battery, electrical.master_alternator) = (false, false),
                Cut::Range => {}
            }
            return (f, most);
        }
        f.frame();
        let bank = f.shown.sensors.roll.abs() / DEG;
        if bank > most[0] {
            most = [bank, frame as f64, out(&f)];
        }
    }
    (f, most)
}

#[test]
fn gate_9_a_flag_takes_the_line_away_at_once() {
    const REACH: f64 = 25.0 * NM;
    for model in MODELS {
        let whole = turning(model, 20.0 * NM, None).1;
        let worst = whole[1] as usize + 1;
        for cut in [Cut::Breaker, Cut::Master, Cut::Range] {
            // As far out as takes it over the edge of the station's reach just after it's banked the most.
            let edge = REACH - (whole[2] - 20.0 * NM) - 30.0;
            let gone = if matches!(cut, Cut::Range) { edge } else { 20.0 * NM };
            let (mut f, _) = turning(model, gone, Some((cut, worst)));
            // The breaker and the master are off from the next tick. Out of range, when the needle goes.
            let mut from = (!matches!(cut, Cut::Range)).then_some(f.e.ticks());
            assert!(f.e.ap.guide.is_some(), "{model:?} {cut:?}");
            let mut started = f.shown.sensors.roll.abs() / DEG;
            let (mut took, mut bank, mut flashed) = (None, 0.0_f64, [false; 2]);
            for _ in 0..60 * 10 {
                if from.is_none() && f.needles().0.is_none() {
                    (from, started) = (Some(f.e.ticks()), f.shown.sensors.roll.abs() / DEG);
                }
                f.frame();
                if f.e.ap.guide.is_none() {
                    let from = from.expect("the line went before the needle");
                    took.get_or_insert(f64::from(f.e.ticks() - from) * PHYSICS_DT);
                }
                bank = bank.max(f.shown.sensors.roll.abs() / DEG);
                if let Some(Coupling { course: Coupled::Lost { lit }, .. }) = f.coupling() {
                    flashed[usize::from(lit)] = true;
                }
            }
            let took = took.expect("the line stands");
            println!(
                "{model:?} {cut:?}: banked {started:.1}°, the line gone in {took:.3} s, {bank:.1}° after, \
                 AP {}, flashed {flashed:?}",
                f.e.ap.enabled
            );
            assert!(took <= 0.5 && bank < 30.0 && started > 20.0);
            // Without power the autopilot is off too, and so is its display.
            let master = matches!(cut, Cut::Master);
            assert_eq!((f.e.ap.enabled, flashed), (!master, [!master; 2]));
            assert!(f.coupling().is_none(), "it stops flashing: {:?}", f.coupling());
        }
    }
}

// -----------------------------------------------------------------------------------------------
// Gates 2 and 10.

/// NAV on a VOR, the localizer tuned instead, APR down the slope, and the breaker pulled at 500 ft.
/// `frames` gives the ticks of each frame, and `sent` what's asked for at which tick instead of what the
/// panel asks.
fn a_whole_flight(
    model: Model,
    ticks_of: impl Fn(usize) -> usize,
    sent: Option<&[(u32, Press)]>,
) -> (Flown, Recording, Vec<Geodetic>) {
    let aid = twenty()[0];
    let ground = aid.slope.as_ref().unwrap().0.elevation;
    let air = weather(course(aid) + 90.0, 20.0, 8.0);
    let mut f = to_land(model, aid, (10.0 * NM, 1_500.0), (1_800.0 * FOOT, -30.0, 90.0), air);
    // The nearest VOR's course that leads through here.
    let here = f.shown.sensors.location;
    let vor = nearest_vors(here)[0].unwrap();
    let north = f64::from(vor.variation.unwrap_or(0)) / 100.0;
    f.avionics.nav1_active_khz = vor.khz;
    f.avionics.obs1_course_deg = wrap360(distance_bearing(here, place_of(vor))[1] / DEG - north + 3.0);
    let (mut frame, mut next, mut track) = (0, 0, vec![]);
    let (mut pressed, mut tuned, mut pulled) = ([false; 2], false, false);
    while f.e.ticks() < 120 * 500 {
        let t = f64::from(f.e.ticks()) * PHYSICS_DT;
        if t >= 5.0 && !std::mem::replace(&mut pressed[0], true) {
            f.press(Mode::Nav);
        }
        if t >= 20.0 && !std::mem::replace(&mut tuned, true) {
            f.avionics.nav1_active_khz = aid.row.khz;
            // As the pilot turns back to the localizer.
            f.panel.presses.push(Press::TurnBug(0.0));
        }
        if t >= 40.0 && !std::mem::replace(&mut pressed[1], true) {
            f.press(Mode::Approach);
        }
        let ticks = ticks_of(frame);
        f.look_and_send(ticks as f64 * PHYSICS_DT);
        if sent.is_some() {
            f.due.clear();
        }
        for _ in 0..ticks {
            if let Some(sent) = sent {
                while let Some((_, press)) = sent.get(next).filter(|(tick, _)| *tick <= f.e.ticks()) {
                    f.ask(*press);
                    next += 1;
                }
            }
            if !pulled && f.shown.sensors.msl - ground < 500.0 * FOOT {
                pulled = true;
                let definition = f.aircraft.systems.as_ref().unwrap();
                let slot = definition.electrical.circuits.iter().find(|c| c.id == "nav_com1").unwrap().slot;
                let electrical = &mut f.e.controls.systems.as_mut().unwrap().electrical;
                electrical.breakers_closed &= !(1 << slot);
            }
            f.step(1);
            if f.e.ticks().is_multiple_of(120) {
                track.push(f.shown.sensors.location);
            }
        }
        frame += 1;
        if pulled && f.shown.sensors.msl - ground < 300.0 * FOOT {
            break;
        }
    }
    let recording = f.e.recording().unwrap();
    (f, recording, track)
}

#[test]
fn gate_2_a_flight_with_nav_apr_a_retune_and_a_flag_replays() {
    for model in MODELS {
        let (f, recording, _) = a_whole_flight(model, |_| 2, None);
        let asked: Vec<_> = f.sent.iter().map(|(tick, press)| (tick / 120, *press)).collect();
        let follows = |slope: bool| {
            let is = |press: &Press| matches!(press, Press::Follow(guide) if guide.slope.is_some() == slope);
            f.sent.iter().filter(|(_, press)| is(press)).count()
        };
        // The VOR's line and the localizer's, the slope, and the line taken away for the retune and the flag.
        let left = f.sent.iter().filter(|(_, press)| *press == Press::Leave).count();
        assert_eq!((follows(false), follows(true), left), (2, 1, 2), "{asked:?}");
        let inputs = recording.body.events.len();
        println!("{model:?}: {inputs} inputs over {} s", recording.header.ticks / 120);
        assert!(inputs <= 20, "{inputs}");
        let bytes = recording.to_bytes().unwrap();
        let decoded = Recording::from_bytes(&bytes, &f.aircraft).unwrap();
        assert_eq!(decoded, recording);
        assert_eq!(decoded.to_bytes().unwrap(), bytes);
        for _ in 0..2 {
            let mut again = to_land(
                model,
                twenty()[0],
                (10.0 * NM, 1_500.0),
                (1_800.0 * FOOT, -30.0, 90.0),
                Weather::default(),
            );
            let mut session = again.e.begin_replay(decoded.clone()).unwrap();
            while !matches!(session.advance(&mut again.e, 1_200).unwrap(), ReplayProgress::Complete(_)) {}
            assert_eq!(format!("{:?}", again.e.state), format!("{:?}", f.e.state), "{model:?}");
        }
    }
}

/// The inputs on the same ticks give the same path to the bit, however often the window looks. On
/// each rate's own ticks, how far apart the paths come is printed and not judged.
#[test]
fn gate_10_the_frame_rate_doesn_t_change_the_path() {
    let (flown, _, track) = a_whole_flight(Model::Systems, |_| 2, None);
    /// How many ticks a frame has.
    type Ticks = fn(usize) -> usize;
    let rates: [(&str, Ticks); 2] = [("20", |_| 6), ("144", |i| (i + 1) * 120 / 144 - i * 120 / 144)];
    for (name, ticks_of) in rates {
        let (.., same) = a_whole_flight(Model::Systems, ticks_of, Some(&flown.sent));
        let bits = |track: &[Geodetic]| -> Vec<_> {
            track.iter().map(|at| [at.lat, at.lon, at.altitude].map(f64::to_bits)).collect()
        };
        // The last frames end on different ticks, a second's place more or less.
        let shared = same.len().min(track.len());
        assert!(same.len().abs_diff(track.len()) <= 1 && shared > 300, "{shared}");
        assert_eq!(bits(&same)[..shared], bits(&track)[..shared], "{name} frames a second");
        let (own, _, there) = a_whole_flight(Model::Systems, ticks_of, None);
        let apart =
            |(a, b): (&Geodetic, &Geodetic)| distance_bearing(*a, *b)[0].hypot(a.altitude - b.altitude);
        let most = there.iter().zip(&track).map(apart).fold(0.0, f64::max);
        println!("{name} frames a second: {} asked, at the most {most:.2} m from 60's path", own.sent.len());
    }
}

// -----------------------------------------------------------------------------------------------
// The buttons.

/// Whatever else is chosen takes the place of the line, and AP off ends it.
#[test]
fn another_mode_takes_the_line_s_place() {
    let aid = twenty()[0];
    let on_course = |mode| {
        let mut f =
            to_land(Model::Systems, aid, (4.0 * NM, 0.0), (900.0 * FOOT, 0.0, 90.0), Weather::default());
        f.press(mode);
        for _ in 0..60 {
            f.frame();
        }
        assert!(f.e.ap.guide.is_some() && !f.e.ap.heading_hold);
        f
    };
    let after = |f: &mut Flown, press: Press| {
        f.button(press);
        for _ in 0..10 {
            f.frame();
        }
        (f.e.ap, f.coupling())
    };
    let (ap, shown) = after(&mut on_course(Mode::Nav), Press::Heading);
    assert!(ap.heading_hold && ap.guide.is_none() && shown.is_none(), "{ap:?} {shown:?}");
    let (ap, shown) = after(&mut on_course(Mode::Nav), Press::Off);
    assert!(!ap.enabled && ap.guide.is_none() && shown.is_none(), "{ap:?} {shown:?}");
    // The altitude held goes on being held on the course.
    let (ap, shown) = after(&mut on_course(Mode::Nav), Press::Select { clicks: 1, step: 100.0 * FOOT });
    assert!(ap.guide.is_some() && ap.vertical_mode == VerticalMode::Altitude, "{ap:?} {shown:?}");
    // Pressed again it's off, with the heading it has held.
    let mut f = on_course(Mode::Nav);
    f.press(Mode::Nav);
    f.frames(2);
    let ap = f.e.ap;
    assert!(ap.heading_hold && ap.guide.is_none() && f.coupling().is_none(), "{ap:?}");
    assert!((ap.heading - f.shown.sensors.heading).abs() < 1.0);

    // Down the slope, then level: the course is still followed, as NAV.
    let down = || {
        let mut f = on_course(Mode::Approach);
        while !f.sloped() {
            f.frame();
        }
        for _ in 0..60 * 20 {
            f.frame();
        }
        f
    };
    let on = |approach, slope| Some(Coupling { approach, course: Coupled::On, slope });
    let mut f = down();
    assert_eq!(f.coupling(), on(true, Some(Coupled::On)));
    let (ap, shown) = after(&mut f, Press::Altitude);
    assert!(ap.vertical_mode == VerticalMode::Altitude && !f.sloped() && ap.guide.is_some(), "{ap:?}");
    assert_eq!(shown, on(false, None));
    // On a heading instead, it goes on down as it was.
    let (ap, shown) = after(&mut down(), Press::Heading);
    assert!(ap.guide.is_none() && shown.is_none() && ap.vertical_speed < -1.0, "{ap:?} {shown:?}");
    assert_eq!(ap.vertical_mode, VerticalMode::VerticalSpeed);
    // NAV in place of APR keeps the course and leaves the slope.
    let mut f = down();
    f.press(Mode::Nav);
    f.frame();
    assert!(!f.sloped() && f.e.ap.guide.is_some() && f.e.ap.vertical_speed < -1.0, "{:?}", f.e.ap);
}

/// APR takes no VOR, NAV no localizer from behind it, and neither anything on a flight that takes no
/// lines, a replay's end included.
#[test]
fn some_lines_aren_t_taken() {
    let aid = twenty()[0];
    let calm = Weather::default();
    // Past the localizer's antenna, going on.
    let mut f = to_land(Model::Systems, aid, (-6_000.0, 0.0), (600.0, 0.0, 90.0), calm);
    f.press(Mode::Nav);
    for _ in 0..60 {
        f.frame();
    }
    assert!(f.e.ap.guide.is_none() && f.sent.is_empty());

    let mut f = to_land(Model::Systems, aid, (9.0 * NM, 0.0), (600.0, 0.0, 90.0), calm);
    let here = f.shown.sensors.location;
    let vor = nearest_vors(here)[0].unwrap();
    let north = f64::from(vor.variation.unwrap_or(0)) / 100.0;
    f.avionics.nav1_active_khz = vor.khz;
    f.avionics.obs1_course_deg = wrap360(distance_bearing(here, place_of(vor))[1] / DEG - north);
    f.press(Mode::Approach);
    f.frame();
    assert!(f.sent.is_empty() && f.needles().0.unwrap().abs() < 0.5);
    assert_eq!(f.coupling().unwrap().course, Coupled::Armed);
    // It waits for a localizer, and takes the one tuned.
    f.avionics.nav1_active_khz = aid.row.khz;
    f.frames(2);
    assert!(f.e.ap.guide.is_some());

    // A replay's line has no radio behind it once the pilot has the airplane.
    f.panel.courses = Courses::default();
    f.panel.no_lines = Some("it's a replay");
    f.frame();
    assert!(f.e.ap.guide.is_some() && f.sent.len() == 1);
    f.panel.no_lines = None;
    f.frames(2);
    assert!(f.e.ap.guide.is_none() && f.e.ap.heading_hold);
    assert!(matches!(f.coupling().unwrap().course, Coupled::Lost { .. }));

    let why = "not on this altitude hold yet";
    let mut courses = Courses::default();
    assert_eq!(courses.press(Mode::Nav, Some(why)), None);
    assert_eq!(courses.says(Mode::Nav, &f.e.ap), format!("refused, {why}"));
    assert!(matches!(courses.shown(&f.e.ap).unwrap().course, Coupled::Lost { lit: true }));
}
