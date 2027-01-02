//! What the cockpit's panel hears and points by, joined from the world for `vfs-avionics`
//! (docs/design/m8-radio-navigation.md), and the mouse on its knobs. The simulation, its autopilot
//! and its recordings fly by true north; only what a pilot reads by a compass is magnetic.

use vfs_audio::radio::ident;
use vfs_audio::{Beacon, Radio};
use vfs_avionics::knobs::WITHOUT_EFFECT;
use vfs_avionics::{
    AvionicsState, CdiSource, CockpitAvionicsAtlas, DirectTo, InstrumentReadings, Knob, NavAirport,
    NavCourse, NavRunway, NavSignal, PanelPower, Signals,
};
use vfs_core::geodesy::{Geodetic, distance_bearing};
use vfs_core::math::{DEG, wrap360};
use vfs_core::systems::SystemsDefinition;
use vfs_core::types::{AutopilotCommand, SensorFrame, SimulationSnapshot};
use vfs_model::Interaction;
use vfs_sim::autopilot::Law;
use vfs_ui::AirportChoice;
use vfs_world::airports::Airport;
use vfs_world::catalogue::{catalogue, same_end, table::Kind};
use vfs_world::magnetic::{Field, MagneticModel};
use vfs_world::radio::{Course, InUse, Place, Reception};
use vfs_world::stations::{LandingAid, stations, table::Marker, table::StationRow};

use crate::autopilot::{Control, Press, Watch};
use crate::cockpit::Cockpit;
use crate::course::{Courses, Heard, Mode};
use crate::low_speed::{self, LowSpeed};
use crate::places;

const NM: f64 = 1_852.0;
/// The years the bundled model is good for. Any other date is given the nearest of them.
const MODEL_YEARS: [f64; 2] = [2025.0, 2030.0];
/// How many airports the GPS's map shows, and how far the aircraft goes before they're looked up
/// again, NM.
const MAP_AIRPORTS: usize = 12;
const LOOK_AGAIN_NM: f64 = 2.0;
/// How far a drag turns a knob by one click, pixels, and through one named position.
const CLICK_PX: f64 = 10.0;
const POSITION_PX: f64 = 40.0;
/// How much finer a click is with Shift held, where the map doesn't say.
const FINE: f64 = 0.2;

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

/// What the app keeps for the panel: the flight it's for, and the control the mouse holds.
#[derive(Default)]
pub struct Panel {
    /// The flight's airport, by its ident in the catalogue, and its runway end.
    in_use: Option<(String, String)>,
    held: Option<Held>,
    /// The marker beacon the aircraft is over.
    marker: Option<Marker>,
    /// Where the map's airports were last looked up from.
    looked_from: Option<Geodetic>,
    /// What the autopilot's controls have asked for and isn't sent yet.
    presses: Vec<Press>,
    watch: Watch,
    /// NAV and APR, and why the flight takes no line, if it doesn't.
    courses: Courses,
    no_lines: Option<&'static str>,
    /// The LOW SPD sign, and the autopilot's law that the flight is on.
    low_speed: LowSpeed,
    law: Law,
}

/// Whose a control of the panel's is.
#[derive(Clone, Copy)]
enum Part {
    Avionics(Knob),
    Autopilot(Control),
}

struct Held {
    part_of: Part,
    interaction: Interaction,
    cursor: (f64, f64),
    /// Part of a click dragged so far.
    part: f64,
}

/// What pressing a control in the cockpit did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// It isn't the panel's.
    Elsewhere,
    Panel,
    /// The GPS's direct-to button, for which a place has to be asked.
    DirectTo,
}

fn knob(interaction: &Interaction) -> Option<Knob> {
    Knob::of(&interaction.channel, interaction.input_mode.as_deref())
}

/// Whether `interaction` is on the panel, though it may do nothing.
fn on_panel(interaction: &Interaction) -> bool {
    knob(interaction).is_some() || WITHOUT_EFFECT.contains(&interaction.channel.as_str())
}

/// What a click of `interaction`'s knob is worth, in its units.
fn step(interaction: &Interaction, fine: bool) -> f64 {
    let step = interaction.step.unwrap_or(1.0);
    if fine { interaction.fine_step.unwrap_or(step * FINE) } else { step }
}

/// Where the aircraft in `snapshot` is, for a receiver.
fn place(snapshot: &SimulationSnapshot) -> Place {
    let s = &snapshot.sensors;
    Place { lat: s.location.lat, lon: s.location.lon, altitude: s.msl, ground: s.msl - s.agl.max(0.0) }
}

/// What the radios say, with `readings` on the panel and its audio buttons as `avionics` has them.
fn sound(readings: &InstrumentReadings, avionics: &AvionicsState, marker: Option<Marker>) -> Radio {
    let mut radio = Radio::default();
    if avionics.audio_nav1_id {
        radio.station = readings.nav_ident.as_deref().map_or(radio.station, ident);
        radio.dme = readings.dme.as_ref().map_or(radio.dme, |(station, _)| ident(station));
    }
    if avionics.audio_mkr && readings.power.nav_com {
        radio.beacon = marker.and_then(|marker| match marker {
            Marker::Outer => Some(Beacon::Outer),
            Marker::Middle => Some(Beacon::Middle),
            Marker::Inner => Some(Beacon::Inner),
            // The FAA lists none, and its tone has no source.
            Marker::BackCourse => None,
        });
    }
    radio
}

impl Panel {
    /// What NAV 1 picks up in `snapshot`, tuned as `avionics` is.
    fn receive(&self, snapshot: &SimulationSnapshot, avionics: &AvionicsState) -> Reception<'static> {
        let wind = snapshot
            .context
            .as_ref()
            .map_or((0.0, 0.0), |context| (context.weather.wind_direction * DEG, context.weather.wind_speed));
        let runway = self.in_use.as_ref().map(|(airport, end)| (airport.as_str(), end.as_str()));
        stations().receive(avionics.nav1_active_khz, &place(snapshot), &InUse { runway, wind })
    }

    /// Looks at NAV and APR, whichever view is shown: everything asked of the autopilot since the last look,
    /// for the simulation. Kept for the next frame, it could be a long time old by then.
    fn couple(
        &mut self,
        snapshot: &SimulationSnapshot,
        avionics: &AvionicsState,
        power: PanelPower,
        dt: f64,
    ) -> Vec<Press> {
        let heard = Heard::of(snapshot, avionics, power, &self.receive(snapshot, avionics));
        self.presses.extend(self.courses.look(snapshot, heard, self.no_lines, dt));
        std::mem::take(&mut self.presses)
    }

    /// What the panel has to go by in `snapshot`, tuned as `avionics` is.
    pub fn signals(&self, snapshot: &SimulationSnapshot, avionics: &AvionicsState) -> Signals {
        let s = &snapshot.sensors;
        let field = field(s.location, s.utc);
        let heard = self.receive(snapshot, avionics);
        Signals {
            variation_deg: field.declination() / DEG,
            field_nt: field.horizontal(),
            nav1: NavSignal {
                course: heard.course.map(|course| match course {
                    Course::Vor { radial, .. } => NavCourse::Vor { radial_deg: radial },
                    Course::Localizer { dots, .. } => NavCourse::Localizer { dots },
                }),
                ident: heard.course.map(|course| course.ident().to_owned()),
                slope_dots: heard.slope,
                dme: heard.distance.map(|dme| (dme.ident.to_owned(), dme.metres / NM)),
            },
            autopilot_off: None,
            coupling: self.courses.shown(&snapshot.autopilot),
            low_speed: self.low_speed.lit(),
        }
    }

    /// Sets the panel for a flight from `airport`'s `runway`, as a pilot would leave it: the
    /// altimeter to the reported pressure, NAV 1 on the runway's localizer or else the nearest
    /// VOR, and the GPS direct to the airport. The gyro is set to the compass as it first steps.
    pub fn start(
        &mut self,
        airport: &Airport,
        runway: &str,
        snapshot: &SimulationSnapshot,
    ) -> (AvionicsState, NavRunway) {
        let here = snapshot.sensors.location;
        let ident = catalogue().by_exact_code(&airport.icao).map(|entry| entry.row().ident.clone());
        *self = Self::default();
        let mut avionics = AvionicsState::default();
        if let Some(context) = &snapshot.context {
            avionics.altimeter_qnh_hpa = context.weather.qnh.clamp(948.0, 1050.0);
        }
        let [nearest, next] = nearest_vors(here);
        let aid = ident.as_deref().and_then(|ident| localizer(ident, runway));
        if let Some(aid) = aid {
            let lands = Geodetic { lat: airport.lat, lon: airport.lon, altitude: airport.elevation };
            let variation = field(lands, snapshot.sensors.utc).declination() / DEG;
            avionics.obs1_course_deg = wrap360((aid.course() / DEG - variation).round());
            avionics.nav1_active_khz = aid.row.khz;
            avionics.cdi_source = CdiSource::Vloc;
            if let Some(vor) = nearest {
                avionics.nav1_stby_khz = vor.khz;
            }
        } else if let Some(vor) = nearest {
            // The course to it, by its own north.
            let to = distance_bearing(place_of(vor), here)[1] / DEG + 180.0;
            avionics.obs1_course_deg = wrap360((to - f64::from(vor.variation.unwrap_or(0)) / 100.0).round());
            avionics.nav1_active_khz = vor.khz;
            if let Some(next) = next {
                avionics.nav1_stby_khz = next.khz;
            }
        }
        avionics.direct = Some(DirectTo {
            ident: airport.icao.clone(),
            from: here,
            to: Geodetic { lat: airport.lat, lon: airport.lon, altitude: airport.elevation },
            airport: true,
        });
        let end = airport.runways.iter().find(|r| r.id == runway).or_else(|| airport.runways.first());
        let drawn = end.map_or_else(NavRunway::default, |r| NavRunway {
            id: r.id.clone(),
            lat: r.lat,
            lon: r.lon,
            end_lat: r.end_lat,
            end_lon: r.end_lon,
            heading_deg: r.heading / DEG,
            elevation_m: r.elevation,
        });
        self.in_use = ident.map(|ident| (ident, runway.to_owned()));
        (avionics, drawn)
    }

    /// The airports the GPS's map shows round `here`, looked up again once it has gone some way.
    fn airports(&mut self, here: Geodetic) -> Option<Vec<NavAirport>> {
        let near = |from: Geodetic| distance_bearing(from, here)[0] < LOOK_AGAIN_NM * NM;
        if self.looked_from.is_some_and(near) {
            return None;
        }
        self.looked_from = Some(here);
        let ours = self.in_use.as_ref().map(|(ident, _)| ident.as_str());
        let shown = catalogue().nearest_of(here.lat, here.lon, MAP_AIRPORTS, |entry| {
            entry.usable() && (entry.row().kind != Kind::Small || Some(entry.row().ident.as_str()) == ours)
        });
        Some(
            shown
                .into_iter()
                .map(|(entry, _)| NavAirport {
                    icao: entry.code().to_owned(),
                    name: entry.row().name.clone(),
                    lat: entry.position().0,
                    lon: entry.position().1,
                    elevation_m: entry.row().elevation.map_or(0.0, |dm| f64::from(dm) / 10.0),
                })
                .collect(),
        )
    }
}

fn place_of(station: &StationRow) -> Geodetic {
    let [lat, lon] = station.at.map(|v| f64::from(v) / 1e7 * DEG);
    Geodetic { lat, lon, altitude: 0.0 }
}

/// The two VORs nearest `here`.
fn nearest_vors(here: Geodetic) -> [Option<&'static StationRow>; 2] {
    let mut nearest: [Option<(f64, &StationRow)>; 2] = [None; 2];
    for station in stations().all().iter().filter(|s| s.vor.is_some()) {
        let away = distance_bearing(here, place_of(station))[0];
        if nearest[0].is_none_or(|(first, _)| away < first) {
            nearest = [Some((away, station)), nearest[0]];
        } else if nearest[1].is_none_or(|(second, _)| away < second) {
            nearest[1] = Some((away, station));
        }
    }
    nearest.map(|found| found.map(|(_, station)| station))
}

/// The localizer that leads to `runway` at the airport `ident`.
fn localizer(ident: &str, runway: &str) -> Option<&'static LandingAid> {
    stations().aids_at(ident).iter().find(|aid| same_end(&aid.row.end, runway))
}

/// Steps the panel's outside world: what it hears, and what its map shows.
pub fn listen(panel: &mut Panel, atlas: &mut CockpitAvionicsAtlas, snapshot: &SimulationSnapshot) {
    atlas.readings.signals = panel.signals(snapshot, &atlas.avionics);
    atlas.readings.signals.autopilot_off = panel.watch.flash();
    panel.marker = stations().marker(&place(snapshot));
    if let Some(airports) = panel.airports(snapshot.sensors.location) {
        atlas.airports = airports;
    }
}

impl Panel {
    /// Takes hold of `control` at window point `at` if it's the panel's, pressing a button.
    fn press(&mut self, avionics: &mut AvionicsState, control: &Interaction, at: (f64, f64)) -> Pressed {
        self.release(avionics);
        if let Some(button) = Control::of(control) {
            self.ask(button.press(self.watch.is_on()));
            self.hold(Part::Autopilot(button), control, at);
            return Pressed::Panel;
        }
        let Some(knob) = knob(control) else {
            return if on_panel(control) { Pressed::Panel } else { Pressed::Elsewhere };
        };
        knob.press(avionics);
        if knob == Knob::DirectTo {
            return Pressed::DirectTo;
        }
        self.hold(Part::Avionics(knob), control, at);
        Pressed::Panel
    }

    fn hold(&mut self, part_of: Part, control: &Interaction, at: (f64, f64)) {
        self.held = Some(Held { part_of, interaction: control.clone(), cursor: at, part: 0.0 });
    }

    /// Keeps what the autopilot is asked for until it's sent.
    fn ask(&mut self, press: Option<Press>) {
        if let Some(press) = press {
            self.watch.pressed(press);
            self.presses.push(self.courses.pressed(press));
        }
    }

    /// Turns the knob the mouse holds as it moves to `to`, right for clockwise.
    fn drag(&mut self, avionics: &mut AvionicsState, to: (f64, f64), fine: bool) {
        let Some(held) = &mut self.held else { return };
        let positions = matches!(held.part_of, Part::Avionics(knob) if knob.has_positions());
        let click = if positions { POSITION_PX } else { CLICK_PX };
        held.part += (to.0 - held.cursor.0) / click;
        held.cursor = to;
        let clicks = held.part.trunc();
        held.part -= clicks;
        if clicks != 0.0 {
            let (clicks, step) = (clicks as i32, step(&held.interaction, fine));
            match held.part_of {
                Part::Avionics(knob) => knob.turn(avionics, clicks, step),
                Part::Autopilot(control) => self.ask(control.turn(clicks, step)),
            }
        }
    }

    fn release(&mut self, avionics: &mut AvionicsState) {
        if let Some(Held { part_of: Part::Avionics(knob), .. }) = self.held.take() {
            knob.release(avionics);
        }
    }

    /// Turns `control` by `notches` of the mouse wheel, up for clockwise, if it's the panel's.
    fn scroll(
        &mut self,
        avionics: &mut AvionicsState,
        control: &Interaction,
        notches: f64,
        fine: bool,
    ) -> bool {
        let Some(button) = Control::of(control) else { return scroll(avionics, control, notches, fine) };
        self.ask(button.turn(whole(notches), step(control, fine)));
        true
    }
}

/// The clicks in `notches` of the mouse wheel: at least one, if it moved.
fn whole(notches: f64) -> i32 {
    if notches == 0.0 || !notches.is_finite() {
        0
    } else if notches.abs() < 1.0 {
        notches.signum() as i32
    } else {
        notches.round() as i32
    }
}

/// The leg from `here` to `place`, an airport or a station.
fn direct(place: &AirportChoice, here: Geodetic) -> DirectTo {
    DirectTo {
        ident: place.icao.clone(),
        from: here,
        to: places::position(place),
        airport: place.station.is_none(),
    }
}

/// Turns `control` by `notches` of the mouse wheel, if it's the avionics'.
fn scroll(avionics: &mut AvionicsState, control: &Interaction, notches: f64, fine: bool) -> bool {
    let Some(knob) = knob(control) else { return on_panel(control) };
    let clicks = whole(notches);
    if clicks != 0 {
        knob.turn(avionics, clicks, step(control, fine));
        // The wheel can't hold a switch where it springs back from.
        knob.release(avionics);
    }
    true
}

/// The pointer's label over `control`, if it's the panel's: its name and what it's set to.
fn describe(avionics: &AvionicsState, control: &Interaction) -> Option<String> {
    let label = &control.label;
    match knob(control) {
        Some(knob) => Some(match knob.says(avionics) {
            Some(says) => format!("{label}: {says}"),
            None => label.clone(),
        }),
        None => on_panel(control).then(|| format!("{label}: does nothing here")),
    }
}

/// The panel in the cockpit, worked by the mouse.
impl Cockpit {
    /// Sets the panel for a new flight, as [`Panel::start`] does.
    pub fn start_panel(&mut self, airport: &Airport, runway: &str, snapshot: &SimulationSnapshot) {
        (self.atlas.avionics, self.atlas.runway) = self.panel.start(airport, runway, snapshot);
        self.atlas.readings = InstrumentReadings::default();
    }

    pub fn press_panel(&mut self, control: &Interaction, at: (f64, f64)) -> Pressed {
        self.panel.press(&mut self.atlas.avionics, control, at)
    }

    /// Whether the GPS has power, to be asked for a place.
    pub fn gps_powered(&self) -> bool {
        self.atlas.readings.power.gps
    }

    /// Sends the GPS direct to `place` from `here`.
    pub fn fly_direct(&mut self, place: &AirportChoice, here: Geodetic) {
        self.atlas.avionics.direct = Some(direct(place, here));
    }

    pub fn drag_panel(&mut self, to: (f64, f64), fine: bool) {
        self.panel.drag(&mut self.atlas.avionics, to, fine);
    }

    pub fn release_panel(&mut self) {
        self.panel.release(&mut self.atlas.avionics);
    }

    pub fn scroll_panel(&mut self, control: &Interaction, notches: f64, fine: bool) -> bool {
        self.panel.scroll(&mut self.atlas.avionics, control, notches, fine)
    }

    /// Watches whether the simulation has the autopilot on, and what NAV and APR go by, whichever view is
    /// shown: what the autopilot's asked for. `systems` is the aircraft's.
    pub fn watch_autopilot(
        &mut self,
        snapshot: &SimulationSnapshot,
        systems: Option<&SystemsDefinition>,
        dt: f64,
    ) -> Vec<Press> {
        self.panel.watch.look(snapshot, self.atlas.readings.power, dt);
        self.panel.low_speed.look(snapshot, self.panel.law);
        // The readings stand still while the cockpit isn't shown.
        let power = snapshot.systems.as_ref().and_then(|frame| PanelPower::of_systems(frame, systems));
        let power = power.unwrap_or(self.atlas.readings.power);
        self.panel.couple(snapshot, &self.atlas.avionics, power, dt)
    }

    /// NAV and APR, for an edit in the overlay to tell.
    pub fn courses(&mut self) -> &mut Courses {
        &mut self.panel.courses
    }

    /// Notes why the flight takes no line for the autopilot, if it doesn't.
    pub fn refuse_lines(&mut self, why: Option<&'static str>) {
        self.panel.no_lines = why;
    }

    /// Notes the autopilot's law that the flight is on.
    pub fn fly_by(&mut self, law: Law) {
        self.panel.law = law;
    }

    /// Presses NAV or APR.
    pub fn press_course(&mut self, mode: Mode) {
        self.panel.presses.extend(self.panel.courses.press(mode, self.panel.no_lines));
    }

    /// What NAV and APR are doing, in words, and what else there is to know about one.
    pub fn says_courses(&self, ap: &AutopilotCommand) -> [(Mode, String, Option<&'static str>); 2] {
        [Mode::Nav, Mode::Approach]
            .map(|mode| (mode, self.panel.courses.says(mode, ap), low_speed::help(mode, self.panel.law)))
    }

    /// What the panel's radios say.
    pub fn radio(&self) -> Radio {
        sound(&self.atlas.readings, &self.atlas.avionics, self.panel.marker)
    }

    /// The panel's control that the mouse holds.
    pub fn held_on_panel(&self) -> Option<&Interaction> {
        self.panel.held.as_ref().map(|held| &held.interaction)
    }

    pub fn describe_panel(&self, control: &Interaction) -> Option<String> {
        if let Some(button) = Control::of(control) {
            let readings = &self.atlas.readings;
            let magnetic = |heading| readings.signals.magnetic(heading);
            let says = button.says(&readings.autopilot, &self.panel.watch, magnetic);
            return Some(format!("{}: {says}", control.label));
        }
        describe(&self.atlas.avionics, control)
    }
}

#[cfg(test)]
mod coupled;
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use vfs_avionics::ToFromFlag;
    use vfs_core::math::wrap_pi;
    use vfs_core::systems::SystemsInitialCondition;
    use vfs_core::types::{AircraftDefinition, Controls, EnvironmentSnapshot, TerrainQuality, Weather};
    use vfs_model::InteractionMap;
    use vfs_world::SurfaceSnapshot;
    use vfs_world::geoid::Geoid;

    use crate::flight;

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
        let (_, mut snapshot, _) = on_final("KJAC", "19", |_| {});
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

            snapshot.sensors = sensors;

            let direct = DirectTo { ident: String::new(), from: before, to: threshold, airport: true };
            let mut avionics = AvionicsState { direct: Some(direct), ..AvionicsState::default() };
            let mut readings = InstrumentReadings::default();
            // By the panel's own signals, as the app has them.
            readings.signals = Panel::default().signals(&snapshot, &avionics);
            let sensors = &snapshot.sensors;
            readings.update_from_sensors(sensors, &mut avionics, 0.0, None, None);

            let today = field(sensors.location, sensors.utc).declination() / DEG;
            let allowed = 1.0 + (today - variation).abs();
            for (what, reads) in [
                ("compass", readings.wet_compass_deg),
                ("gyro", readings.dg_heading_deg),
                ("GPS", readings.active_bearing_deg),
                ("GPS's track", readings.active_track_deg),
                ("pause menu", magnetic_heading_deg(sensors)),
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

    /// Where a flight starts on `runway`'s final, over a surface with nothing but its runways, its
    /// controls then moved by `switch`.
    fn on_final(
        code: &str,
        runway: &str,
        switch: impl Fn(&mut Controls),
    ) -> (Airport, SimulationSnapshot, AircraftDefinition) {
        let airport = crate::world::airport(code).unwrap();
        let geoid = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(geoid).unwrap()).unwrap();
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        surface.set_airport(&airport).unwrap();
        let start = flight::approach_start(&airport, runway, &surface).unwrap();
        let environment = EnvironmentSnapshot {
            terrain: Arc::new(surface),
            weather: Weather { qnh: 1009.0, ..Weather::default() },
            utc: CHRISTMAS_MS,
            turbulence_seed: 1,
        };
        let running = SystemsInitialCondition::Running;
        let (mut engine, aircraft) =
            flight::engine(environment, &start, running, flight::Model::Systems).unwrap();
        let mut controls = engine.controls;
        switch(&mut controls);
        engine.set_controls(controls).unwrap();
        (airport, engine.snapshot().unwrap(), aircraft)
    }

    /// What the panel reads there, just started, its course from `source` where that's given.
    fn read(
        code: &str,
        runway: &str,
        switch: impl Fn(&mut Controls),
        source: Option<CdiSource>,
    ) -> (AvionicsState, InstrumentReadings) {
        let (airport, snapshot, aircraft) = on_final(code, runway, switch);
        let mut panel = Panel::default();
        let (mut avionics, _) = panel.start(&airport, runway, &snapshot);
        avionics.cdi_source = source.unwrap_or(avionics.cdi_source);
        let mut readings = InstrumentReadings::default();
        readings.signals = panel.signals(&snapshot, &avionics);
        readings.update_wired(&snapshot, aircraft.systems.as_ref(), &mut avionics, 0.0);
        (avionics, readings)
    }

    /// Gate 10's needles: under half a dot at the final's start where there's an ILS, and flagged
    /// where there's none.
    #[test]
    fn gate_10_the_needles_at_the_finals_start() {
        for (code, runway, ident) in [
            ("KJAC", "19", "IJAC"),
            ("KBOS", "04R", "IBOS"),
            ("KLAX", "24R", "IOSS"),
            ("KDEN", "35L", "IAQD"),
        ] {
            let (avionics, readings) = read(code, runway, |_| {}, None);
            let name = format!("{code} {runway}: {:?} {readings:?}", avionics.nav1_active_khz);
            assert_eq!(readings.nav_ident.as_deref(), Some(ident), "{name}");
            assert_eq!(avionics.cdi_source, CdiSource::Vloc);
            assert!(readings.cdi_to_from != ToFromFlag::Off && readings.gs_valid, "{name}");
            assert!(readings.cdi_deflection_dots.abs() < 0.5, "{name}");
            assert!(readings.gs_deflection_dots.abs() < 0.5, "{name}");
            println!(
                "{code} {runway}: {:+.3} dots across, {:+.3} on the slope, {:?}",
                readings.cdi_deflection_dots, readings.gs_deflection_dots, readings.dme
            );
        }
        let (mut avionics, readings) = read("LFPG", "26L", |_| {}, None);
        assert!(!readings.gs_valid && avionics.cdi_source == CdiSource::Gps);
        assert!(readings.cdi_to_from == ToFromFlag::To && readings.cdi_deflection_dots.abs() < 0.01);
        // No localizer to be had there on any frequency.
        let (_, snapshot, _) = on_final("LFPG", "26L", |_| {});
        for khz in (108_100..112_000).step_by(50) {
            avionics.nav1_active_khz = khz;
            let nav1 = Panel::default().signals(&snapshot, &avionics).nav1;
            assert!(!matches!(nav1.course, Some(NavCourse::Localizer { .. })) && nav1.slope_dots.is_none());
        }
    }

    /// Gate 7: with the master, the avionics master or a breaker off, what it fed shows its flags.
    #[test]
    fn gate_7_without_power_the_flags_show() {
        let (_, on) = read("KJAC", "19", |_| {}, None);
        assert!(on.gs_valid && on.cdi_to_from == ToFromFlag::To && on.nav_ident.is_some(), "{on:?}");
        let trainer = vfs_sim::aircraft::trainer_with_systems();
        let slot = |id: &str| {
            let circuits = &trainer.systems.as_ref().unwrap().electrical.circuits;
            circuits.iter().find(|c| c.id == id).unwrap().slot
        };
        for (what, feeds_gps) in
            [("master", true), ("avionics master", true), ("nav_com1", false), ("avionics", true)]
        {
            let switch = |controls: &mut Controls| {
                let electrical = &mut controls.systems.as_mut().unwrap().electrical;
                match what {
                    "master" => (electrical.master_battery, electrical.master_alternator) = (false, false),
                    "avionics master" => electrical.avionics_master = false,
                    breaker => electrical.breakers_closed &= !(1 << slot(breaker)),
                }
            };
            let (_, vloc) = read("KJAC", "19", switch, Some(CdiSource::Vloc));
            assert!(vloc.cdi_to_from == ToFromFlag::Off && !vloc.gs_valid, "{what}: {vloc:?}");
            assert!(vloc.nav_ident.is_none() && vloc.dme.is_none(), "{what}");
            assert_eq!((vloc.cdi_deflection_dots, vloc.gs_deflection_dots), (0.0, 0.0), "{what}");
            let (_, gps) = read("KJAC", "19", switch, Some(CdiSource::Gps));
            assert_eq!(gps.cdi_to_from == ToFromFlag::Off, feeds_gps, "{what}");
            assert!(!gps.gs_valid);
        }
    }

    /// Gate 7: every avionics control of the cockpit changes what it names, or is one of the two
    /// that do nothing.
    #[test]
    fn gate_7_every_control_works_or_is_listed() {
        let map = InteractionMap::trainer180();
        let mut nothing = Vec::new();
        let mut worked = Vec::new();
        for (node, control) in map.nodes.iter().filter(|(_, c)| c.domain == "avionics") {
            // Not already on the code the VFR button sets.
            let mut avionics = AvionicsState { xpdr_code: 0o4321, ..AvionicsState::default() };
            let mut panel = Panel::default();
            // Pressed and let go, turned by the wheel, and dragged: between them each one moves.
            let before = avionics.clone();
            let asks = knob(control) == Some(Knob::DirectTo);
            let does = if asks { Pressed::DirectTo } else { Pressed::Panel };
            assert_eq!(panel.press(&mut avionics, control, (0.0, 0.0)), does, "{node}");
            let pressed = avionics != before;
            panel.release(&mut avionics);
            avionics = before.clone();
            assert!(scroll(&mut avionics, control, -1.0, false), "{node}");
            let turned = avionics != before;
            avionics = before.clone();
            panel.press(&mut avionics, control, (0.0, 0.0));
            // Five clicks, or one position: four would take the cursor all the way round.
            panel.drag(&mut avionics, (-55.0, 0.0), false);
            let dragged = avionics != before;
            panel.release(&mut avionics);
            let says = describe(&avionics, control).unwrap();
            assert!(says.starts_with(&control.label), "{node}: {says}");
            match (knob(control), pressed, turned, dragged) {
                (None, false, false, false) => nothing.push(control.channel.as_str()),
                (Some(Knob::DirectTo), false, false, false) => {
                    let place =
                        AirportChoice { icao: "KDEN".to_owned(), at: [39.9, -104.7], ..Default::default() };
                    avionics.direct = Some(direct(&place, Geodetic { lat: 0.76, lon: -1.9, altitude: 0.0 }));
                    assert!(describe(&avionics, control).unwrap().ends_with(": KDEN"));
                    worked.push(node);
                }
                (Some(_), true, false, true) | (Some(_), false, true, true) => worked.push(node),
                other => panic!("{node}: {other:?}"),
            }
        }
        nothing.sort_unstable();
        assert_eq!(nothing, WITHOUT_EFFECT);
        assert_eq!(worked.len(), 27, "{worked:?}");
        // The flight controls stay with the simulator.
        let throttle = &map.nodes["plunger_throttle"];
        let mut avionics = AvionicsState::default();
        assert!(!scroll(&mut avionics, throttle, 1.0, false) && describe(&avionics, throttle).is_none());
        assert_eq!(Panel::default().press(&mut avionics, throttle, (0.0, 0.0)), Pressed::Elsewhere);
    }

    /// Gate 2 of docs/design/m8-autopilot-buttons.md: the mouse on each of the autopilot's controls
    /// asks for something, once.
    #[test]
    fn the_autopilot_s_controls_are_pressed_turned_and_dragged() {
        let map = InteractionMap::trainer180();
        let (mut buttons, mut knobs) = (0, 0);
        for (node, control) in map.nodes.iter().filter(|(_, c)| c.domain == "autopilot") {
            let mut avionics = AvionicsState::default();
            let mut panel = Panel::default();
            let mut asked = |work: &mut dyn FnMut(&mut Panel, &mut AvionicsState)| {
                work(&mut panel, &mut avionics);
                panel.release(&mut avionics);
                std::mem::take(&mut panel.presses)
            };
            let pressed = asked(&mut |panel, avionics| {
                assert_eq!(panel.press(avionics, control, (0.0, 0.0)), Pressed::Panel, "{node}");
            });
            let turned = asked(&mut |panel, avionics| assert!(panel.scroll(avionics, control, -1.0, false)));
            let dragged = asked(&mut |panel, avionics| {
                panel.press(avionics, control, (0.0, 0.0));
                panel.presses.clear();
                panel.drag(avionics, (-55.0, 0.0), true);
            });
            assert_eq!(avionics, AvionicsState::default(), "{node}");
            if pressed.is_empty() {
                knobs += 1;
                let (coarse, fine) = (step(control, false), step(control, true));
                let button = Control::of(control).unwrap();
                assert_eq!(turned, Vec::from_iter(button.turn(-1, coarse)), "{node}");
                assert_eq!(dragged, Vec::from_iter(button.turn(-5, fine)), "{node}");
            } else {
                buttons += 1;
                assert_eq!((pressed.len(), turned.len(), dragged.len()), (1, 0, 0), "{node}");
            }
        }
        assert_eq!((buttons, knobs), (8, 2));
    }

    /// The Morse in `sound` at `hz`, as letters, each ident's from when it starts, seconds.
    fn decoded(sound: &[f32], rate: f32, hz: f32) -> Vec<(f64, String)> {
        // How loud the tone is every 10 ms, by its two quadratures.
        let window = (rate * 0.01) as usize;
        let on: Vec<bool> = (sound.chunks_exact(window).enumerate())
            .map(|(k, part)| {
                let (mut a, mut b) = (0.0_f32, 0.0_f32);
                for (i, x) in part.iter().enumerate() {
                    let turn = std::f32::consts::TAU * hz * ((k * window + i) as f32 / rate).fract();
                    (a, b) = (a + x * turn.cos(), b + x * turn.sin());
                }
                2.0 * a.hypot(b) / window as f32 > 0.025
            })
            .collect();
        let (mut idents, mut letter, mut text) = (Vec::new(), String::new(), String::new());
        let (mut started, mut run) = (0.0, 0);
        for k in 1..=on.len() {
            run += 1;
            if k < on.len() && on[k] == on[k - 1] {
                continue;
            }
            let dots = run as f64 * 0.01 / vfs_audio::radio::DOT_S;
            run = 0;
            if on[k - 1] {
                if text.is_empty() && letter.is_empty() {
                    started = k as f64 * 0.01 - dots * vfs_audio::radio::DOT_S;
                }
                letter.push(if dots > 2.0 { '-' } else { '.' });
            } else if dots > 2.0 || k == on.len() {
                let sent = (b'A'..=b'Z').chain(b'0'..=b'9').find(|c| vfs_audio::radio::code(*c) == letter);
                text.extend(sent.map(char::from));
                letter.clear();
                if (dots > 5.0 || k == on.len()) && !text.is_empty() {
                    idents.push((started, std::mem::take(&mut text)));
                }
            }
        }
        idents
    }

    /// `seconds` of the cabin with `radio` on, its engine turning at `rpm`.
    fn cabin(radio: Radio, rpm: f32, seconds: f32) -> Vec<f32> {
        const RATE: f32 = 8_000.0;
        let mut synth = vfs_audio::Synth::new(RATE);
        let load = if rpm > 0.0 { 0.6 } else { 0.0 };
        let silent = vfs_audio::Cue::silent();
        let cue = vfs_audio::Cue { active: true, rpm, combusting: rpm > 0.0, load, ..silent };
        // The cabin fades in before the radio's on.
        synth.set_cue(cue);
        (0..RATE as usize).for_each(|_| _ = synth.frame());
        synth.set_cue(vfs_audio::Cue { radio, ..cue });
        (0..(seconds * RATE) as usize).map(|_| synth.frame().0).collect()
    }

    /// Gate 9: the ident in the rendered sound is the station's, for 200 stations and localizers. A
    /// DME's is the fourth, on its own tone.
    #[test]
    fn gate_9_the_ident_heard_is_the_station_s() {
        let vors = stations().all().iter().filter(|s| s.vor.is_some()).map(|s| s.ident.as_str());
        let localizers = stations().aids().iter().map(|aid| aid.row.call.as_str());
        let every = |all: Vec<&'static str>| -> Vec<&'static str> {
            (0..100).map(|i| all[i * all.len() / 100]).collect()
        };
        let mut heard = every(vors.collect());
        let localizers = every(localizers.collect());
        assert!(localizers.iter().all(|ident| ident.len() == 4 && ident.starts_with('I')), "{localizers:?}");
        heard.extend(localizers);
        assert_eq!(heard.len(), 200);
        std::thread::scope(|scope| {
            for part in heard.chunks(50) {
                scope.spawn(move || {
                    for (i, name) in part.iter().enumerate() {
                        let mut readings = InstrumentReadings::default();
                        readings.nav_ident = Some((*name).to_owned());
                        let mut avionics = AvionicsState { audio_nav1_id: true, ..AvionicsState::default() };
                        let radio = sound(&readings, &avionics, None);
                        // Some in cruise, over the engine.
                        let rpm = if i % 10 == 0 { 2_300.0 } else { 0.0 };
                        let sent = decoded(&cabin(radio, rpm, 20.0), 8_000.0, 1_020.0);
                        let texts: Vec<&str> = sent.iter().map(|(_, text)| text.as_str()).collect();
                        assert_eq!(texts, [*name, *name], "at {rpm} rpm");
                        assert!((sent[1].0 - sent[0].0 - 10.0).abs() < 0.03, "{name}: {sent:?}");
                        // The button out.
                        avionics.audio_nav1_id = false;
                        assert_eq!(sound(&readings, &avionics, None), Radio::default());
                    }
                });
            }
        });
        let mut readings = InstrumentReadings::default();
        (readings.nav_ident, readings.dme) = (Some("IJAC".to_owned()), Some(("IJAC".to_owned(), 4.2)));
        let avionics = AvionicsState { audio_nav1_id: true, ..AvionicsState::default() };
        let rendered = cabin(sound(&readings, &avionics, None), 0.0, 32.0);
        let [station, dme] = [1_020.0, 1_350.0].map(|hz| decoded(&rendered, 8_000.0, hz));
        assert!(
            station.len() == 3 && dme.len() == 1 && (dme[0].0 - 3.0 * station[1].0).abs() < 0.1,
            "{station:?} {dme:?}"
        );
        assert!(station.iter().chain(&dme).all(|(_, text)| text == "IJAC"));
    }

    /// A marker is heard over its antenna with the button in and the radio on.
    #[test]
    fn a_marker_sounds_with_its_button_in_and_the_power_on() {
        let mut readings = InstrumentReadings::default();
        readings.power.nav_com = true;
        let mut avionics = AvionicsState { audio_mkr: true, ..AvionicsState::default() };
        let marker = Some(Marker::Outer);
        assert_eq!(sound(&readings, &avionics, marker).beacon, Some(Beacon::Outer));
        readings.power.nav_com = false;
        assert_eq!(sound(&readings, &avionics, marker), Radio::default());
        readings.power.nav_com = true;
        avionics.audio_mkr = false;
        assert_eq!(sound(&readings, &avionics, marker), Radio::default());
    }
}
