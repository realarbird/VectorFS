//! The autopilot's buttons and knobs in the cockpit (docs/design/m8-autopilot-buttons.md). The
//! window sends what was pressed, and the simulation's thread works out what that makes of the
//! autopilot's command, between ticks. The window's own copy of the command is a few ticks old: sent
//! back whole, it could switch on an autopilot the pilot has just overridden.

use vfs_avionics::PanelPower;
use vfs_core::math::{FOOT, KNOT, wrap360};
use vfs_core::types::{AutopilotCommand, Guide, SimulationSnapshot, VerticalMode};
use vfs_model::{Detent, Interaction};

use crate::course::Courses;

/// What the buttons move the vertical speed by, and the most they ask for, m/s: 100 and 900 ft a
/// minute.
const CLIMB_STEP: f64 = 100.0 * FOOT / 60.0;
const MOST_CLIMB: f64 = 9.0 * CLIMB_STEP;
/// The lowest and the highest the altitude knob goes, metres. Some airports lie below the sea.
const LOWEST: f64 = -1_000.0 * FOOT;
const HIGHEST: f64 = 20_000.0 * FOOT;
/// The slowest it switches on at, m/s: 70 KIAS, by the user's word and a flight school's card for the
/// KAP 140 in the 172R and S. One that's on stays on below it.
const SLOWEST: f64 = 70.0 * KNOT;
/// The fastest the simulation takes for an airspeed to hold, m/s.
const FASTEST: f64 = 200.0;
/// An autopilot that isn't on this long after it was asked to be was refused, seconds.
const ANSWER_S: f64 = 0.5;
/// How long "AP OFF" flashes, seconds, and how often a second.
const FLASH_S: f64 = 5.0;
const FLASH_HZ: f64 = 2.0;

/// A control of the autopilot's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Engage,
    /// The yoke's button.
    Disconnect,
    Heading,
    Altitude,
    VerticalSpeed,
    Airspeed,
    Up,
    Down,
    HeadingBug,
    AltitudeSelector,
}

/// What a control asks of the autopilot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    On,
    Off,
    Heading,
    Altitude,
    VerticalSpeed,
    Airspeed,
    /// To the next hundred feet a minute so many times, up or down.
    Climb(i32),
    /// The heading bug so many degrees clockwise.
    TurnBug(f64),
    /// To the next multiple of `step`, metres, so many times, up or down.
    Select {
        clicks: i32,
        step: f64,
    },
    /// HDG, ALT and VS while a lost mode flashes: the pilot takes over, so none switches off what it's for.
    TakeHeading,
    TakeAltitude,
    TakeVerticalSpeed,
    /// A line to follow in place of the heading and, with a slope, of the vertical mode.
    Follow(Guide),
    /// No line any more: wings level, and off a slope the climb as it is.
    Leave,
}

impl Control {
    /// Which `interaction` is, by the map.
    pub fn of(interaction: &Interaction) -> Option<Self> {
        let has = |name: &str| interaction.detents.contains(&Detent::Named(name.to_owned()));
        Some(match interaction.channel.as_str() {
            "autopilot.enabled" if interaction.gesture == "click_momentary" => Self::Disconnect,
            "autopilot.enabled" => Self::Engage,
            "autopilot.heading_hold" => Self::Heading,
            "autopilot.vertical_mode" if has("altitude") => Self::Altitude,
            "autopilot.vertical_mode" => Self::VerticalSpeed,
            "autopilot.throttle_hold" => Self::Airspeed,
            "autopilot.vertical_speed" if interaction.step.is_some_and(|step| step < 0.0) => Self::Down,
            "autopilot.vertical_speed" => Self::Up,
            "autopilot.heading" => Self::HeadingBug,
            "autopilot.altitude" => Self::AltitudeSelector,
            _ => return None,
        })
    }

    /// What pressing it asks for, with the autopilot shown `on`. A knob isn't pressed.
    pub fn press(self, on: bool) -> Option<Press> {
        Some(match self {
            Self::Engage if on => Press::Off,
            Self::Engage => Press::On,
            Self::Disconnect => Press::Off,
            Self::Heading => Press::Heading,
            Self::Altitude => Press::Altitude,
            Self::VerticalSpeed => Press::VerticalSpeed,
            Self::Airspeed => Press::Airspeed,
            Self::Up => Press::Climb(1),
            Self::Down => Press::Climb(-1),
            Self::HeadingBug | Self::AltitudeSelector => return None,
        })
    }

    /// What turning it `clicks` clockwise asks for, each worth `step` in the map's units. A button
    /// isn't turned.
    pub fn turn(self, clicks: i32, step: f64) -> Option<Press> {
        match self {
            _ if clicks == 0 => None,
            Self::HeadingBug => Some(Press::TurnBug(f64::from(clicks) * step)),
            Self::AltitudeSelector => Some(Press::Select { clicks, step }),
            _ => None,
        }
    }

    /// What it's set to, for the pointer's label. `magnetic` makes a true heading a magnetic one.
    pub fn says(self, ap: &AutopilotCommand, watch: &Watch, magnetic: impl Fn(f64) -> f64) -> String {
        let on = if ap.enabled { "on" } else { "off" };
        let heading = || format!("{:03}°", (magnetic(ap.heading).round() as i32).rem_euclid(360));
        let altitude = || format!("{:.0} ft", ap.altitude / FOOT);
        let climb = || format!("{:+} ft/min", (ap.vertical_speed / CLIMB_STEP * 100.0).round() as i32);
        // A mode, and what it holds.
        let mode = |chosen: bool, what: String| match (chosen, ap.enabled) {
            (true, true) => what,
            (true, false) => format!("{what}, once AP is on"),
            (false, _) => "off".to_owned(),
        };
        let climbs = ap.vertical_mode == VerticalMode::VerticalSpeed;
        match self {
            Self::Engage => match watch.refused {
                Some(why) if !ap.enabled => format!("refused, {why}"),
                _ => on.to_owned(),
            },
            Self::Disconnect => format!("the autopilot is {on}"),
            Self::Heading => mode(ap.heading_hold, heading()),
            Self::Altitude => mode(ap.vertical_mode == VerticalMode::Altitude, altitude()),
            Self::VerticalSpeed => mode(climbs, climb()),
            Self::Airspeed => mode(ap.throttle_hold, format!("{:.0} kt", ap.airspeed / KNOT)),
            Self::Up | Self::Down if climbs => climb(),
            Self::Up | Self::Down => "works while VS is on".to_owned(),
            Self::HeadingBug => heading(),
            Self::AltitudeSelector => altitude(),
        }
    }
}

/// Where the knob of `channel` stands, in the map's units. The buttons come straight back.
pub fn stands(channel: &str, ap: &AutopilotCommand) -> Option<f64> {
    match channel {
        "autopilot.heading" => Some(ap.heading),
        "autopilot.altitude" => Some(ap.altitude),
        _ => None,
    }
}

/// The airspeed the autopilot goes by, m/s: the pitot-static instruments' where the aircraft has them.
fn airspeed(snapshot: &SimulationSnapshot) -> f64 {
    let lines = snapshot.systems.as_ref().and_then(|systems| systems.pitot_static.as_ref());
    lines.map_or(snapshot.sensors.ias, |p| p.indicated_airspeed_mps)
}

/// Whether `next` would switch on an autopilot that's off as `now` has it, too slow for it.
pub fn too_slow(now: &AutopilotCommand, next: &AutopilotCommand, snapshot: &SimulationSnapshot) -> bool {
    next.enabled && !now.enabled && airspeed(snapshot) < SLOWEST
}

/// The climb of `snapshot`'s instruments to the hundred feet a minute, m/s, for the vertical speed mode.
fn climbing(snapshot: &SimulationSnapshot) -> f64 {
    // The autopilot goes by the pitot-static instruments where the aircraft has them.
    let lines = snapshot.systems.as_ref().and_then(|systems| systems.pitot_static.as_ref());
    let climb = lines.map_or(snapshot.sensors.vertical_speed, |p| p.vertical_speed_mps);
    // Not −0, which a recording would keep.
    ((climb / CLIMB_STEP).round() * CLIMB_STEP).clamp(-MOST_CLIMB, MOST_CLIMB) + 0.0
}

/// An edit in the overlay: its copy of the command before and after. Only what differs was chosen. The rest may
/// be older than what the simulation has, as from before it took a line.
#[derive(Clone, Copy, Debug)]
pub struct Edit {
    was: AutopilotCommand,
    next: AutopilotCommand,
}

impl Edit {
    /// `was` made into `next`, of which NAV and APR are told. There's no other way to make one, so none is sent
    /// untold without saying so, by `courses` left out: without a cockpit there are none to tell.
    pub fn noted(was: AutopilotCommand, next: AutopilotCommand, courses: Option<&mut Courses>) -> Self {
        let edit = Self { was, next };
        if let Some(courses) = courses {
            courses.chosen(edit.heading(), edit.vertical());
        }
        edit
    }

    /// Whether the heading is to be held from now on, or no longer, if that was chosen.
    fn heading(&self) -> Option<bool> {
        let Self { was, next } = self;
        (next.heading_hold != was.heading_hold).then_some(next.heading_hold)
    }

    /// The vertical mode, if that was chosen.
    fn vertical(&self) -> Option<VerticalMode> {
        let Self { was, next } = self;
        (next.vertical_mode != was.vertical_mode).then_some(next.vertical_mode)
    }

    /// What it makes of `ap`, with the aircraft as `snapshot` has it. A heading chosen takes the place of the
    /// line, and a vertical mode that of the slope.
    pub fn on(&self, mut ap: AutopilotCommand, snapshot: &SimulationSnapshot) -> AutopilotCommand {
        let Self { was, next } = self;
        if let Some(held) = self.heading() {
            if held {
                off_the_line(&mut ap, snapshot);
            }
            ap.heading_hold = held;
        }
        if let Some(mode) = self.vertical() {
            if mode != VerticalMode::Off {
                off_the_slope(&mut ap);
            }
            ap.vertical_mode = mode;
        }
        if next.enabled != was.enabled {
            ap.enabled = next.enabled;
        }
        if next.throttle_hold != was.throttle_hold {
            ap.throttle_hold = next.throttle_hold;
        }
        let values = [
            (&mut ap.heading, was.heading, next.heading),
            (&mut ap.altitude, was.altitude, next.altitude),
            (&mut ap.vertical_speed, was.vertical_speed, next.vertical_speed),
            (&mut ap.airspeed, was.airspeed, next.airspeed),
        ];
        for (value, was, next) in values {
            if next != was {
                *value = next;
            }
        }
        ap
    }
}

/// Takes `ap` off its line. Off a slope it goes on at the climb it has, unless it holds something else.
fn off_the_line(ap: &mut AutopilotCommand, snapshot: &SimulationSnapshot) {
    let slope = ap.guide.take().and_then(|guide| guide.slope);
    if slope.is_some() && ap.vertical_mode == VerticalMode::Off {
        (ap.vertical_mode, ap.vertical_speed) = (VerticalMode::VerticalSpeed, climbing(snapshot));
    }
}

fn off_the_slope(ap: &mut AutopilotCommand) {
    if let Some(guide) = &mut ap.guide {
        guide.slope = None;
    }
}

/// `value` moved `clicks` times to the next multiple of `step`.
fn stepped(value: f64, clicks: i32, step: f64) -> f64 {
    // One that's on a multiple but for the rounding is on it.
    const NEAR: f64 = 1e-6;
    let at = value / step;
    let from = if clicks > 0 { (at + NEAR).floor() } else { (at - NEAR).ceil() };
    (from + f64::from(clicks)) * step
}

impl Press {
    /// What it makes of `ap`, with the aircraft as `snapshot` has it.
    pub fn on(self, mut ap: AutopilotCommand, snapshot: &SimulationSnapshot) -> AutopilotCommand {
        let s = &snapshot.sensors;
        let lines = snapshot.systems.as_ref().and_then(|systems| systems.pitot_static.as_ref());
        let climb = climbing(snapshot);
        match self {
            Self::On if ap.enabled => {}
            Self::On => {
                (ap.enabled, ap.guide) = (true, None);
                if !ap.heading_hold {
                    (ap.heading_hold, ap.heading) = (true, wrap360(s.heading));
                }
                if ap.vertical_mode == VerticalMode::Off {
                    (ap.vertical_mode, ap.vertical_speed) = (VerticalMode::VerticalSpeed, climb);
                }
            }
            Self::Off => (ap.enabled, ap.guide) = (false, None),
            Self::Heading | Self::TakeHeading if ap.guide.is_some() => {
                off_the_line(&mut ap, snapshot);
                ap.heading_hold = true;
            }
            // With the autopilot off nothing's flying, and all three are the buttons they always are.
            Self::TakeHeading if ap.enabled => ap.heading_hold = true,
            Self::Heading | Self::TakeHeading => ap.heading_hold = !ap.heading_hold,
            // On already, it goes on to the altitude it was flying to.
            Self::TakeAltitude if ap.enabled && ap.vertical_mode == VerticalMode::Altitude => {}
            Self::Altitude | Self::TakeAltitude if ap.vertical_mode == VerticalMode::Altitude => {
                ap.vertical_mode = VerticalMode::Off;
            }
            Self::Altitude | Self::TakeAltitude => {
                off_the_slope(&mut ap);
                ap.vertical_mode = VerticalMode::Altitude;
                let lag = lines.map_or(0.0, |p| p.pressure_altitude_m - s.pressure_altitude);
                ap.altitude = s.altitude_indicated + lag;
            }
            Self::VerticalSpeed | Self::TakeVerticalSpeed
                if ap.vertical_mode == VerticalMode::VerticalSpeed
                    && !(ap.enabled && self == Self::TakeVerticalSpeed) =>
            {
                ap.vertical_mode = VerticalMode::Off;
            }
            Self::VerticalSpeed | Self::TakeVerticalSpeed => {
                off_the_slope(&mut ap);
                (ap.vertical_mode, ap.vertical_speed) = (VerticalMode::VerticalSpeed, climb);
            }
            // A slope is taken on its own line only. The pilot may have left that since it was asked for.
            Self::Follow(guide)
                if guide.slope.is_some() && ap.guide != Some(Guide { slope: None, ..guide }) => {}
            Self::Follow(guide) if ap.enabled => {
                off_the_line(&mut ap, snapshot);
                ap.heading_hold = false;
                if guide.slope.is_some() {
                    ap.vertical_mode = VerticalMode::Off;
                }
                ap.guide = Some(guide);
            }
            // It has gone off since.
            Self::Follow(_) => {}
            Self::Leave if ap.guide.is_some() => {
                off_the_line(&mut ap, snapshot);
                (ap.heading_hold, ap.heading) = (true, wrap360(s.heading));
            }
            Self::Leave => {}
            Self::Airspeed => {
                ap.throttle_hold = !ap.throttle_hold;
                if ap.throttle_hold {
                    ap.airspeed = airspeed(snapshot).clamp(0.0, FASTEST);
                }
            }
            Self::Climb(clicks) if ap.vertical_mode == VerticalMode::VerticalSpeed => {
                let climb = stepped(ap.vertical_speed, clicks, CLIMB_STEP);
                ap.vertical_speed = climb.clamp(-MOST_CLIMB, MOST_CLIMB) + 0.0;
            }
            Self::Climb(_) => {}
            Self::TurnBug(by) => ap.heading = wrap360(ap.heading + by),
            Self::Select { clicks, step } => {
                // Not −0, as above.
                ap.altitude = stepped(ap.altitude, clicks, step).clamp(LOWEST, HIGHEST) + 0.0;
            }
        }
        // `wrap360` rounds a hair under 0 up to 360, which the simulation refuses.
        if ap.heading >= 360.0 {
            ap.heading = 0.0;
        }
        ap
    }
}

/// Whether the simulation has the autopilot on, watched from the window: a press that's refused and
/// a disconnect, by whatever cause, both flash.
#[derive(Debug, Default)]
pub struct Watch {
    on: bool,
    /// Since AP was last pressed to switch it on, if it hasn't come on: seconds, and how the
    /// simulation stood then, its sequence and whether it was too slow.
    asked: Option<(f64, Option<(u64, bool)>)>,
    refused: Option<&'static str>,
    /// Since it went off or was refused, while that flashes, seconds.
    off: Option<f64>,
}

impl Watch {
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Notes what was pressed.
    pub fn pressed(&mut self, press: Press) {
        if press == Press::On {
            (self.asked, self.refused, self.off) = (Some((0.0, None)), None, None);
        }
    }

    /// Looks at the simulation as `snapshot` has it, `dt` seconds after the last look.
    pub fn look(&mut self, snapshot: &SimulationSnapshot, power: PanelPower, dt: f64) {
        self.off = self.off.map(|t| t + dt).filter(|&t| t < FLASH_S);
        let on = snapshot.autopilot.enabled;
        if on {
            (self.asked, self.refused, self.off) = (None, None, None);
        } else if self.on {
            self.off = Some(0.0);
        } else if let Some((since, stood)) = &mut self.asked {
            let (first, slow) = *stood.get_or_insert((snapshot.sequence, airspeed(snapshot) < SLOWEST));
            *since += dt;
            if *since >= ANSWER_S {
                self.refused = Some(if snapshot.sequence == first {
                    "the flight has stopped"
                } else if !power.autopilot {
                    "it has no power"
                } else if snapshot.sensors.weight_on_wheels {
                    "the wheels are on the ground"
                } else if slow {
                    "it needs 70 kt"
                } else {
                    "stalled or banked too steeply, an instrument has failed, or it's a replay"
                });
                (self.asked, self.off) = (None, Some(0.0));
            }
        }
        self.on = on;
    }

    /// While "AP OFF" flashes, whether it's lit now.
    pub fn flash(&self) -> Option<bool> {
        self.off.map(|t| (t * FLASH_HZ).fract() < 0.5)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use vfs_core::math::{DEG, wrap_pi};
    use vfs_core::systems::SystemsInitialCondition;
    use vfs_core::types::{Controls, EnvironmentSnapshot, Weather};
    use vfs_model::InteractionMap;
    use vfs_sim::dynamics::PHYSICS_DT;
    use vfs_sim::engine::SimulationEngine;
    use vfs_sim::terrain::AnalyticTerrain;
    use vfs_sim::trim::InitialCondition;

    use crate::flight::{Model, engine};

    use super::*;

    /// The trainer 1,000 m up over flat ground at 95 kt, on a heading of 40°, climbing `path`.
    fn flying(model: Model, path: f64) -> SimulationEngine {
        let environment = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(43.6 * DEG, -110.7 * DEG, 0.0)),
            weather: Weather { qnh: 1009.0, ..Weather::default() },
            utc: 1_798_200_000_000.0,
            turbulence_seed: 1,
        };
        let start = InitialCondition {
            lat: 43.6 * DEG,
            lon: -110.7 * DEG,
            altitude_msl: 1_000.0,
            heading: 40.0 * DEG,
            airspeed: 95.0 * KNOT,
            flight_path: Some(path),
            ..InitialCondition::default()
        };
        engine(environment, &start, SystemsInitialCondition::Running, model).unwrap().0
    }

    fn fly(engine: &mut SimulationEngine, seconds: f64) -> SimulationSnapshot {
        for _ in 1..(seconds / PHYSICS_DT) as usize {
            engine.step().unwrap();
        }
        engine.step().unwrap()
    }

    fn ask(engine: &mut SimulationEngine, press: Press) {
        engine.ap = press.on(engine.ap, &engine.snapshot().unwrap());
    }

    fn off_heading(snapshot: &SimulationSnapshot, heading: f64) -> f64 {
        (wrap_pi((snapshot.sensors.heading - heading) * DEG) / DEG).abs()
    }

    fn feet(snapshot: &SimulationSnapshot) -> f64 {
        snapshot.sensors.altitude_indicated / FOOT
    }

    /// Gate 2 of docs/design/m8-autopilot-buttons.md: each of the map's ten, on or off.
    #[test]
    fn gate_2_every_control_does_what_the_table_says() {
        let map = InteractionMap::trainer180();
        let snapshot = flying(Model::Systems, 0.0).snapshot().unwrap();
        let s = &snapshot.sensors;
        let chosen = AutopilotCommand {
            enabled: true,
            heading_hold: true,
            vertical_mode: VerticalMode::VerticalSpeed,
            throttle_hold: true,
            heading: 100.0,
            altitude: 5_043.0 * FOOT,
            vertical_speed: 3.0 * CLIMB_STEP,
            airspeed: 40.0,
            guide: None,
        };
        let none = AutopilotCommand::default();
        let control = |name: &str| Control::of(&map.nodes[name]).unwrap();
        let pressed = |name: &str, ap: AutopilotCommand| match control(name).press(ap.enabled) {
            Some(press) => press.on(ap, &snapshot),
            None => ap,
        };
        let turned = |name: &str, clicks: i32, ap| {
            let step = map.nodes[name].step.unwrap();
            control(name).turn(clicks, step).map_or(ap, |press| press.on(ap, &snapshot))
        };
        let nodes: Vec<&str> = map
            .nodes
            .iter()
            .filter(|(_, c)| c.domain == "autopilot")
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(nodes.len(), 10, "{nodes:?}");
        for name in nodes {
            assert!(Control::of(&map.nodes[name]).is_some(), "{name}");
        }
        assert!(map.nodes.values().filter(|c| c.domain != "autopilot").all(|c| Control::of(c).is_none()));

        // AP fills in the axes that have no mode, and leaves those that have.
        let on = pressed("btn_ap_engage", none);
        assert!(on.enabled && on.heading_hold && !on.throttle_hold);
        assert_eq!((on.heading, on.vertical_mode), (s.heading, VerticalMode::VerticalSpeed));
        assert!((on.vertical_speed - s.vertical_speed).abs() <= CLIMB_STEP / 2.0);
        let ready = AutopilotCommand { enabled: false, ..chosen };
        assert_eq!(pressed("btn_ap_engage", ready), chosen);
        assert_eq!(pressed("btn_ap_engage", chosen), ready);
        assert_eq!(pressed("btn_yoke_ap_disc", chosen), ready);
        assert_eq!(pressed("btn_yoke_ap_disc", ready), ready, "never on");
        // Each mode comes and goes, on or off, and touches nothing else.
        for ap in [chosen, ready] {
            let heading = pressed("btn_ap_hdg", ap);
            assert_eq!(heading, AutopilotCommand { heading_hold: false, ..ap });
            assert_eq!(pressed("btn_ap_hdg", heading), ap, "to the bug");
            let altitude = pressed("btn_ap_alt", ap);
            let here = AutopilotCommand { altitude: altitude.altitude, ..ap };
            assert_eq!(altitude, AutopilotCommand { vertical_mode: VerticalMode::Altitude, ..here });
            assert!((altitude.altitude - s.altitude_indicated).abs() < 1.0, "{altitude:?}");
            let given_back = AutopilotCommand { vertical_mode: VerticalMode::Off, ..here };
            assert_eq!(pressed("btn_ap_alt", altitude), given_back);
            let level = pressed("btn_ap_vs", altitude);
            assert_eq!(level, AutopilotCommand { vertical_speed: level.vertical_speed, ..here });
            assert_eq!(level.vertical_speed.to_bits(), 0.0_f64.to_bits(), "level, and not −0");
            assert_eq!(pressed("btn_ap_vs", level).vertical_mode, VerticalMode::Off);
            let speed = pressed("btn_ap_spd", ap);
            assert_eq!(speed, AutopilotCommand { throttle_hold: false, ..ap });
            let speed = pressed("btn_ap_spd", speed);
            assert_eq!(speed, AutopilotCommand { airspeed: speed.airspeed, ..ap });
            assert!((speed.airspeed - s.ias).abs() < 0.5, "{} and {}", speed.airspeed, s.ias);
            // UP and DN, to 900 ft a minute.
            let hundreds = |ap: AutopilotCommand| (ap.vertical_speed / CLIMB_STEP * 1e6).round() / 1e6;
            assert_eq!(hundreds(pressed("btn_ap_up", ap)), 4.0);
            assert_eq!(hundreds(pressed("btn_ap_dn", ap)), 2.0);
            assert_eq!(hundreds((0..20).fold(ap, |ap, _| pressed("btn_ap_up", ap))), 9.0);
            assert_eq!(hundreds((0..20).fold(ap, |ap, _| pressed("btn_ap_dn", ap))), -9.0);
            assert_eq!(pressed("btn_ap_up", altitude), altitude, "only with VS");
            // The knobs. The altitude's goes by the round hundred.
            let feet = |ap: AutopilotCommand| (ap.altitude / FOOT * 1e3).round() / 1e3;
            assert_eq!(feet(turned("knob_ap_alt_sel", 1, ap)), 5_100.0);
            assert_eq!(feet(turned("knob_ap_alt_sel", -1, ap)), 5_000.0);
            assert_eq!(feet(turned("knob_ap_alt_sel", 1, turned("knob_ap_alt_sel", 1, ap))), 5_200.0);
            assert_eq!(feet(turned("knob_ap_alt_sel", 400, ap)), 20_000.0);
            assert_eq!(feet(turned("knob_ap_alt_sel", -400, ap)), -1_000.0);
            // From Death Valley's 210 ft below the sea, and up through it.
            let valley = AutopilotCommand { altitude: -210.0 * FOOT, ..ap };
            assert_eq!(feet(turned("knob_ap_alt_sel", 1, valley)), -200.0);
            assert_eq!(feet(turned("knob_ap_alt_sel", -1, valley)), -300.0);
            let sea = turned("knob_ap_alt_sel", 3, valley);
            assert_eq!(sea.altitude.to_bits(), 0.0_f64.to_bits(), "not -0");
            assert_eq!(turned("knob_dg_heading_bug", 3, ap), AutopilotCommand { heading: 103.0, ..ap });
            assert_eq!(turned("knob_dg_heading_bug", -101, ap).heading, 359.0);
            for name in ["knob_ap_alt_sel", "knob_dg_heading_bug"] {
                assert_eq!(pressed(name, ap), ap, "a knob isn't pressed");
            }
            assert_eq!(turned("btn_ap_up", 3, ap), ap, "a button isn't turned");
        }
        let [low, high] = map.nodes["knob_ap_alt_sel"].range.unwrap();
        assert_eq!((low, (high - HIGHEST).abs() < 1e-6), (0.0, true));
        // A hair under north isn't 360, which the simulation refuses.
        let north = Press::TurnBug(-1e-14).on(AutopilotCommand { heading: 0.0, ..none }, &snapshot);
        assert_eq!(north.heading, 0.0);
    }

    /// Gate 14 of docs/design/m8-autopilot-nav-approach.md, its row 9.
    #[test]
    fn a_slope_is_taken_on_its_own_line_only() {
        let snapshot = flying(Model::Systems, 0.0).snapshot().unwrap();
        let s = &snapshot.sensors;
        let line = Guide { latitude: s.location.lat, longitude: s.location.lon, course: 40.0, slope: None };
        let slope = Some(vfs_core::types::Slope { along: 9_000.0, elevation: 500.0, angle: 3.0 });
        let sloped = Press::Follow(Guide { slope, ..line });
        let on = AutopilotCommand {
            enabled: true,
            vertical_mode: VerticalMode::Altitude,
            altitude: 1_000.0,
            airspeed: s.ias,
            ..AutopilotCommand::default()
        };
        let other = Guide { course: 41.0, ..line };
        for ap in [
            AutopilotCommand { heading_hold: true, ..on },
            AutopilotCommand { guide: Some(other), ..on },
            AutopilotCommand { enabled: false, ..on },
        ] {
            assert_eq!(sloped.on(ap, &snapshot), ap);
        }
        let ap = sloped.on(AutopilotCommand { guide: Some(line), ..on }, &snapshot);
        assert_eq!(ap.guide, Some(Guide { slope, ..line }));
        assert_eq!(ap.vertical_mode, VerticalMode::Off);
    }

    /// The trainer a second into a climb with a little bank on, AP pressed.
    fn climbing_with_ap() -> SimulationEngine {
        climbing_with(flying(Model::Systems, 2.0 * DEG))
    }

    fn climbing_with(mut engine: SimulationEngine) -> SimulationEngine {
        let trimmed = engine.controls;
        engine.set_controls(Controls { aileron: 0.15, ..trimmed }).unwrap();
        fly(&mut engine, 1.0);
        engine.set_controls(trimmed).unwrap();
        ask(&mut engine, Press::On);
        engine
    }

    /// ALT, then five clicks up: how far off it is a minute after the first, and three after the
    /// second, feet.
    fn altitude_held(engine: &mut SimulationEngine) -> [f64; 2] {
        let here = feet(&engine.snapshot().unwrap());
        ask(engine, Press::Altitude);
        let held = engine.ap.altitude / FOOT;
        assert!((held - here).abs() <= 20.0, "at {here}, holding {held}");
        let first = feet(&fly(engine, 60.0)) - held;
        ask(engine, Press::Select { clicks: 5, step: 100.0 * FOOT });
        let next = engine.ap.altitude / FOOT;
        assert!((400.0..=500.0).contains(&(next - held)), "{held} to {next}");
        [first, feet(&fly(engine, 180.0)) - next]
    }

    /// Gate 3, but for ALT without SPD, which is the next test.
    #[test]
    fn gate_3_it_flies_what_was_pressed() {
        let mut engine = climbing_with_ap();
        let (heading, climb) = (engine.ap.heading, engine.ap.vertical_speed);
        assert!(climb > 0.0);
        let after = fly(&mut engine, 60.0);
        let off = (after.sensors.vertical_speed - climb) / CLIMB_STEP * 100.0;
        println!("AP alone: {:.2}° and {off:+.0} ft/min off", off_heading(&after, heading));
        assert!(after.autopilot.enabled && off_heading(&after, heading) <= 2.0 && off.abs() <= 100.0);

        ask(&mut engine, Press::Airspeed);
        let speed = engine.ap.airspeed;
        let off = altitude_held(&mut engine);
        println!("ALT with SPD: {:+.0} ft off, and {:+.0} after five clicks", off[0], off[1]);
        assert!(off.iter().all(|off| off.abs() <= 50.0));
        ask(&mut engine, Press::TurnBug(90.0));
        let bug = engine.ap.heading;
        let after = fly(&mut engine, 120.0);
        let off = (after.sensors.ias - speed) / KNOT;
        println!("90° round: {:.2}° off, and the airspeed {off:+.1} kt", off_heading(&after, bug));
        assert!(off_heading(&after, bug) <= 2.0 && off.abs() <= 5.0 && after.autopilot.enabled);
    }

    /// Gate 3's ALT as it was frozen, without SPD. It failed until the autopilot's second law
    /// (docs/design/m7-altitude-hold.md): 76 ft off, and 107 after five clicks. The window's flights are
    /// back on the first for now (docs/design/m8-players-on-law-1.md).
    #[test]
    fn gate_3_alt_alone_holds_within_fifty_feet() {
        let mut engine = flying(Model::Systems, 2.0 * DEG);
        engine.set_autopilot_law(vfs_sim::autopilot::Law::FollowedAngle).unwrap();
        let off = altitude_held(&mut climbing_with(engine));
        println!("ALT alone: {:+.0} ft off, and {:+.0} after five clicks", off[0], off[1]);
        assert!(off.iter().all(|off| off.abs() <= 50.0));
    }

    /// Gate 4's flashing, by the window's clock.
    #[test]
    fn gate_4_a_refusal_and_a_disconnect_flash_for_five_seconds() {
        let mut snapshot = flying(Model::Systems, 0.0).snapshot().unwrap();
        let power = PanelPower { autopilot: true, ..PanelPower::default() };
        // Frames of 50 ms: when it began to flash, when it ended, and how often it lit up.
        let mut watched = |watch: &mut Watch, power: PanelPower, stopped: bool| {
            let (mut began, mut ended, mut lit, mut was) = (None, None, 0, false);
            for frame in 1..200 {
                snapshot.sequence += u64::from(!stopped) * 6;
                watch.look(&snapshot, power, 0.05);
                let flash = watch.flash();
                if flash.is_some() {
                    began = began.or(Some(frame));
                } else if began.is_some() {
                    ended = ended.or(Some(frame));
                }
                lit += u32::from(flash == Some(true) && !was);
                was = flash == Some(true);
            }
            (began, ended, lit)
        };
        for (power, stopped, says) in [
            (power, true, "refused, the flight has stopped"),
            (PanelPower::default(), false, "refused, it has no power"),
            (power, false, "refused, stalled or banked"),
        ] {
            let mut watch = Watch::default();
            watch.pressed(Press::On);
            let (began, ended, lit) = watched(&mut watch, power, stopped);
            let (began, ended) = (began.unwrap(), ended.unwrap());
            assert!((10..=20).contains(&began) && (99..=101).contains(&(ended - began)), "{began} {ended}");
            assert_eq!(lit, 10);
            let label = Control::Engage.says(&AutopilotCommand::default(), &watch, |heading| heading);
            assert!(label.starts_with(says), "{label}");
        }
        // Nothing pressed, or something else: nothing flashes.
        let mut watch = Watch::default();
        watch.pressed(Press::Heading);
        assert_eq!(watched(&mut watch, power, false), (None, None, 0));
        // On and then off, whoever did it.
        let mut on = flying(Model::Systems, 0.0).snapshot().unwrap();
        on.autopilot.enabled = true;
        watch.look(&on, power, 0.05);
        assert!(watch.is_on() && watch.flash().is_none());
        assert_eq!(watched(&mut watch, power, false).0, Some(1));
        assert!(!watch.is_on());
    }
}
